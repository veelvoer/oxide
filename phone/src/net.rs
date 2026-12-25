//! Talking to PCs: discovery, pairing, the encrypted session (a reader and a writer thread), reachability.
use std::{
    io::Read,
    net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket},
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};

use oxide_remote_proto::{
    files::{self, FileMsg},
    *,
};

use crate::store::Pc;

/// The phone's own address on its network (no packet is sent: connecting a UDP socket only picks the route).
fn own_subnet() -> Option<[u8; 4]> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v) => Some(v.octets()),
        _ => None,
    }
}

/// Look for PCs on the network for `wait`.
pub fn discover(wait: Duration) -> Vec<(Announce, String)> {
    let mut found: Vec<(Announce, String)> = vec![];
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return found };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));
    let start = Instant::now();
    let mut buf = [0u8; 2048];
    let mut sent = 0;
    while start.elapsed() < wait {
        // send a few times: a single UDP packet gets lost on busy Wi-Fi
        if sent < 3 && start.elapsed() >= Duration::from_millis(sent * 400) {
            let _ = sock.send_to(DISCOVER, ("255.255.255.255", DISCOVERY_PORT));
            // networks that drop broadcasts (schools, hotels, some routers): the subnet's own broadcast address, and
            // every address on the subnet one by one (on the second round, so a normal network answers quickly)
            if let Some(o) = own_subnet() {
                let _ = sock.send_to(DISCOVER, (std::net::Ipv4Addr::new(o[0], o[1], o[2], 255), DISCOVERY_PORT));
                if sent == 1 {
                    for h in 1..255u8 {
                        if h != o[3] {
                            let _ = sock.send_to(DISCOVER, (std::net::Ipv4Addr::new(o[0], o[1], o[2], h), DISCOVERY_PORT));
                        }
                    }
                }
            }
            sent += 1;
        }
        if let Ok((n, from)) = sock.recv_from(&mut buf) {
            if let Ok(a) = serde_json::from_slice::<Announce>(&buf[..n]) {
                let host = from.ip().to_string();
                if !found.iter().any(|(f, _)| f.id == a.id) {
                    found.push((a, host));
                }
            }
        }
    }
    found
}

fn connect(host: &str, port: u16, timeout: Duration) -> std::io::Result<TcpStream> {
    let addr: SocketAddr = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "unknown address"))?;
    connect_addr(addr, timeout)
}

fn connect_addr(addr: SocketAddr, timeout: Duration) -> std::io::Result<TcpStream> {
    let s = TcpStream::connect_timeout(&addr, timeout)?;
    s.set_nodelay(true)?;
    Ok(s)
}

/// How the phone reaches a PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// the same network
    Home,
    /// over the internet (or a VPN)
    Away,
}

/// Try addresses at the same time. `f` looks at each connection as it is made (with the address it was made to); the first
/// it takes wins, a connection it does not want (another device has that address now) does not end the search.
fn race<T>(addrs: &[String], timeout: Duration, mut f: impl FnMut(TcpStream, &str) -> Option<T>) -> Option<T> {
    let (tx, rx) = channel();
    for a in addrs {
        let Some(addr) = a.to_socket_addrs().ok().and_then(|mut i| i.next()) else { continue };
        let (tx, a) = (tx.clone(), a.clone());
        std::thread::spawn(move || {
            if let Ok(s) = connect_addr(addr, timeout) {
                let _ = tx.send((s, a));
            }
        });
    }
    drop(tx);
    // ends when every thread is done
    rx.iter().find_map(|(s, a)| f(s, &a))
}

/// Look for this PC on the network the phone is on now: by its id, or by its network card's MAC address (the same
/// computer after the app or Oxide was set up again, or on another network with another IP address).
fn find_on_network(pc: &Pc, wait: Duration) -> Option<String> {
    let norm = |m: &str| m.to_lowercase().replace('-', ":");
    let mine: Vec<String> = pc.macs.iter().map(|m| norm(m)).collect();
    let all = discover(wait);
    all.iter()
        .find(|(a, _)| a.id == pc.id)
        .or_else(|| all.iter().find(|(a, _)| a.macs.iter().any(|m| mine.contains(&norm(m)))))
        .map(|(_, host)| host.clone())
}

/// Where a PC was found.
pub struct Found {
    pub route: Route,
    /// a new address on the local network (it moved to another network, or got another address)
    pub host: Option<String>,
    /// its addresses, when they came from its note
    pub moved: Option<Whereabouts>,
}

fn host_of(addr: &str) -> String {
    addr.rsplit_once(':').map(|(h, _)| h.trim_matches(['[', ']']).to_string()).unwrap_or_else(|| addr.to_string())
}

/// The PC's latest note on its rendezvous server: where it is now.
pub fn whereabouts(pc: &Pc) -> Option<Whereabouts> {
    let ltk: [u8; 32] = unhex(&pc.ltk)?.try_into().ok()?;
    let server = if pc.rendezvous.is_empty() { return None } else { pc.rendezvous.trim_end_matches('/') };
    let body = crate::platform::http_get(&format!("{server}/{}/json?poll=1&since=48h", note_topic(&ltk)))?;
    body.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["event"] == "message")
        .filter_map(|v| note_open(&ltk, v["message"].as_str()?))
        .filter_map(|b| serde_json::from_slice::<Whereabouts>(&b).ok())
        .max_by_key(|w| w.at)
}

/// An open, proven session with the right PC.
pub struct Reached {
    pub stream: TcpStream,
    pub client: handshake::ClientSession,
    pub found: Found,
}

/// Why the PC was not reached.
#[derive(Debug, PartialEq)]
pub struct NotReached {
    pub reason: String,
    /// something answered, only not (properly) this PC
    pub answered: bool,
    /// the PC itself refused this phone: trying again does not help
    pub stop: bool,
}

/// How long a device that accepted the connection may take for the handshake before the next address is tried.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(8);

/// One search: runs the handshake with everything that answers, until it is the PC.
struct Search<'a> {
    pc: &'a Pc,
    phone_id: &'a str,
    ltk: [u8; 32],
    /// what went wrong with the last device that answered
    why: Option<String>,
    /// the PC itself said no
    refused: Option<String>,
}

type Shaken = (TcpStream, handshake::ClientSession);

impl Search<'_> {
    /// `sure`: the network search says this address is the PC's (an older PC does not say who refuses).
    fn shake(&mut self, mut stream: TcpStream, sure: bool) -> Option<Shaken> {
        if self.refused.is_some() {
            return None;
        }
        let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
        match handshake::session_client(&mut stream, self.phone_id, &self.ltk) {
            Ok(client) => return Some((stream, client)),
            Err(handshake::SessionError::Refused { reason, pc_id }) if sure || pc_id == self.pc.id => self.refused = Some(reason),
            Err(handshake::SessionError::Refused { .. }) => self.why = Some("Another PC answered at this PC's address.".into()),
            Err(e) => self.why = Some(e.message()),
        }
        None
    }

    fn each(&mut self, addrs: &[String], secs: u64) -> Option<(Shaken, String)> {
        if self.refused.is_some() {
            return None;
        }
        race(addrs, Duration::from_secs(secs), |s, a| self.shake(s, false).map(|x| (x, a.to_string())))
    }

    fn run(&mut self, find: &dyn Fn(&Pc) -> Option<String>, note: &dyn Fn(&Pc) -> Option<Whereabouts>) -> Option<Reached> {
        let pc = self.pc;
        let reached = |(stream, client): Shaken, route, host, moved| Reached { stream, client, found: Found { route, host, moved } };
        if let Ok(s) = connect(&pc.host, pc.port, Duration::from_millis(1200)) {
            if let Some(x) = self.shake(s, false) {
                return Some(reached(x, Route::Home, None, None));
            }
        }
        if self.refused.is_none() {
            if let Some(h) = find(pc) {
                if let Some(x) = connect(&h, pc.port, Duration::from_secs(2)).ok().and_then(|s| self.shake(s, true)) {
                    return Some(reached(x, Route::Home, Some(h), None));
                }
            }
        }
        if let Some((x, a)) = self.each(&pc.lan, 2) {
            return Some(reached(x, Route::Home, Some(host_of(&a)), None));
        }
        if let Some((x, _)) = self.each(&pc.remote, 4) {
            return Some(reached(x, Route::Away, None, None));
        }
        if self.refused.is_some() {
            return None;
        }
        let w = note(pc)?;
        if let Some((x, a)) = self.each(&w.lan, 3) {
            return Some(reached(x, Route::Home, Some(host_of(&a)), Some(w)));
        }
        self.each(&w.addrs, 5).map(|(x, _)| reached(x, Route::Away, None, Some(w)))
    }
}

/// Reach the PC, wherever it is: at its last address; found on this network by its id (another network, or a new
/// address); at its addresses on the internet; or wherever its latest note says it is now. What answers has to prove the
/// pairing key; another device at one of the addresses only means that the next one is tried.
pub fn connect_any(pc: &Pc, phone_id: &str) -> Result<Reached, NotReached> {
    connect_with(pc, phone_id, &|pc| find_on_network(pc, Duration::from_millis(1500)), &whereabouts)
}

fn connect_with(pc: &Pc, phone_id: &str, find: &dyn Fn(&Pc) -> Option<String>, note: &dyn Fn(&Pc) -> Option<Whereabouts>) -> Result<Reached, NotReached> {
    let Some(ltk) = unhex(&pc.ltk).and_then(|v| <[u8; 32]>::try_from(v).ok()) else {
        return Err(NotReached { reason: "broken pairing; pair again".into(), answered: false, stop: true });
    };
    let mut s = Search { pc, phone_id, ltk, why: None, refused: None };
    if let Some(r) = s.run(find, note) {
        return Ok(r);
    }
    Err(match (s.refused, s.why) {
        (Some(reason), _) => NotReached { reason, answered: true, stop: true },
        (None, Some(reason)) => NotReached { reason, answered: true, stop: false },
        (None, None) => NotReached { reason: format!("Cannot find {}. Is it on, with \"Let my phone connect\" switched on?", pc.name), answered: false, stop: false },
    })
}

/// Whether the PC answers, how, and at which new local address if it has one (for the list).
pub fn reachable(pc: &Pc) -> Option<(Route, Option<String>)> {
    if connect(&pc.host, pc.port, Duration::from_millis(700)).is_ok() {
        return Some((Route::Home, None));
    }
    if let Some(h) = find_on_network(pc, Duration::from_millis(1200)) {
        return Some((Route::Home, Some(h)));
    }
    if let Some(a) = race(&pc.lan, Duration::from_millis(1200), |_, a| Some(a.to_string())) {
        return Some((Route::Home, Some(host_of(&a))));
    }
    race(&pc.remote, Duration::from_millis(2500), |_, _| Some((Route::Away, None)))
}

// ------------------------------------------------------------- pairing

pub enum PairEvent {
    /// the PC answered: type the code it shows
    NeedCode { pc_name: String },
    Done(Result<Pc, String>),
}

/// Pair with the PC at host:port (pairing v2, see `oxide_remote_proto::cpace`). With the 6-digit code: `NeedCode` comes
/// at once and the code goes on the returned sender; only then the phone connects, so the PC's 20 s limit for the
/// proof is never in the way. With a QR code (`qr` = (secret, pc_id)) it starts right away. Events come back on the
/// returned receiver; the PC is only returned (and stored by the caller) after it proved it knows the same code.
pub fn pair(host: String, port: u16, pc_name: String, phone_id: String, phone_name: String, qr: Option<(String, String)>) -> (Receiver<PairEvent>, Sender<String>) {
    let (ev_tx, ev_rx) = channel();
    let (code_tx, code_rx) = channel::<String>();
    std::thread::spawn(move || {
        let r = (|| -> Result<Pc, String> {
            let secret = match qr {
                Some((secret, pc_id)) => handshake::PairSecret::Qr { secret, pc_id },
                None => {
                    let _ = ev_tx.send(PairEvent::NeedCode { pc_name });
                    let code = code_rx.recv_timeout(Duration::from_secs(115)).map_err(|_| "No code entered in time.".to_string())?;
                    handshake::PairSecret::Code(code)
                }
            };
            let mut c = connect(&host, port, Duration::from_secs(4)).map_err(|e| format!("Cannot reach the PC: {e}"))?;
            let _ = c.set_read_timeout(Some(Duration::from_secs(25)));
            let p = handshake::pair_client(&mut c, &phone_id, &phone_name, &secret)?;
            Ok(Pc { id: p.pc_id, name: p.pc_name, host, port, macs: p.macs, ltk: hex(&p.ltk), ..Default::default() })
        })();
        let _ = ev_tx.send(PairEvent::Done(r));
    });
    (ev_rx, code_tx)
}

// ------------------------------------------------------------- session

pub enum Event {
    Connected { pc_name: String, route: Route, host: Option<String> },
    /// the PC's addresses changed (learned from its note): remember them
    Moved(Whereabouts),
    Msg(ToPhone),
    /// a file from the PC was saved (its name), or not (why)
    File(Result<String, String>),
    /// a decoded screen frame (RGBA) with the PC screen's full size
    Frame { seq: u64, rgba: Vec<u8>, w: usize, h: usize, full: (u32, u32), bytes: usize },
    /// the connection is gone and the phone tries again by itself (`waiting`: the PC cannot be found at all)
    Reconnecting { waiting: bool, reason: String },
    /// for good (the PC itself refused): no automatic retry
    Closed(String),
}

/// Waits between automatic reconnects, in seconds (the last one repeats).
const BACKOFF: [u64; 6] = [1, 2, 4, 8, 16, 30];
/// The phone pings this often; the PC answers, so a silent connection is a dead one.
const PING_EVERY: Duration = Duration::from_secs(10);
/// No frame for this long (pongs included): the connection is dead.
const READ_TIMEOUT: Duration = Duration::from_secs(25);

/// How one connection ended.
enum End {
    /// the app closed the session
    App,
    /// try again (`found`: the PC answered at all)
    Retry { reason: String, found: bool },
    Stop(String),
}

/// Decoded video pictures sent to the UI and not yet taken: a viewer that is behind skips pictures instead of queueing them.
pub static PENDING_FRAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub struct Session {
    pub to_pc: Sender<ToPc>,
    pub events: Receiver<Event>,
}

/// Open an encrypted session with `pc`. `wake` is called whenever an event arrives (to repaint the UI). The session
/// pings the PC, notices a dead connection within [`READ_TIMEOUT`] and reconnects by itself (with [`BACKOFF`]) until
/// the app drops it; only a refusal by the PC itself ends it for good.
/// `place`: where files from the PC go (none: this phone does not take any; the watch bridge).
pub fn open(pc: &Pc, phone_id: &str, place: Option<std::sync::Arc<dyn files::Place>>, wake: impl Fn() + Send + Sync + 'static) -> Session {
    let (to_pc, out_rx) = channel::<ToPc>();
    let (ev_tx, events) = channel();
    let pc = pc.clone();
    let phone_id = phone_id.to_string();
    let wake = std::sync::Arc::new(wake);
    let out_rx = std::sync::Arc::new(std::sync::Mutex::new(out_rx));
    std::thread::spawn(move || {
        let mut attempt = 0usize;
        loop {
            match connect_once(&pc, &phone_id, &place, &ev_tx, &out_rx, &wake, &mut attempt) {
                End::App => return,
                End::Stop(reason) => {
                    let _ = ev_tx.send(Event::Closed(reason));
                    wake();
                    return;
                }
                End::Retry { reason, found } => {
                    if ev_tx.send(Event::Reconnecting { waiting: !found, reason }).is_err() {
                        return;
                    }
                    wake();
                    let wait = Duration::from_secs(BACKOFF[attempt.min(BACKOFF.len() - 1)]);
                    attempt += 1;
                    let until = Instant::now() + wait;
                    while Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(200));
                        // what the app sent meanwhile is stale (it asks again when it sees Connected); gone: stop
                        let rx = out_rx.lock().unwrap();
                        loop {
                            match rx.try_recv() {
                                Ok(_) => continue,
                                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                            }
                        }
                    }
                }
            }
        }
    });
    Session { to_pc, events }
}

/// The sending side of a connection; several threads use it (sealing and writing under one lock keeps the frames in order).
pub struct Writer(std::sync::Mutex<(TcpStream, Cipher)>);

impl Writer {
    pub fn new(stream: TcpStream, seal: Cipher) -> Self {
        // a PC that takes nothing any more is gone
        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
        Self(std::sync::Mutex::new((stream, seal)))
    }
    pub fn send(&self, body: &[u8]) -> std::io::Result<()> {
        let mut g = self.0.lock().unwrap();
        let (stream, seal) = &mut *g;
        write_frame(stream, &seal.seal(body))
    }
    pub fn json(&self, m: &ToPc) -> std::io::Result<()> {
        self.send(&json_body(m))
    }
    pub fn close(&self) {
        let _ = self.0.lock().unwrap().0.shutdown(std::net::Shutdown::Both);
    }
}

impl files::Link for Writer {
    fn msg(&self, m: FileMsg) -> std::io::Result<()> {
        self.json(&ToPc::File(m))
    }
    fn body(&self, b: &[u8]) -> std::io::Result<()> {
        self.send(b)
    }
}

/// One connection, from finding the PC until it ends.
fn connect_once(
    pc: &Pc,
    phone_id: &str,
    place: &Option<std::sync::Arc<dyn files::Place>>,
    ev_tx: &Sender<Event>,
    out_rx: &std::sync::Arc<std::sync::Mutex<Receiver<ToPc>>>,
    wake: &std::sync::Arc<impl Fn() + Send + Sync + 'static>,
    attempt: &mut usize,
) -> End {
    // the PC proves the pairing key before anything is shown as connected
    let Reached { stream: mut c, client, found } = match connect_any(pc, phone_id) {
        Ok(x) => x,
        Err(e) if e.stop => return End::Stop(e.reason),
        Err(e) => return End::Retry { reason: e.reason, found: e.answered },
    };
    if let Some(w) = found.moved {
        let _ = ev_tx.send(Event::Moved(w));
    }
    let (route, host) = (found.route, found.host);
    let _ = c.set_read_timeout(Some(READ_TIMEOUT));
    let (seal, mut open, pc_name) = (client.seal, client.open, client.pc_name);
    *attempt = 0;
    let _ = ev_tx.send(Event::Connected { pc_name, route, host });
    wake();
    // writer: everything the UI sends, and a ping when it has been quiet
    let app_gone = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let Ok(w) = c.try_clone() else { return End::Retry { reason: "Connection lost".into(), found: true } };
    let out = std::sync::Arc::new(Writer::new(w, seal));
    let mut incoming = place.clone().map(|p| files::Receiver::new(p, files::MAX_SIZE));
    if incoming.is_some() {
        let _ = out.json(&ToPc::Features { list: vec![files::FEATURE.into()] });
    }
    {
        let (out, out_rx, app_gone, ended) = (out.clone(), out_rx.clone(), app_gone.clone(), ended.clone());
        std::thread::spawn(move || {
            let mut last = Instant::now();
            while !ended.load(std::sync::atomic::Ordering::SeqCst) {
                let m = out_rx.lock().unwrap().recv_timeout(Duration::from_millis(500));
                let m = match m {
                    Ok(m) => m,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) if last.elapsed() >= PING_EVERY => ToPc::Ping,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        app_gone.store(true, std::sync::atomic::Ordering::SeqCst);
                        break;
                    }
                };
                last = Instant::now();
                if out.json(&m).is_err() {
                    break;
                }
            }
            // the reader ends too
            out.close();
        });
    }
    let r = (|| -> Result<(), String> {
        // reader: answers and frames
        let mut video: Option<(oxide_remote_proto::video::Decoder, (u32, u32))> = None;
        let mut video_seq = 0u64;
        let answer = |a: FileMsg| {
            if let FileMsg::Done { ok, message, .. } = &a {
                let _ = ev_tx.send(Event::File(if *ok { Ok(message.clone()) } else { Err(message.clone()) }));
                wake();
            }
            out.json(&ToPc::File(a)).map_err(|e| format!("Connection lost: {e}"))
        };
        loop {
            let sealed = read_frame(&mut c).map_err(|e| format!("Connection lost: {e}"))?;
            let body = open.open(&sealed).ok_or("A damaged or forged message arrived; the connection was closed.")?;
            match body.first() {
                Some(&KIND_JSON) => {
                    match serde_json::from_slice::<ToPhone>(&body[1..]) {
                        // stored here and not by the UI, which does not run while the app is in the background
                        Ok(ToPhone::File(m)) => {
                            if let Some(a) = incoming.as_mut().and_then(|r| r.msg(&m)) {
                                answer(a)?;
                            }
                        }
                        Ok(m) => {
                            let _ = ev_tx.send(Event::Msg(m));
                        }
                        Err(_) => {}
                    }
                }
                Some(&files::KIND_FILE) => {
                    if let Some(a) = incoming.as_mut().and_then(|r| r.chunk(&body)) {
                        answer(a)?;
                    }
                    // nothing to draw
                    continue;
                }
                Some(&oxide_remote_proto::video::KIND_VIDEO) => {
                    // H.264 from another PC: every piece goes to the decoder as it arrives, the pictures come out on their own thread
                    if let Some(p) = oxide_remote_proto::video::Packet::decode(&body) {
                        let size = (p.width & !1, p.height & !1);
                        if p.start || video.as_ref().is_none_or(|(_, s)| *s != size) {
                            video = None;
                            if let Ok(mut d) = oxide_remote_proto::video::Decoder::start(size.0, size.1) {
                                let pics = d.pictures();
                                let (ev_tx, wake) = (ev_tx.clone(), wake.clone());
                                std::thread::spawn(move || {
                                    let mut seq = 0u64;
                                    while let Ok(rgba) = pics.recv() {
                                        if PENDING_FRAMES.load(std::sync::atomic::Ordering::Relaxed) >= 2 {
                                            continue;
                                        }
                                        seq += 1;
                                        PENDING_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                        let bytes = rgba.len() / 40;
                                        if ev_tx.send(Event::Frame { seq, rgba, w: size.0 as usize, h: size.1 as usize, full: size, bytes }).is_err() {
                                            break;
                                        }
                                        wake();
                                    }
                                });
                                video = Some((d, size));
                                video_seq += 1;
                            }
                        }
                        if let Some((d, _)) = video.as_mut() {
                            if d.feed(&p.data).is_err() {
                                video = None;
                            }
                        }
                    }
                    let _ = video_seq;
                }
                Some(&KIND_FRAME) => {
                    if let Some(f) = Frame::decode(&body) {
                        let bytes = f.jpeg.len();
                        if let Ok(img) = image::load_from_memory_with_format(&f.jpeg, image::ImageFormat::Jpeg) {
                            let img = img.to_rgba8();
                            let (w, h) = (img.width() as usize, img.height() as usize);
                            let _ = ev_tx.send(Event::Frame { seq: f.seq, rgba: img.into_raw(), w, h, full: (f.width, f.height), bytes });
                        }
                    }
                }
                _ => {}
            }
            wake();
        }
    })();
    ended.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = c.shutdown(std::net::Shutdown::Both);
    if app_gone.load(std::sync::atomic::Ordering::SeqCst) {
        return End::App;
    }
    End::Retry { reason: r.err().unwrap_or_else(|| "closed".into()), found: true }
}

/// How long the PC may take to answer one action of [`one_shot`].
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

/// Send a few actions in a short session (for example: ask one PC to wake another) and wait until the PC has answered
/// each: closing right after sending could lose them. The first action the PC refused or failed is the error.
pub fn one_shot(pc: &Pc, phone_id: &str, msgs: Vec<ToPc>) -> Result<(), String> {
    let Reached { stream: mut c, client, .. } = connect_any(pc, phone_id).map_err(|e| e.reason)?;
    let (mut seal, mut open) = (client.seal, client.open);
    let _ = c.set_read_timeout(Some(ANSWER_TIMEOUT));
    let mut failed = None;
    for m in msgs {
        write_frame(&mut c, &seal.seal(&json_body(&m))).map_err(|e| e.to_string())?;
        // every action is answered with one Done
        if !matches!(m, ToPc::Action { .. }) {
            continue;
        }
        loop {
            let sealed = read_frame(&mut c).map_err(|e| format!("{} did not answer: {e}", pc.name))?;
            let body = open.open(&sealed).ok_or("A damaged message arrived.")?;
            if body.first() != Some(&KIND_JSON) {
                continue;
            }
            if let Ok(ToPhone::Done { ok, message }) = serde_json::from_slice(&body[1..]) {
                if !ok && failed.is_none() {
                    failed = Some(message);
                }
                break;
            }
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Read and drop everything (used to make sure a stream is drained) — kept small on purpose.
#[allow(dead_code)]
pub fn drain(mut r: impl Read) {
    let mut b = [0u8; 4096];
    while matches!(r.read(&mut b), Ok(n) if n > 0) {}
}

#[cfg(test)]
#[path = "net_tests.rs"]
pub(crate) mod tests;
