//! The network side: discovery (UDP), pairing and encrypted sessions (TCP), screen streaming.
use std::{
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use oxide_remote_proto::*;

use crate::{
    platform::{self as plat, Capturer},
    stats::Sampler,
    store::{self, Phone, Store},
};

pub use oxide_remote_proto::handshake::Pairing;
use oxide_remote_proto::handshake::{self as hs, Opened, PcHost};

#[derive(Clone)]
pub struct Shared {
    pub store: Arc<Mutex<Store>>,
    pub pairing: Arc<Mutex<Pairing>>,
    pub sampler: Sampler,
    pub reach: Arc<Mutex<crate::reach::Reach>>,
    /// text for the window: what happened last (a phone connected, …)
    pub log: Arc<Mutex<Vec<String>>>,
    /// connections that are still in the handshake (from the local network, from outside)
    pub local_handshakes: hs::Slots,
    /// the sessions open now
    pub live: oxide_remote_proto::sender::Live,
    pub remote_handshakes: hs::Slots,
}

/// The ports (the normal ones; OXIDE_REMOTE_HOST_PORT changes them for testing next to another daemon).
pub fn tcp_port() -> u16 {
    std::env::var("OXIDE_REMOTE_HOST_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(TCP_PORT)
}
pub fn discovery_port() -> u16 {
    std::env::var("OXIDE_REMOTE_HOST_DISCOVERY").ok().and_then(|p| p.parse().ok()).unwrap_or(DISCOVERY_PORT)
}

pub fn discovery(shared: Shared) {
    std::thread::spawn(move || {
        let sock = match UdpSocket::bind(("0.0.0.0", discovery_port())) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("oxide-remoted: discovery port {DISCOVERY_PORT} unavailable: {e}");
                return;
            }
        };
        let mut buf = [0u8; 256];
        loop {
            let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
            if &buf[..n] != DISCOVER {
                continue;
            }
            let s = shared.store.lock().map(|s| s.clone()).unwrap_or_default();
            let a = Announce { id: s.pc_id, name: s.pc_name, port: tcp_port(), macs: store::macs(), version: VERSION };
            let _ = sock.send_to(&serde_json::to_vec(&a).unwrap_or_default(), from);
        }
    });
}

pub fn listen(shared: Shared) -> std::io::Result<()> {
    let l = TcpListener::bind(("0.0.0.0", tcp_port()))?;
    for c in l.incoming().flatten() {
        let sh = shared.clone();
        std::thread::spawn(move || {
            let _ = c.set_nodelay(true);
            if let Err(e) = handle(c, sh) {
                eprintln!("oxide-remoted: connection ended: {e}");
            }
        });
    }
    Ok(())
}

/// What the shared handshake needs from this daemon.
struct Host<'a>(&'a Shared);

impl PcHost for Host<'_> {
    fn pc(&self) -> (String, String) {
        self.0.store.lock().map(|s| (s.pc_id.clone(), s.pc_name.clone())).unwrap_or_default()
    }
    fn macs(&self) -> Vec<String> {
        store::macs()
    }
    fn ltk(&self, phone_id: &str) -> Option<[u8; 32]> {
        let s = self.0.store.lock().ok()?;
        unhex(&s.phone(phone_id)?.ltk).and_then(|v| v.try_into().ok())
    }
    fn allow_legacy(&self) -> bool {
        self.0.store.lock().map(|s| s.allow_legacy_pairing).unwrap_or(false)
    }
    fn paired(&self, phone_id: &str, phone_name: &str, ltk: [u8; 32], ip: String) {
        if let Ok(mut st) = self.0.store.lock() {
            st.phones.retain(|p| p.id != phone_id);
            st.phones.push(Phone { id: phone_id.into(), name: phone_name.into(), ltk: hex(&ltk), paired: store::now(), last_seen: store::now(), ip, ..Default::default() });
            st.save();
        }
        if let Ok(mut l) = self.0.log.lock() {
            l.push(format!("{phone_name} was paired."));
        }
    }
}

fn handle(mut c: TcpStream, sh: Shared) -> std::io::Result<()> {
    let local = c.peer_addr().map(|a| is_local(a.ip())).unwrap_or(false);
    // from the internet: only with "Reach this PC from anywhere", never pairing (the handshake refuses it)
    if !local && !sh.reach.lock().map(|r| r.on).unwrap_or(false) {
        return Ok(());
    }
    // a few handshakes at a time: unauthenticated connections cannot pile up threads
    let slot = if local { sh.local_handshakes.take(hs::MAX_PENDING_LOCAL) } else { sh.remote_handshakes.take(hs::MAX_PENDING_REMOTE) };
    let Some(slot) = slot else { return Ok(()) };
    match hs::accept(&mut c, local, &sh.pairing, &Host(&sh))? {
        Opened::Session { phone_id, from_phone, to_phone, first } => {
            drop(slot);
            session(c, sh, phone_id, from_phone, to_phone, first)
        }
        Opened::Done => Ok(()),
    }
}

/// Sends encrypted messages; shared by the request loop and the screen threads (see `oxide_remote_proto::sender`).
pub use oxide_remote_proto::sender::Sender;

/// No portable keepalive in std: the phone pings every 10 s and the 60 s read timeout ends a dead session.
fn set_keepalive(_c: &TcpStream) -> std::io::Result<()> {
    Ok(())
}

/// Files from the phone go to the Downloads folder.
fn receiver() -> files::Receiver {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let free = |dir: &std::path::Path| {
        let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
        disks.iter().filter(|d| dir.starts_with(d.mount_point())).max_by_key(|d| d.mount_point().as_os_str().len()).map(|d| d.available_space())
    };
    files::Receiver::new(Arc::new(files::Folder { dir: home.join("Downloads"), free }), files::MAX_SIZE)
}

fn session(mut c: TcpStream, sh: Shared, phone_id: String, mut from_phone: Cipher, to_phone: Cipher, mut first: Option<Vec<u8>>) -> std::io::Result<()> {
    let s = sh.store.lock().map(|s| s.clone()).unwrap_or_default();
    if let Ok(mut st) = sh.store.lock() {
        if let Some(p) = st.phones.iter_mut().find(|p| p.id == phone_id) {
            p.last_seen = store::now();
            if let Ok(a) = c.peer_addr() {
                if is_local(a.ip()) {
                    p.ip = a.ip().to_string();
                }
            }
        }
        st.save();
    }
    c.set_read_timeout(Some(Duration::from_secs(60)))?;
    let _ = set_keepalive(&c);
    let sender = Sender::start(c.try_clone()?, to_phone)?;
    // listed while it is open: Settings shows it as connected, Forget closes it
    let _live = sh.live.add(&phone_id, sender.clone());
    // where to find this PC away from home, for next time
    let r = sh.reach.lock().map(|r| r.clone()).unwrap_or_default();
    let _ = sender.json(&ToPhone::Whereabouts(r.whereabouts()));
    let mut streaming = oxide_remote_proto::held::StreamSwitch::default();
    let mut held = oxide_remote_proto::held::HeldButtons::default();
    let mut incoming: Option<files::Receiver> = None;
    let acked = Arc::new(AtomicU64::new(0));
    let mut watching = false;
    let result = (|| -> std::io::Result<()> {
        loop {
            let body = match first.take() {
                Some(b) => b,
                None => {
                    let sealed = read_frame(&mut c)?;
                    from_phone.open(&sealed).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad frame (wrong key?)"))?
                }
            };
            // checked on every message: a change in Settings > Phone (or Forget) counts at once
            let Some(perms) = sh.store.lock().ok().and_then(|st| st.phone(&phone_id).map(|p| p.perms)) else {
                return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the phone was forgotten"));
            };
            if let Some(r) = incoming.as_mut().filter(|_| !perms.files) {
                for a in r.abort("This phone may not send files any more.") {
                    sender.json(&ToPhone::File(a))?;
                }
            }
            if body.first() == Some(&files::KIND_FILE) {
                if let Some(a) = incoming.as_mut().and_then(|r| r.chunk(&body)) {
                    sender.json(&ToPhone::File(a))?;
                }
                continue;
            }
            if body.first() != Some(&KIND_JSON) {
                continue;
            }
            let Ok(msg) = serde_json::from_slice::<ToPc>(&body[1..]) else { continue };
            if let Err(e) = oxide_remote_proto::perms::check(&perms, &msg, || false, || false) {
                if let ToPc::File(files::FileMsg::Start { id, .. }) = msg {
                    sender.json(&ToPhone::File(files::FileMsg::Done { id, ok: false, message: e.clone() }))?;
                }
                if matches!(msg, ToPc::Action { .. } | ToPc::Key { .. } | ToPc::Text { .. } | ToPc::Ask { .. } | ToPc::ClipboardGet | ToPc::ScreenStart { .. }) {
                    sender.json(&ToPhone::Done { ok: false, message: e })?;
                }
                continue;
            }
            let reply = |m: ToPhone| sender.json(&m);
            let done = |r: Result<(), String>| {
                let (ok, message) = match r {
                    Ok(()) => (true, String::new()),
                    Err(e) => (false, e),
                };
                sender.json(&ToPhone::Done { ok, message })
            };
            match msg {
                ToPc::Ping => reply(ToPhone::Pong)?,
                ToPc::Info => {
                    reply(ToPhone::Info(oxide_remote_proto::PcInfo {
                        name: s.pc_name.clone(),
                        hostname: store::hostname(),
                        os: plat::os_name(),
                        macs: store::macs(),
                        can_capture: true,
                        outputs: vec!["Screen".into()],
                        oxide: false,
                        palette: vec![],
                        features: vec![files::FEATURE.into()],
                    }))?
                }
                ToPc::Stats => {
                    if !watching {
                        watching = true;
                        sh.sampler.watchers.fetch_add(1, Ordering::Relaxed);
                    }
                    let st = sh.sampler.latest.lock().map(|s| s.clone()).unwrap_or_default();
                    reply(ToPhone::Stats(st))?
                }
                ToPc::ScreenStart { max_w, quality, fps, .. } => {
                    stream_screen(sender.clone(), streaming.start(), acked.clone(), max_w, quality, fps);
                }
                ToPc::ScreenStop => streaming.stop(),
                ToPc::FrameAck { seq } => {
                    acked.fetch_max(seq, Ordering::SeqCst);
                }
                ToPc::PointerTo { x, y } => plat::pointer_to(x, y),
                ToPc::PointerBy { dx, dy } => plat::pointer_by(dx, dy),
                ToPc::Click { button } => {
                    plat::button(&button, true);
                    plat::button(&button, false);
                }
                ToPc::ButtonState { button, pressed } => {
                    held.note(&button, pressed);
                    // during a drag a silent link is noticed (and the button released) sooner
                    let _ = c.set_read_timeout(Some(Duration::from_secs(if held.any() { 25 } else { 60 })));
                    plat::button(&button, pressed)
                }
                ToPc::Scroll { dx, dy } => plat::scroll(dx, dy),
                ToPc::Key { name, mods } => done(plat::key(&name, &mods))?,
                ToPc::Text { text } => done(plat::text(&text))?,
                ToPc::Action { name, arg } => done(plat::action(&name, arg.as_deref()))?,
                ToPc::ClipboardGet => reply(ToPhone::Clipboard { text: arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default(), auto: false })?,
                // the assistant lives on the Linux desktop
                ToPc::Ask { .. } => done(Err("The assistant is only available on Oxide (Linux) PCs.".into()))?,
                ToPc::AskConfirm { .. } | ToPc::AskCancel | ToPc::AskReset | ToPc::Features { .. } | ToPc::Music { .. } | ToPc::Windows | ToPc::Apps => {}
                ToPc::File(m) => {
                    if let Some(a) = incoming.get_or_insert_with(receiver).msg(&m) {
                        reply(ToPhone::File(a))?
                    }
                }
            }
        }
    })();
    streaming.stop();
    // the link dropped during a drag: the button must not stay down
    for b in held.take() {
        plat::button(&b, false);
    }
    if watching {
        sh.sampler.watchers.fetch_sub(1, Ordering::Relaxed);
    }
    result
}

/// Capture, shrink, encode and send frames while `on`, with as little delay as possible:
/// * capturing and encoding run on two threads, joined by a one-slot mailbox: the capture thread always replaces the
///   waiting picture, so the encoder takes the newest one and an old picture is never sent;
/// * at most two frames are in flight (the phone acknowledges every frame it showed), so a slow link never builds a
///   queue (it just lowers the frame rate);
/// * on Windows the screen is only captured when it changed (DXGI), so a still screen costs nothing.
#[allow(clippy::too_many_arguments)]
fn stream_screen(sender: Arc<Sender>, on: Arc<AtomicBool>, acked: Arc<AtomicU64>, max_w: u32, quality: u8, fps: u8) {
    use std::sync::Condvar;
    let slot: Arc<(Mutex<Option<plat::Image>>, Condvar)> = Arc::new((Mutex::new(None), Condvar::new()));
    let sent = Arc::new(AtomicU64::new(acked.load(Ordering::SeqCst)));
    // encoder: JPEG and send
    {
        let (sender, on, acked, sent, slot) = (sender.clone(), on.clone(), acked.clone(), sent.clone(), slot.clone());
        std::thread::spawn(move || {
            let debug = std::env::var_os("OXIDE_REMOTE_DEBUG").is_some();
            let mut seq = acked.load(Ordering::SeqCst);
            while on.load(Ordering::SeqCst) {
                let img = {
                    let (m, cv) = &*slot;
                    let mut g = m.lock().unwrap();
                    loop {
                        if let Some(i) = g.take() {
                            break Some(i);
                        }
                        if !on.load(Ordering::SeqCst) {
                            break None;
                        }
                        g = cv.wait_timeout(g, Duration::from_millis(200)).unwrap().0;
                    }
                };
                let Some(img) = img else { break };
                let te = Instant::now();
                seq += 1;
                let f = Frame { seq, width: img.full.0, height: img.full.1, jpeg: plat::jpeg(&img, quality) };
                if debug {
                    eprintln!("frame {seq}: encode {} ms, {} KB", te.elapsed().as_millis(), f.jpeg.len() / 1024);
                }
                if sender.send(&f.encode()).is_err() {
                    on.store(false, Ordering::SeqCst);
                    break;
                }
                sent.store(seq, Ordering::SeqCst);
            }
        });
    }
    std::thread::spawn(move || {
        let mut cap = match Capturer::new() {
            Ok(c) => c,
            Err(e) => {
                let _ = sender.json(&ToPhone::Done { ok: false, message: e });
                on.store(false, Ordering::SeqCst);
                return;
            }
        };
        let debug = std::env::var_os("OXIDE_REMOTE_DEBUG").is_some();
        let period = Duration::from_millis(1000 / fps.clamp(1, 120) as u64);
        let mut last = Instant::now() - Duration::from_secs(10);
        while on.load(Ordering::SeqCst) {
            let t0 = Instant::now();
            // the phone has not shown the last two frames yet: wait instead of piling up
            if sent.load(Ordering::SeqCst).saturating_sub(acked.load(Ordering::SeqCst)) >= 2 && last.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            // not faster than the wanted frame rate
            // (elapsed once: asked twice it can grow past `period` in between and the subtraction would panic)
            if let Some(rest) = period.checked_sub(last.elapsed()) {
                std::thread::sleep(rest);
            }
            match cap.grab(max_w) {
                Ok(Some(img)) => {
                    if debug {
                        eprintln!("grab {} ms", t0.elapsed().as_millis());
                    }
                    let (m, cv) = &*slot;
                    *m.lock().unwrap() = Some(img);
                    cv.notify_one();
                    last = Instant::now();
                }
                Ok(None) => {}
                Err(e) => {
                    // the capture is lost (lock screen, another resolution): try again
                    let _ = sender.json(&ToPhone::Done { ok: false, message: e });
                    std::thread::sleep(Duration::from_millis(800));
                    if let Ok(c) = Capturer::new() {
                        cap = c;
                    }
                }
            }
        }
        // the capture ended (or failed): a new ScreenStart starts it again
        on.store(false, Ordering::SeqCst);
        slot.1.notify_all();
    });
}
