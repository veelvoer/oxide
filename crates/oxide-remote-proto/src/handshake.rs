//! The handshakes, shared by both PC daemons (`oxide-remoted` on Oxide, `oxide-remote-host` elsewhere) and the phone:
//! pairing (v2 with CPace, v1 only when the PC allows it) and opening a session. The daemons keep what is theirs (the
//! store, the session loop) behind [`PcHost`].
use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::{cpace, hex, read_hello, random, unhex, write_hello, Cipher, Hello};

/// Reading a hello (and the session proof) may take this long.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// From the PC's challenge to the phone's proof.
pub const PROOF_DEADLINE: Duration = Duration::from_secs(20);
/// A code (and its QR secret) is valid this long, for one phone.
pub const PAIR_VALID: Duration = Duration::from_secs(120);
/// Failed proofs before the code is void.
pub const MAX_FAILURES: u32 = 3;
/// Connections from the local network that are still in a handshake.
pub const MAX_PENDING_LOCAL: usize = 16;
/// The same from outside (only with "Reach this PC from anywhere").
pub const MAX_PENDING_REMOTE: usize = 6;

pub const REFUSE_LEGACY: &str = "This phone app is too old for secure pairing. Update Oxide Remote.";
pub const REFUSE_NOT_WAITING: &str = "This PC is not waiting for a phone. Open Settings > Phone on the PC and press \"Pair a phone\".";
pub const REFUSE_LOCKED_OUT: &str = "Too many wrong codes. Press \"Pair a phone\" on the PC again.";
pub const REFUSE_WRONG: &str = "Wrong code.";
pub const REFUSE_REMOTE: &str = "Pairing works only on the same network as the PC.";
pub const REFUSE_NOT_PAIRED: &str = "This phone is not paired with this PC (any more). Pair it again.";

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---------------------------------------------------------------- pairing mode

/// A code shown on the PC: the 6 digits, the 128-bit secret for the QR code, until when, and a number so a run that
/// started with an older code cannot finish on a newer one.
#[derive(Clone)]
pub struct PairCode {
    pub code: String,
    pub secret: String,
    pub until: Instant,
    pub gen: u64,
}

/// Something that happened while pairing, for Settings > Phone.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PairNote {
    /// paired | wrong_code | locked_out | expired | cancelled | legacy_refused
    pub kind: String,
    pub text: String,
    pub at: u64,
}

#[derive(Default)]
pub struct Pairing {
    pub active: Option<PairCode>,
    pub failures: u32,
    gen: u64,
    pub note: Option<PairNote>,
}

impl Pairing {
    /// Show a new code (the old one, if any, is void).
    pub fn start(&mut self) -> PairCode {
        self.gen += 1;
        let code = PairCode {
            code: format!("{:06}", u32::from_be_bytes(random::<4>()) % 1_000_000),
            secret: base32(&random::<16>()),
            until: Instant::now() + PAIR_VALID,
            gen: self.gen,
        };
        self.active = Some(code.clone());
        self.failures = 0;
        self.note = None;
        code
    }

    pub fn cancel(&mut self) {
        if self.active.take().is_some() {
            self.gen += 1;
        }
    }

    fn noted(&mut self, kind: &str, text: impl Into<String>) {
        self.note = Some(PairNote { kind: kind.into(), text: text.into(), at: now_secs() });
    }

    /// The code that is valid now (an expired one is voided here).
    pub fn current(&mut self) -> Option<PairCode> {
        if let Some(c) = &self.active {
            if Instant::now() >= c.until {
                self.active = None;
                self.gen += 1;
                self.noted("expired", "The code expired before a phone used it.");
            }
        }
        self.active.clone()
    }

    /// For the settings app: waiting (with the code, the QR link and the seconds left) or not, and the last note.
    /// `addr` is where phones reach this PC on the local network ("ip:port"), for the QR link.
    pub fn status(&mut self, pc_id: &str, addr: Option<String>) -> serde_json::Value {
        let cur = self.current();
        serde_json::json!({
            "waiting": cur.is_some(),
            "code": cur.as_ref().map(|c| c.code.clone()),
            "qr": cur.as_ref().and_then(|c| addr.as_ref().map(|a| pair_link(a, pc_id, &c.secret))),
            "left": cur.as_ref().map(|c| c.until.saturating_duration_since(Instant::now()).as_secs()),
            "failures": self.failures,
            "note": self.note,
        })
    }
}

/// RFC 4648 base32, upper case, no padding.
pub fn base32(b: &[u8]) -> String {
    const A: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for &x in b {
        buf = (buf << 8) | x as u32;
        bits += 8;
        while bits >= 5 {
            out.push(A[((buf >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(A[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// `oxide-pair:2?h=<ip:port>&id=<pc_id>&s=<secret>`: what the QR code on the PC holds.
pub fn pair_link(addr: &str, pc_id: &str, secret: &str) -> String {
    format!("oxide-pair:2?h={addr}&id={pc_id}&s={secret}")
}

/// A scanned (or pasted) pairing link: (host, port, pc_id, secret).
pub fn parse_pair_link(s: &str) -> Option<(String, u16, String, String)> {
    let q = s.trim().strip_prefix("oxide-pair:2?")?;
    let (mut h, mut id, mut sec) = (None, None, None);
    for kv in q.split('&') {
        match kv.split_once('=')? {
            ("h", v) => h = Some(v.to_string()),
            ("id", v) => id = Some(v.to_string()),
            ("s", v) => sec = Some(v.trim().to_ascii_uppercase()),
            _ => {}
        }
    }
    let h = h?;
    let (host, port) = h.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    let host = host.trim_matches(['[', ']']).to_string();
    let (id, sec) = (id?, sec?);
    if host.is_empty() || id.is_empty() || sec.len() < 26 {
        return None;
    }
    Some((host, port, id, sec))
}

/// This PC's address on the local network (no packet is sent: connecting a UDP socket only picks the route).
pub fn local_ip() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

// ---------------------------------------------------------------- limits

/// A counter of handshakes in progress; a slot is given back when its guard is dropped.
#[derive(Clone, Default)]
pub struct Slots(Arc<AtomicUsize>);

pub struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Slots {
    pub fn take(&self, max: usize) -> Option<Slot> {
        if self.0.fetch_add(1, Ordering::SeqCst) >= max {
            self.0.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Slot(self.0.clone()))
    }
}

// ---------------------------------------------------------------- the PC's side

/// What a daemon gives the handshake.
pub trait PcHost {
    /// (pc_id, pc_name)
    fn pc(&self) -> (String, String);
    fn macs(&self) -> Vec<String>;
    /// The long-term key of a paired phone.
    fn ltk(&self, phone_id: &str) -> Option<[u8; 32]>;
    /// The setting "allow_legacy_pairing" (v1 pairing for old phone apps).
    fn allow_legacy(&self) -> bool;
    /// A phone was paired: store it (this is the only place a phone is added).
    fn paired(&self, phone_id: &str, phone_name: &str, ltk: [u8; 32], ip: String);
}

pub enum Opened {
    /// A paired phone opened a session and proved its key. `first`: the first message already read and decrypted (an
    /// older phone app proves its key with its first encrypted frame instead of `HelloProof`).
    Session { phone_id: String, from_phone: Cipher, to_phone: Cipher, first: Option<Vec<u8>> },
    /// Pairing ran (or the connection was refused): nothing more on this connection.
    Done,
}

fn refuse(c: &mut TcpStream, reason: &str) -> std::io::Result<Opened> {
    write_hello(c, &Hello::Refused { reason: reason.into(), pc_id: String::new() })?;
    Ok(Opened::Done)
}

/// Refuse a session, saying which PC this is: the phone then knows whether its own PC said no, or another one that has
/// this address now.
fn refuse_session(c: &mut TcpStream, host: &impl PcHost, reason: &str) -> std::io::Result<Opened> {
    write_hello(c, &Hello::Refused { reason: reason.into(), pc_id: host.pc().0 })?;
    Ok(Opened::Done)
}

/// Run the handshake on a new connection. `local`:it comes from the local network (pairing is only allowed there).
pub fn accept(c: &mut TcpStream, local: bool, pairing: &Mutex<Pairing>, host: &impl PcHost) -> std::io::Result<Opened> {
    c.set_read_timeout(Some(HELLO_TIMEOUT))?;
    c.set_write_timeout(Some(HELLO_TIMEOUT))?;
    match read_hello(c)? {
        Hello::Hello { phone_id, nonce } => open_session(c, host, &phone_id, &nonce),
        Hello::PairHello2 { .. } | Hello::PairHello { .. } if !local => refuse(c, REFUSE_REMOTE),
        Hello::PairHello2 { phone_id, phone_name, nonce, mode } => pair_v2(c, pairing, host, &phone_id, &phone_name, &nonce, &mode),
        Hello::PairHello { phone_id, phone_name, epk } => {
            if !host.allow_legacy() {
                if let Ok(mut p) = pairing.lock() {
                    if p.current().is_some() {
                        p.noted("legacy_refused", "An old phone app tried to pair. Update Oxide Remote on the phone.");
                    }
                }
                return refuse(c, REFUSE_LEGACY);
            }
            pair_v1(c, pairing, host, &phone_id, &phone_name, &epk)
        }
        _ => refuse(c, "unexpected message"),
    }
}

fn peer_ip(c: &TcpStream) -> String {
    c.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default()
}

fn clean_name(n: &str) -> String {
    let n: String = n.chars().filter(|c| !c.is_control()).take(64).collect();
    if n.trim().is_empty() {
        "Phone".into()
    } else {
        n.trim().to_string()
    }
}

fn pair_v2(c: &mut TcpStream, pairing: &Mutex<Pairing>, host: &impl PcHost, phone_id: &str, phone_name: &str, nonce_p: &str, mode: &str) -> std::io::Result<Opened> {
    let code = {
        let mut p = pairing.lock().unwrap();
        let Some(code) = p.current() else { return refuse(c, REFUSE_NOT_WAITING) };
        if p.failures >= MAX_FAILURES {
            return refuse(c, REFUSE_LOCKED_OUT);
        }
        code
    };
    let pw = match mode {
        "qr" => code.secret.clone(),
        "code" => code.code.clone(),
        _ => return refuse(c, "unknown pairing mode"),
    };
    if phone_id.is_empty() || phone_id.len() > 64 {
        return refuse(c, "bad phone id");
    }
    let (pc_id, pc_name) = host.pc();
    let Some((pending, challenge)) = cpace::PcPending::start(pw.as_bytes(), phone_id, phone_name, nonce_p, mode, &pc_id, &pc_name) else { return refuse(c, "bad message") };
    write_hello(c, &challenge)?;
    c.set_read_timeout(Some(PROOF_DEADLINE))?;
    let (y, mac) = match read_hello(c)? {
        Hello::PairProof2 { y, mac } => (y, mac),
        _ => return refuse(c, "unexpected message"),
    };
    // checked and counted under one lock: proofs that arrive together are still checked one by one, at most three fail
    let ltk = {
        let mut p = pairing.lock().unwrap();
        let still = p.current().is_some_and(|cur| cur.gen == code.gen);
        if !still {
            return refuse(c, "The code was cancelled or has expired. Press \"Pair a phone\" on the PC again.");
        }
        if p.failures >= MAX_FAILURES {
            return refuse(c, REFUSE_LOCKED_OUT);
        }
        match pending.finish(&y, &mac) {
            Ok((ltk, pc_mac)) => {
                p.cancel();
                p.noted("paired", format!("{} was paired.", clean_name(phone_name)));
                (ltk, pc_mac)
            }
            Err(()) => {
                p.failures += 1;
                if p.failures >= MAX_FAILURES {
                    p.cancel();
                    p.noted("locked_out", "A wrong code was typed three times; the code is void. Press \"Pair a phone\" again.");
                    drop(p);
                    return refuse(c, REFUSE_LOCKED_OUT);
                }
                let left = MAX_FAILURES - p.failures;
                p.noted("wrong_code", format!("Someone typed a wrong code ({left} {} left).", if left == 1 { "try" } else { "tries" }));
                drop(p);
                return refuse(c, REFUSE_WRONG);
            }
        }
    };
    host.paired(phone_id, &clean_name(phone_name), ltk.0, peer_ip(c));
    write_hello(c, &Hello::PairOk2 { mac: ltk.1, macs: host.macs() })?;
    Ok(Opened::Done)
}

/// v1, for old phone apps (only with "allow_legacy_pairing"): an attacker in the middle can test codes offline.
fn pair_v1(c: &mut TcpStream, pairing: &Mutex<Pairing>, host: &impl PcHost, phone_id: &str, phone_name: &str, epk: &str) -> std::io::Result<Opened> {
    let code = {
        let mut p = pairing.lock().unwrap();
        let Some(code) = p.current() else { return refuse(c, REFUSE_NOT_WAITING) };
        if p.failures >= MAX_FAILURES {
            return refuse(c, REFUSE_LOCKED_OUT);
        }
        code
    };
    let Some(phone_epk) = unhex(epk).and_then(|v| <[u8; 32]>::try_from(v).ok()) else { return refuse(c, "bad key") };
    let key = crate::PairKey::new();
    let (pc_id, pc_name) = host.pc();
    write_hello(c, &Hello::PairChallenge { pc_id, pc_name, epk: hex(&key.public), macs: host.macs() })?;
    c.set_read_timeout(Some(PROOF_DEADLINE.max(Duration::from_secs(115))))?;
    let Hello::PairProof { mac } = read_hello(c)? else { return refuse(c, "unexpected message") };
    let shared = key.shared(&phone_epk);
    let (confirm, ltk) = crate::pair_keys(&shared, &code.code, &phone_epk, &key.public);
    {
        let mut p = pairing.lock().unwrap();
        if !p.current().is_some_and(|cur| cur.gen == code.gen) || p.failures >= MAX_FAILURES {
            return refuse(c, REFUSE_LOCKED_OUT);
        }
        if !crate::check_proof(&confirm, "phone", &mac) {
            p.failures += 1;
            if p.failures >= MAX_FAILURES {
                p.cancel();
                p.noted("locked_out", "A wrong code was typed three times; the code is void.");
            } else {
                p.noted("wrong_code", "Someone typed a wrong code.");
            }
            drop(p);
            return refuse(c, REFUSE_WRONG);
        }
        p.cancel();
        p.noted("paired", format!("{} was paired (old app).", clean_name(phone_name)));
    }
    host.paired(phone_id, &clean_name(phone_name), ltk, peer_ip(c));
    write_hello(c, &Hello::PairOk { mac: crate::proof(&confirm, "pc") })?;
    Ok(Opened::Done)
}

fn open_session(c: &mut TcpStream, host: &impl PcHost, phone_id: &str, nonce: &str) -> std::io::Result<Opened> {
    let Some(ltk) = host.ltk(phone_id) else { return refuse_session(c, host, REFUSE_NOT_PAIRED) };
    let Some(phone_nonce) = unhex(nonce).filter(|n| (16..=64).contains(&n.len())) else { return refuse_session(c, host, "bad nonce") };
    let pc_nonce = random::<16>();
    let (pc_id, pc_name) = host.pc();
    let kc = crate::session_confirm(&ltk, &phone_nonce, &pc_nonce);
    write_hello(c, &Hello::HelloOk { nonce: hex(&pc_nonce), pc_name, pc_id, mac: crate::proof(&kc, "pc") })?;
    let (mut from_phone, to_phone) = crate::session(&ltk, &phone_nonce, &pc_nonce);
    // the phone's proof (small: an older app's first encrypted message is small too)
    let b = crate::read_frame_max(c, 64 * 1024)?;
    let first = match serde_json::from_slice::<Hello>(&b) {
        Ok(Hello::HelloProof { mac }) if crate::check_proof(&kc, "phone", &mac) => None,
        Ok(_) => return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the phone could not prove its key")),
        Err(_) => match from_phone.open(&b) {
            Some(body) => Some(body),
            None => return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the phone could not prove its key")),
        },
    };
    Ok(Opened::Session { phone_id: phone_id.to_string(), from_phone, to_phone, first })
}

/// Why the phone could not open a session.
#[derive(Debug, PartialEq)]
pub enum SessionError {
    /// a PC said no (not paired any more, ...); `pc_id`: which one (empty: an older Oxide, which does not tell)
    Refused { reason: String, pc_id: String },
    /// the answer did not prove the long-term key: someone else is at this address (or the PC's Oxide is too old)
    Impostor,
    /// the network: worth trying again
    Io(String),
}

impl SessionError {
    pub fn message(&self) -> String {
        match self {
            SessionError::Refused { reason, .. } => reason.clone(),
            SessionError::Impostor => "Another device answered at this PC's address. (If the PC runs an old Oxide, update it.)".into(),
            SessionError::Io(e) => format!("Connection lost: {e}"),
        }
    }
}

/// An open session on the phone's side: (phone -> PC cipher, PC -> phone cipher), the PC's name and id.
pub struct ClientSession {
    pub seal: Cipher,
    pub open: Cipher,
    pub pc_name: String,
    pub pc_id: String,
}

/// Open a session with a paired PC over `c`: the PC must prove the long-term key before anything else; then the phone
/// sends its own proof.
pub fn session_client(c: &mut (impl Read + Write), phone_id: &str, ltk: &[u8; 32]) -> Result<ClientSession, SessionError> {
    let io = |e: std::io::Error| SessionError::Io(e.to_string());
    let nonce = random::<16>();
    write_hello(c, &Hello::Hello { phone_id: phone_id.into(), nonce: hex(&nonce) }).map_err(io)?;
    let (pc_nonce, pc_name, pc_id, mac) = match read_hello(c).map_err(io)? {
        Hello::HelloOk { nonce, pc_name, pc_id, mac } => (unhex(&nonce).ok_or(SessionError::Impostor)?, pc_name, pc_id, mac),
        Hello::Refused { reason, pc_id } => return Err(SessionError::Refused { reason, pc_id }),
        _ => return Err(SessionError::Impostor),
    };
    let kc = crate::session_confirm(ltk, &nonce, &pc_nonce);
    if !crate::check_proof(&kc, "pc", &mac) {
        return Err(SessionError::Impostor);
    }
    write_hello(c, &Hello::HelloProof { mac: crate::proof(&kc, "phone") }).map_err(io)?;
    let (seal, open) = crate::session(ltk, &nonce, &pc_nonce);
    Ok(ClientSession { seal, open, pc_name, pc_id })
}

// ---------------------------------------------------------------- the phone's side

/// How the phone pairs: with the 6 digits it was told, or with the secret from the QR code (and the PC's id from it).
pub enum PairSecret {
    Code(String),
    Qr { secret: String, pc_id: String },
}

/// A PC the phone is paired with now.
pub struct Paired {
    pub pc_id: String,
    pub pc_name: String,
    pub macs: Vec<String>,
    pub ltk: [u8; 32],
}

/// Without the key: it must never end up in a log.
impl std::fmt::Debug for Paired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Paired").field("pc_id", &self.pc_id).field("pc_name", &self.pc_name).finish_non_exhaustive()
    }
}

/// Pair over `c` (already connected). Nothing is stored here; the caller stores the result only when this returns Ok,
/// which is after the PC proved it knows the same code.
pub fn pair_client(c: &mut (impl Read + Write), phone_id: &str, phone_name: &str, secret: &PairSecret) -> Result<Paired, String> {
    let io = |e: std::io::Error| format!("The connection broke: {e}");
    let (mode, pw) = match secret {
        PairSecret::Code(code) => ("code", code.trim().to_string()),
        PairSecret::Qr { secret, .. } => ("qr", secret.trim().to_ascii_uppercase()),
    };
    let nonce_p = random::<16>();
    write_hello(c, &Hello::PairHello2 { phone_id: phone_id.into(), phone_name: phone_name.into(), nonce: hex(&nonce_p), mode: mode.into() }).map_err(io)?;
    let (pc_id, pc_name, nonce_c, y_c) = match read_hello(c).map_err(io)? {
        Hello::PairChallenge2 { pc_id, pc_name, nonce, y } => (pc_id, pc_name, nonce, y),
        Hello::Refused { reason, .. } => return Err(reason),
        _ => return Err("This PC runs an old Oxide version. Update Oxide on the PC.".into()),
    };
    // the QR code named the PC: another one answering at that address is not it
    if let PairSecret::Qr { pc_id: want, .. } = secret {
        if *want != pc_id {
            return Err("Another device answered at this PC's address. Pairing stopped.".into());
        }
    }
    let (pending, proof) = cpace::PhonePending::answer(pw.as_bytes(), phone_id, phone_name, &nonce_p, mode, &pc_id, &pc_name, &nonce_c, &y_c)?;
    write_hello(c, &proof).map_err(io)?;
    match read_hello(c).map_err(io)? {
        Hello::PairOk2 { mac, macs } => match pending.finish(&mac) {
            Some(ltk) => Ok(Paired { pc_id, pc_name, macs, ltk }),
            None => Err("The PC could not prove it knows the code. Pairing stopped.".into()),
        },
        Hello::Refused { reason, .. } => Err(reason),
        _ => Err("unexpected answer".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    struct TestHost {
        legacy: bool,
        phones: Mutex<Vec<(String, [u8; 32])>>,
    }

    impl PcHost for TestHost {
        fn pc(&self) -> (String, String) {
            ("pcid".into(), "Desk".into())
        }
        fn macs(&self) -> Vec<String> {
            vec!["aa:bb:cc:dd:ee:ff".into()]
        }
        fn ltk(&self, phone_id: &str) -> Option<[u8; 32]> {
            self.phones.lock().unwrap().iter().find(|p| p.0 == phone_id).map(|p| p.1)
        }
        fn allow_legacy(&self) -> bool {
            self.legacy
        }
        fn paired(&self, phone_id: &str, _: &str, ltk: [u8; 32], _: String) {
            self.phones.lock().unwrap().push((phone_id.into(), ltk));
        }
    }

    /// A PC on localhost that runs `n` handshakes.
    fn pc(n: usize, legacy: bool) -> (u16, Arc<Mutex<Pairing>>, Arc<TestHost>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let pairing = Arc::new(Mutex::new(Pairing::default()));
        let host = Arc::new(TestHost { legacy, phones: Mutex::new(vec![]) });
        let (p, h) = (pairing.clone(), host.clone());
        std::thread::spawn(move || {
            for c in l.incoming().take(n).flatten() {
                let mut c = c;
                let _ = accept(&mut c, true, &p, &*h);
            }
        });
        (port, pairing, host)
    }

    fn phone(port: u16, secret: &PairSecret) -> Result<Paired, String> {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        pair_client(&mut c, "phone1", "Pixel", secret)
    }

    #[test]
    fn pairs_with_the_code_and_the_qr_secret() {
        let (port, pairing, host) = pc(2, false);
        let code = pairing.lock().unwrap().start();
        let p = phone(port, &PairSecret::Code(code.code.clone())).expect("paired");
        assert_eq!(p.pc_name, "Desk");
        assert_eq!(host.ltk("phone1"), Some(p.ltk));
        // the code is single use
        assert!(phone(port, &PairSecret::Code(code.code)).is_err());
        let code = pairing.lock().unwrap().start();
        let link = pair_link("127.0.0.1:1", "pcid", &code.secret);
        let (_, _, id, s) = parse_pair_link(&link).unwrap();
        let (port, pairing2, _) = pc(1, false);
        *pairing2.lock().unwrap() = Pairing { active: Some(code), ..Default::default() };
        assert!(phone(port, &PairSecret::Qr { secret: s, pc_id: id }).is_ok());
    }

    #[test]
    fn three_wrong_codes_void_it() {
        let (port, pairing, host) = pc(4, false);
        let code = pairing.lock().unwrap().start();
        let wrong = if code.code == "000000" { "111111" } else { "000000" };
        for _ in 0..3 {
            assert!(phone(port, &PairSecret::Code(wrong.into())).is_err());
        }
        // even the right code does not work now
        assert!(phone(port, &PairSecret::Code(code.code)).is_err());
        assert!(host.phones.lock().unwrap().is_empty());
        assert_eq!(pairing.lock().unwrap().note.as_ref().map(|n| n.kind.as_str()), Some("locked_out"));
    }

    #[test]
    fn qr_pins_the_pc_id() {
        let (port, pairing, _) = pc(1, false);
        let code = pairing.lock().unwrap().start();
        let e = phone(port, &PairSecret::Qr { secret: code.secret, pc_id: "someoneelse".into() }).unwrap_err();
        assert!(e.contains("Another device"));
    }

    #[test]
    fn v1_is_refused_unless_allowed() {
        let (port, pairing, _) = pc(1, false);
        pairing.lock().unwrap().start();
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write_hello(&mut c, &Hello::PairHello { phone_id: "old".into(), phone_name: "Old".into(), epk: hex(&[9u8; 32]) }).unwrap();
        assert_eq!(read_hello(&mut c).unwrap(), Hello::Refused { reason: REFUSE_LEGACY.into(), pc_id: String::new() });
    }

    #[test]
    fn sessions_prove_the_key_both_ways() {
        let (port, pairing, host) = pc(4, false);
        let code = pairing.lock().unwrap().start();
        let p = phone(port, &PairSecret::Code(code.code)).unwrap();
        // the right key: a session, and the first message gets through
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut s = session_client(&mut c, "phone1", &p.ltk).expect("session");
        assert_eq!(s.pc_name, "Desk");
        crate::write_frame(&mut c, &s.seal.seal(b"hi")).unwrap();
        // a phone with a wrong key: the PC's proof does not check out
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        assert_eq!(session_client(&mut c, "phone1", &[7u8; 32]).err(), Some(SessionError::Impostor));
        // an unknown phone is refused
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        assert!(matches!(session_client(&mut c, "nobody", &p.ltk).err(), Some(SessionError::Refused { pc_id, .. }) if pc_id == "pcid"));
        let _ = host;
    }

    #[test]
    fn big_hellos_are_refused() {
        let mut v = (5000u32).to_be_bytes().to_vec();
        v.extend(vec![b' '; 5000]);
        assert!(read_hello(&mut &v[..]).is_err());
    }

    #[test]
    fn links_and_base32() {
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32(&[0u8; 16]).len(), 26);
        let l = pair_link("[fe80::1]:47820", "abc", &base32(&[1u8; 16]));
        let (h, p, id, s) = parse_pair_link(&l).unwrap();
        assert_eq!((h.as_str(), p, id.as_str()), ("fe80::1", 47820, "abc"));
        assert_eq!(s, base32(&[1u8; 16]));
        assert!(parse_pair_link("oxide-pair:2?h=1.2.3.4:1&id=x").is_none());
    }
}
