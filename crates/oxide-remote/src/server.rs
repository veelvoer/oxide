//! The network side: discovery (UDP), pairing and encrypted sessions (TCP), screen streaming.
use std::{
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use oxide_ipc::InputCmd;
use oxide_remote_proto::*;

use crate::{actions, capture, stats::Sampler, store::{self, Phone, Store}};

pub use oxide_remote_proto::handshake::Pairing;
use oxide_remote_proto::{
    files::{self, FileMsg},
    handshake::{self as hs, Opened, PcHost},
    held::{HeldButtons, StreamSwitch},
};

#[derive(Clone)]
pub struct Shared {
    pub store: Arc<Mutex<Store>>,
    pub pairing: Arc<Mutex<Pairing>>,
    pub sampler: Sampler,
    pub reach: Arc<Mutex<crate::reach::Reach>>,
    /// connections that are still in the handshake (from the local network, from outside)
    pub local_handshakes: hs::Slots,
    /// the sessions open now
    pub live: oxide_remote_proto::sender::Live,
    /// the same sessions, for sending files to a phone
    pub peers: crate::files::Peers,
    pub remote_handshakes: hs::Slots,
}

pub fn discovery(shared: Shared) {
    std::thread::spawn(move || {
        let sock = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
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
            let a = Announce { id: s.pc_id, name: s.pc_name, port: TCP_PORT, macs: store::macs(), version: VERSION };
            let _ = sock.send_to(&serde_json::to_vec(&a).unwrap_or_default(), from);
        }
    });
}

pub fn listen(shared: Shared) -> std::io::Result<()> {
    let l = TcpListener::bind(("0.0.0.0", TCP_PORT))?;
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
        let _ = actions::spawn("notify-send", &["-a", "Oxide Remote", "Phone paired", &format!("{phone_name} can now see and control this PC.")]);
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

/// A session ends when nothing arrives for this long.
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// The same while the phone holds a mouse button down.
const DRAG_TIMEOUT: Duration = Duration::from_secs(25);

/// TCP keepalive: a phone that vanished (Wi-Fi gone) is noticed even while nothing is sent.
fn set_keepalive(c: &TcpStream) -> std::io::Result<()> {
    rustix::net::sockopt::set_socket_keepalive(c, true).map_err(std::io::Error::from)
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
    c.set_read_timeout(Some(IDLE_TIMEOUT))?;
    let _ = set_keepalive(&c);
    let sender = Sender::start(c.try_clone()?, to_phone)?;
    // listed while it is open: Settings shows it as connected, Forget closes it
    let _live = sh.live.add(&phone_id, sender.clone());
    // where to find this PC away from home, for next time
    let r = sh.reach.lock().map(|r| r.clone()).unwrap_or_default();
    let _ = sender.json(&ToPhone::Whereabouts(r.whereabouts()));
    let mut streaming = StreamSwitch::default();
    let mut held = HeldButtons::default();
    // files: from the phone, and to it (`oxide-ctl phone send`)
    let mut incoming: Option<files::Receiver> = None;
    let peer_name = s.phone(&phone_id).map(|p| p.name.clone()).unwrap_or_else(|| "Phone".into());
    let peer = sh.peers.add(&phone_id, &peer_name, sender.clone());
    let peer = &peer.1;
    let acked = Arc::new(AtomicU64::new(0));
    let mut screen_output: Option<String> = None;
    let mut watching = false;
    // the phone is told what music plays (until it is gone)
    let mut music_stop: Option<Arc<AtomicBool>> = None;
    let mut assistant = crate::assistant::Assistant::default();
    // clipboard sync: while it is on (Settings > Phone) a change of this PC's clipboard goes to the phone; what the phone sent
    // is remembered, so it does not come straight back
    let clip_last = Arc::new(Mutex::new(actions::clipboard()));
    let clip_stop = Arc::new(AtomicBool::new(false));
    {
        let (store, id) = (sh.store.clone(), phone_id.clone());
        let allowed = move || store.lock().ok().and_then(|s| s.phone(&id).map(|p| p.perms.clipboard)).unwrap_or(false);
        crate::clipsync::run(sender.clone(), clip_last.clone(), clip_stop.clone(), allowed);
    }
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
                // written here, before the next frame is read: the phone is never ahead of the disk
                if let Some(a) = incoming.as_mut().and_then(|r| r.chunk(&body)) {
                    sender.json(&ToPhone::File(a))?;
                }
                continue;
            }
            if body.first() != Some(&KIND_JSON) {
                continue;
            }
            let Ok(msg) = serde_json::from_slice::<ToPc>(&body[1..]) else { continue };
            if let Err(e) = oxide_remote_proto::perms::check(&perms, &msg, crate::actions::pc_locked, || oxide_config::Config::load().map(|c| c.remote.phone_unlock).unwrap_or(false)) {
                if matches!(msg, ToPc::Action { .. } | ToPc::Key { .. } | ToPc::Text { .. } | ToPc::Ask { .. } | ToPc::ClipboardGet | ToPc::ScreenStart { .. }) {
                    sender.json(&ToPhone::Done { ok: false, message: e.clone() })?;
                }
                if let ToPc::File(FileMsg::Start { id, .. }) = msg {
                    sender.json(&ToPhone::File(FileMsg::Done { id, ok: false, message: e.clone() }))?;
                }
                // control was switched off during a drag: its release is refused too, so let go here
                if !perms.input {
                    for button in held.take() {
                        let _ = actions::input(InputCmd::Button { button, pressed: false });
                    }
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
                    let outputs = capture::Capturer::new().map(|c| c.outputs()).unwrap_or_default();
                    let oxide = oxide_ipc::call(&oxide_ipc::Request::GetState).is_ok();
                    let os = std::fs::read_to_string("/etc/os-release")
                        .ok()
                        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string())))
                        .unwrap_or_else(|| "Linux".into());
                    reply(ToPhone::Info(oxide_remote_proto::PcInfo {
                        name: s.pc_name.clone(),
                        hostname: store::hostname(),
                        os,
                        macs: store::macs(),
                        can_capture: !outputs.is_empty(),
                        outputs,
                        oxide,
                        palette: {
                            let p = oxide_config::theme::palette(&oxide_config::Config::load().unwrap_or_default().theme);
                            vec![p.bg, p.surface, p.text, p.muted, p.accent, p.ink]
                        },
                        features: if oxide { vec![files::FEATURE.into(), crate::music::FEATURE.into(), "windows".into()] } else { vec![files::FEATURE.into()] },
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
                ToPc::ScreenStart { max_w, quality, fps, output, video } => {
                    screen_output = output.clone();
                    let on = streaming.start();
                    if video && oxide_remote_proto::video::available() {
                        stream_video(sender.clone(), on, output, max_w, fps);
                    } else {
                        stream_screen(sender.clone(), on, acked.clone(), output, max_w, quality, fps);
                    }
                }
                ToPc::ScreenStop => streaming.stop(),
                ToPc::FrameAck { seq } => {
                    acked.fetch_max(seq, Ordering::SeqCst);
                }
                ToPc::PointerTo { x, y } => {
                    if let Some((ox, oy, w, h)) = actions::output_geometry(screen_output.as_deref()) {
                        let _ = actions::input(InputCmd::Move { x: ox + x.clamp(0.0, 1.0) * w, y: oy + y.clamp(0.0, 1.0) * h });
                    }
                }
                ToPc::PointerBy { dx, dy } => {
                    let _ = actions::input(InputCmd::MoveBy { dx, dy });
                }
                ToPc::Click { button } => {
                    let _ = actions::input(InputCmd::Button { button: button.clone(), pressed: true });
                    let _ = actions::input(InputCmd::Button { button, pressed: false });
                }
                ToPc::ButtonState { button, pressed } => {
                    held.note(&button, pressed);
                    // the phone pings every 10 s: during a drag a silent link is noticed (and the button released) sooner
                    let _ = c.set_read_timeout(Some(if held.any() { DRAG_TIMEOUT } else { IDLE_TIMEOUT }));
                    let _ = actions::input(InputCmd::Button { button, pressed });
                }
                ToPc::Scroll { dx, dy } => {
                    let _ = actions::input(InputCmd::Scroll { dx, dy });
                }
                ToPc::Key { name, mods } => done(actions::input(InputCmd::Key { name, mods }))?,
                ToPc::Text { text } => done(actions::input(InputCmd::Type { text }))?,
                ToPc::Action { name, arg } => {
                    if name == "clipboard_set" {
                        *clip_last.lock().unwrap() = arg.clone().unwrap_or_default();
                    }
                    done(actions::action(&name, arg.as_deref()))?
                }
                ToPc::ClipboardGet => match actions::clipboard_to_share() {
                    Ok(text) => reply(ToPhone::Clipboard { text, auto: false })?,
                    Err(e) => done(Err(e))?,
                },
                ToPc::Ask { text } => {
                    if let Err(e) = assistant.send(&sender, serde_json::json!({"type": "user", "text": text})) {
                        done(Err(e))?
                    }
                }
                ToPc::AskConfirm { id, allow } => {
                    let _ = assistant.send(&sender, serde_json::json!({"type": "confirm_reply", "id": id, "allow": allow}));
                }
                ToPc::AskCancel => {
                    let _ = assistant.send(&sender, serde_json::json!({"type": "cancel"}));
                }
                ToPc::Features { list } => peer.takes_files.store(list.iter().any(|f| f == files::FEATURE), Ordering::SeqCst),
                ToPc::File(m @ (FileMsg::Ack { .. } | FileMsg::Done { .. })) => peer.acks.msg(&m),
                ToPc::File(m) => {
                    if let Some(a) = incoming.get_or_insert_with(crate::files::receiver).msg(&m) {
                        reply(ToPhone::File(a))?
                    }
                }
                ToPc::Music { json } => {
                    if serde_json::from_str::<serde_json::Value>(&json).is_ok_and(|v| v["do"] == "watch") {
                        if music_stop.is_none() {
                            let (to, stop) = (sender.clone(), Arc::new(AtomicBool::new(false)));
                            music_stop = Some(stop.clone());
                            crate::music::watch(move |m| to.json(m), stop);
                        }
                    } else if let Err(e) = crate::music::command(&json) {
                        done(Err(e))?
                    }
                }
                ToPc::Windows => reply(ToPhone::Windows { list: crate::apps::windows() })?,
                ToPc::Apps => reply(ToPhone::Apps { list: crate::apps::list() })?,
                ToPc::AskReset => {
                    let _ = assistant.send(&sender, serde_json::json!({"type": "reset"}));
                }
            }
        }
    })();
    streaming.stop();
    if let Some(s) = music_stop {
        s.store(true, Ordering::Relaxed);
    }
    // the link dropped during a drag: the button must not stay down
    for button in held.take() {
        let _ = actions::input(InputCmd::Button { button, pressed: false });
    }
    clip_stop.store(true, Ordering::Relaxed);
    if let Some(r) = incoming {
        crate::files::notify(&peer.name, r.saved);
    }
    assistant.stop();
    if watching {
        sh.sampler.watchers.fetch_sub(1, Ordering::Relaxed);
    }
    result
}

/// Capture, shrink, encode and send frames while `on`. Capturing and encoding run on two threads, so one frame is
/// encoded while the next is captured. At most two frames are in flight, so the phone always sees the newest
/// picture instead of a queue of old ones. A screen that does not change is sent once a second.
#[allow(clippy::too_many_arguments)]
fn stream_screen(sender: Arc<Sender>, on: Arc<AtomicBool>, acked: Arc<AtomicU64>, output: Option<String>, max_w: u32, quality: u8, fps: u8) {
    let (img_tx, img_rx) = std::sync::mpsc::sync_channel::<capture::Image>(1);
    let sent = Arc::new(AtomicU64::new(acked.load(Ordering::SeqCst)));
    // encoder: JPEG and send
    {
        let sender = sender.clone();
        let on = on.clone();
        let acked = acked.clone();
        let sent = sent.clone();
        std::thread::spawn(move || {
            let debug = std::env::var_os("OXIDE_REMOTE_DEBUG").is_some();
            let mut seq = acked.load(Ordering::SeqCst);
            while let Ok(img) = img_rx.recv() {
                if !on.load(Ordering::SeqCst) {
                    break;
                }
                let te = Instant::now();
                seq += 1;
                let f = Frame { seq, width: img.full.0, height: img.full.1, jpeg: capture::jpeg(&img, quality) };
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
        let mut cap = match capture::Capturer::new() {
            Ok(c) => c,
            Err(e) => {
                let _ = sender.json(&ToPhone::Done { ok: false, message: e });
                on.store(false, Ordering::SeqCst);
                return;
            }
        };
        let debug = std::env::var_os("OXIDE_REMOTE_DEBUG").is_some();
        let period = Duration::from_millis(1000 / fps.clamp(1, 60) as u64);
        let mut last_hash = 0u64;
        let mut last_sent = Instant::now() - Duration::from_secs(10);
        while on.load(Ordering::SeqCst) {
            let t0 = Instant::now();
            // the phone has not shown the last two frames yet: wait instead of piling up
            if sent.load(Ordering::SeqCst).saturating_sub(acked.load(Ordering::SeqCst)) >= 2 && last_sent.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(3));
                continue;
            }
            match cap.grab(output.as_deref(), max_w) {
                Ok(img) => {
                    if debug {
                        eprintln!("grab {} ms", t0.elapsed().as_millis());
                    }
                    // a cheap fingerprint: skip frames that did not change
                    let h = img.rgb.iter().step_by(97).fold(1469598103934665603u64, |h, b| (h ^ *b as u64).wrapping_mul(1099511628211));
                    if h != last_hash || last_sent.elapsed() > Duration::from_secs(1) {
                        last_hash = h;
                        if img_tx.send(img).is_err() {
                            break;
                        }
                        last_sent = Instant::now();
                    }
                }
                Err(e) => {
                    let _ = sender.json(&ToPhone::Done { ok: false, message: e });
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            if let Some(rest) = period.checked_sub(t0.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        // the capture ended: a new ScreenStart starts it again
        on.store(false, Ordering::SeqCst);
    });
}


/// PC to PC: the screen as H.264 (see `oxide_remote_proto::video`). Frames are grabbed, handed to the encoder and the stream
/// it makes is sent as it comes; when the link is busy the encoder blocks and so does the grabbing, so nothing queues up and
/// the delay stays as small as it can be.
fn stream_video(sender: Arc<Sender>, on: Arc<AtomicBool>, output: Option<String>, max_w: u32, fps: u8) {
    use oxide_remote_proto::video::{Encoder, Packet};
    std::thread::spawn(move || {
        let mut cap = match capture::Capturer::new() {
            Ok(c) => c,
            Err(e) => {
                let _ = sender.json(&ToPhone::Done { ok: false, message: e });
                on.store(false, Ordering::SeqCst);
                return;
            }
        };
        let fps = fps.clamp(1, 60) as u32;
        let period = Duration::from_micros(1_000_000 / fps as u64);
        let mut enc: Option<(Encoder, (u32, u32))> = None;
        let mut last_hash = 0u64;
        let mut last_sent = Instant::now() - Duration::from_secs(10);
        while on.load(Ordering::SeqCst) {
            let t0 = Instant::now();
            match cap.grab(output.as_deref(), max_w) {
                Ok(img) => {
                    let size = (img.width & !1, img.height & !1);
                    // only when the picture changed (a still picture sends one now and then, to keep the stream alive)
                    let h = img.rgb.iter().step_by(61).fold(1469598103934665603u64, |h, b| (h ^ *b as u64).wrapping_mul(1099511628211));
                    if h != last_hash || last_sent.elapsed() > Duration::from_millis(500) {
                        last_hash = h;
                        if enc.as_ref().is_none_or(|(_, s)| *s != size) {
                            let kbps = (size.0 * size.1 / 1000 * fps / 4).clamp(3000, 40_000);
                            match Encoder::start(size.0, size.1, fps, kbps) {
                                Ok(mut e) => {
                                    // the encoder's stream goes to the viewer on its own thread
                                    let out = e.output();
                                    let (sender, on) = (sender.clone(), on.clone());
                                    std::thread::spawn(move || {
                                        let mut first = true;
                                        while let Ok(data) = out.recv() {
                                            if !on.load(Ordering::SeqCst) {
                                                break;
                                            }
                                            let p = Packet { width: size.0, height: size.1, start: first, data };
                                            first = false;
                                            if sender.send(&p.encode()).is_err() {
                                                on.store(false, Ordering::SeqCst);
                                                break;
                                            }
                                        }
                                    });
                                    enc = Some((e, size));
                                }
                                Err(e) => {
                                    let _ = sender.json(&ToPhone::Done { ok: false, message: format!("ffmpeg: {e}") });
                                    on.store(false, Ordering::SeqCst);
                                    break;
                                }
                            }
                        }
                        if let Some((e, s)) = enc.as_mut() {
                            // cropped to the even size the encoder was started with
                            let row = img.width as usize * 3;
                            let ok = if img.width == s.0 && img.height == s.1 {
                                e.frame(&img.rgb)
                            } else {
                                let mut v = Vec::with_capacity((s.0 * s.1 * 3) as usize);
                                for y in 0..s.1 as usize {
                                    v.extend_from_slice(&img.rgb[y * row..y * row + s.0 as usize * 3]);
                                }
                                e.frame(&v)
                            };
                            if ok.is_err() {
                                break;
                            }
                        }
                        last_sent = Instant::now();
                    }
                }
                Err(e) => {
                    let _ = sender.json(&ToPhone::Done { ok: false, message: e });
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            if let Some(rest) = period.checked_sub(t0.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        on.store(false, Ordering::SeqCst);
        drop(enc);
    });
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
