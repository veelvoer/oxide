//! The network side: discovery (UDP), pairing and encrypted sessions (TCP), screen streaming.
use std::{
    io::Write,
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

/// Pairing mode: the code and until when it is valid, and the failed tries.
#[derive(Default)]
pub struct Pairing {
    pub code: Option<(String, Instant)>,
    pub failures: u32,
}

#[derive(Clone)]
pub struct Shared {
    pub store: Arc<Mutex<Store>>,
    pub pairing: Arc<Mutex<Pairing>>,
    pub sampler: Sampler,
    pub reach: Arc<Mutex<crate::reach::Reach>>,
    /// connections from outside the local network that are still in the handshake
    pub remote_handshakes: Arc<std::sync::atomic::AtomicUsize>,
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
            let a = Announce { id: s.pc_id, name: s.pc_name, port: TCP_PORT, macs: store::macs(), version: 1 };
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

fn refuse(c: &mut TcpStream, reason: &str) -> std::io::Result<()> {
    write_hello(c, &Hello::Refused { reason: reason.into() })
}

fn handle(mut c: TcpStream, sh: Shared) -> std::io::Result<()> {
    let local = c.peer_addr().map(|a| is_local(a.ip())).unwrap_or(false);
    if local {
        c.set_read_timeout(Some(Duration::from_secs(120)))?;
        return match read_hello(&mut c)? {
            Hello::PairHello { phone_id, phone_name, epk } => pair(c, sh, phone_id, phone_name, epk),
            Hello::Hello { phone_id, nonce } => session(c, sh, phone_id, nonce),
            _ => refuse(&mut c, "unexpected message"),
        };
    }
    // from the internet: only paired phones, a short handshake, a few at a time, never pairing
    if !sh.reach.lock().map(|r| r.on).unwrap_or(false) {
        return Ok(());
    }
    use std::sync::atomic::Ordering::SeqCst;
    if sh.remote_handshakes.fetch_add(1, SeqCst) >= 6 {
        sh.remote_handshakes.fetch_sub(1, SeqCst);
        return Ok(());
    }
    c.set_read_timeout(Some(Duration::from_secs(8)))?;
    let hello = read_hello(&mut c);
    sh.remote_handshakes.fetch_sub(1, SeqCst);
    match hello? {
        Hello::Hello { phone_id, nonce } => session(c, sh, phone_id, nonce),
        Hello::PairHello { .. } => refuse(&mut c, "Pairing works only on the same network as the PC."),
        _ => Ok(()),
    }
}

fn pair(mut c: TcpStream, sh: Shared, phone_id: String, phone_name: String, epk: String) -> std::io::Result<()> {
    let code = {
        let p = sh.pairing.lock().unwrap();
        p.code.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(c, _)| c.clone())
    };
    // every guess counts before it is checked: handshakes that run in parallel cannot all get a free try
    {
        let mut p = sh.pairing.lock().unwrap();
        p.failures += 1;
        if p.failures > 3 {
            p.code = None;
            drop(p);
            return refuse(&mut c, "Too many tries. Press \"Pair a phone\" on the PC again.");
        }
    }
    let Some(code) = code else { return refuse(&mut c, "This PC is not waiting for a phone. Open Settings > Phone on the PC and press \"Pair a phone\".") };
    let Some(phone_epk) = unhex(&epk).and_then(|v| <[u8; 32]>::try_from(v).ok()) else { return refuse(&mut c, "bad key") };
    let key = PairKey::new();
    let s = sh.store.lock().map(|s| s.clone()).unwrap_or_default();
    write_hello(&mut c, &Hello::PairChallenge { pc_id: s.pc_id.clone(), pc_name: s.pc_name.clone(), epk: hex(&key.public), macs: store::macs() })?;
    let Hello::PairProof { mac } = read_hello(&mut c)? else { return refuse(&mut c, "unexpected message") };
    let shared = key.shared(&phone_epk);
    let (confirm, ltk) = pair_keys(&shared, &code, &phone_epk, &key.public);
    if !check_proof(&confirm, "phone", &mac) {
        return refuse(&mut c, "Wrong code.");
    }
    {
        let mut st = sh.store.lock().unwrap();
        st.phones.retain(|p| p.id != phone_id);
        let ip = c.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
        st.phones.push(Phone { id: phone_id, name: phone_name.clone(), ltk: hex(&ltk), paired: store::now(), last_seen: store::now(), ip });
        st.save();
        sh.pairing.lock().unwrap().code = None;
    }
    let _ = std::process::Command::new("notify-send").args(["-a", "Oxide Remote", "Phone paired", &format!("{phone_name} can now see and control this PC.")]).spawn();
    write_hello(&mut c, &Hello::PairOk { mac: proof(&confirm, "pc") })
}

/// Sends encrypted messages; shared by the request loop and the screen thread.
pub struct Sender {
    stream: TcpStream,
    cipher: Cipher,
}

impl Sender {
    fn send(&mut self, body: &[u8]) -> std::io::Result<()> {
        let sealed = self.cipher.seal(body);
        write_frame(&mut self.stream, &sealed)
    }
    pub fn json(&mut self, m: &ToPhone) -> std::io::Result<()> {
        self.send(&json_body(m))
    }
}

fn session(mut c: TcpStream, sh: Shared, phone_id: String, nonce: String) -> std::io::Result<()> {
    let s = sh.store.lock().map(|s| s.clone()).unwrap_or_default();
    let Some(phone) = s.phone(&phone_id).cloned() else { return refuse(&mut c, "This phone is not paired with this PC (any more). Pair it again.") };
    let (Some(ltk), Some(phone_nonce)) = (unhex(&phone.ltk).and_then(|v| <[u8; 32]>::try_from(v).ok()), unhex(&nonce)) else { return refuse(&mut c, "bad key") };
    let pc_nonce = random::<16>();
    write_hello(&mut c, &Hello::HelloOk { nonce: hex(&pc_nonce), pc_name: s.pc_name.clone(), pc_id: s.pc_id.clone() })?;
    let (mut from_phone, to_phone) = oxide_remote_proto::session(&ltk, &phone_nonce, &pc_nonce);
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
    let sender = Arc::new(Mutex::new(Sender { stream: c.try_clone()?, cipher: to_phone }));
    // where to find this PC away from home, for next time
    let r = sh.reach.lock().map(|r| r.clone()).unwrap_or_default();
    let _ = sender.lock().unwrap().json(&ToPhone::Whereabouts(r.whereabouts()));
    let streaming = Arc::new(AtomicBool::new(false));
    let acked = Arc::new(AtomicU64::new(0));
    let mut screen_output: Option<String> = None;
    let mut watching = false;
    let mut assistant = crate::assistant::Assistant::default();
    // clipboard sync: while it is on (Settings > Phone) a change of this PC's clipboard goes to the phone; what the phone sent
    // is remembered, so it does not come straight back
    let clip_last = Arc::new(Mutex::new(actions::clipboard()));
    let clip_stop = Arc::new(AtomicBool::new(false));
    {
        let (last, stop, sender) = (clip_last.clone(), clip_stop.clone(), sender.clone());
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1000));
                if !oxide_config::Config::load().map(|c| c.remote.clipboard_sync).unwrap_or(false) {
                    continue;
                }
                let t = actions::clipboard();
                let changed = {
                    let mut l = last.lock().unwrap();
                    let c = !t.is_empty() && t.len() < 1_000_000 && *l != t;
                    if c {
                        *l = t.clone();
                    }
                    c
                };
                if changed && sender.lock().unwrap().json(&ToPhone::Clipboard { text: t, auto: true }).is_err() {
                    break;
                }
            }
        });
    }
    let result = (|| -> std::io::Result<()> {
        loop {
            let sealed = read_frame(&mut c)?;
            let body = from_phone.open(&sealed).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad frame (wrong key?)"))?;
            if body.first() != Some(&KIND_JSON) {
                continue;
            }
            let Ok(msg) = serde_json::from_slice::<ToPc>(&body[1..]) else { continue };
            let reply = |m: ToPhone| sender.lock().unwrap().json(&m);
            let done = |r: Result<(), String>| {
                let (ok, message) = match r {
                    Ok(()) => (true, String::new()),
                    Err(e) => (false, e),
                };
                sender.lock().unwrap().json(&ToPhone::Done { ok, message })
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
                    if !streaming.swap(true, Ordering::SeqCst) {
                        if video && oxide_remote_proto::video::available() {
                            stream_video(sender.clone(), streaming.clone(), output, max_w, fps);
                        } else {
                            stream_screen(sender.clone(), streaming.clone(), acked.clone(), output, max_w, quality, fps);
                        }
                    }
                }
                ToPc::ScreenStop => streaming.store(false, Ordering::SeqCst),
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
                ToPc::ClipboardGet => reply(ToPhone::Clipboard { text: actions::clipboard(), auto: false })?,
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
                ToPc::AskReset => {
                    let _ = assistant.send(&sender, serde_json::json!({"type": "reset"}));
                }
            }
        }
    })();
    streaming.store(false, Ordering::SeqCst);
    clip_stop.store(true, Ordering::Relaxed);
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
fn stream_screen(sender: Arc<Mutex<Sender>>, on: Arc<AtomicBool>, acked: Arc<AtomicU64>, output: Option<String>, max_w: u32, quality: u8, fps: u8) {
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
                if sender.lock().unwrap().send(&f.encode()).is_err() {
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
                let _ = sender.lock().unwrap().json(&ToPhone::Done { ok: false, message: e });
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
                    let _ = sender.lock().unwrap().json(&ToPhone::Done { ok: false, message: e });
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            let spent = t0.elapsed();
            if spent < period {
                std::thread::sleep(period - spent);
            }
        }
        let _ = sender.lock().map(|mut s| s.stream.flush());
    });
}


/// PC to PC: the screen as H.264 (see `oxide_remote_proto::video`). Frames are grabbed, handed to the encoder and the stream
/// it makes is sent as it comes; when the link is busy the encoder blocks and so does the grabbing, so nothing queues up and
/// the delay stays as small as it can be.
fn stream_video(sender: Arc<Mutex<Sender>>, on: Arc<AtomicBool>, output: Option<String>, max_w: u32, fps: u8) {
    use oxide_remote_proto::video::{Encoder, Packet};
    std::thread::spawn(move || {
        let mut cap = match capture::Capturer::new() {
            Ok(c) => c,
            Err(e) => {
                let _ = sender.lock().unwrap().json(&ToPhone::Done { ok: false, message: e });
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
                                            if sender.lock().unwrap().send(&p.encode()).is_err() {
                                                on.store(false, Ordering::SeqCst);
                                                break;
                                            }
                                        }
                                    });
                                    enc = Some((e, size));
                                }
                                Err(e) => {
                                    let _ = sender.lock().unwrap().json(&ToPhone::Done { ok: false, message: format!("ffmpeg: {e}") });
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
                    let _ = sender.lock().unwrap().json(&ToPhone::Done { ok: false, message: e });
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
