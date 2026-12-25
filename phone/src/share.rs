//! Sending to a PC: what another app shared with this one (files, photos, text, links; Android's share sheet), and the
//! clipboard from the Quick Settings tile. Each uses a short session of its own, so it does not matter whether the app is
//! connected to the PC, and a big file does not hold up the pointer.
use std::{
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use egui::{vec2, Align2, Color32, Pos2, RichText, Sense, Vec2};
use oxide_remote_proto::{
    files::{self, Acks},
    *,
};
use serde::Deserialize;

use crate::{
    net::{self, Reached, Writer},
    platform,
    store::{Pc, Store},
    theme::*,
    ui::{self, ic, tap, Kind},
};

/// The most text a PC's clipboard gets.
const MAX_TEXT: usize = 1_000_000;

// ------------------------------------------------------------------ sending

/// One file to send.
pub struct Source {
    pub read: Box<dyn Read + Send>,
    /// its size, when that is certain
    pub exact: Option<u64>,
    /// its size as the app that shared it says (0: unknown)
    pub about: u64,
}

/// Reads at least `left` more bytes or fails: an app that stops halfway while it hands over a file (a cloud download that
/// broke off) looks like the end of the file otherwise.
struct AtLeast {
    read: Box<dyn Read + Send>,
    left: u64,
}

impl Read for AtLeast {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.read.read(b)?;
        self.left = self.left.saturating_sub(n as u64);
        if n == 0 && !b.is_empty() && self.left > 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the app that shared it stopped halfway"));
        }
        Ok(n)
    }
}

pub struct Item {
    pub name: String,
    pub open: Box<dyn FnOnce() -> Result<Source, String> + Send>,
}

/// How far it is: which file (from 0), its bytes that arrived, and its size (0: unknown).
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Step {
    pub file: usize,
    pub sent: u64,
    pub size: u64,
}

/// Send files to `pc`, one after the other. `step` returns false to stop. The first file that fails ends it.
pub fn send_files(pc: &Pc, phone_id: &str, items: Vec<Item>, step: &mut dyn FnMut(Step) -> bool) -> Result<Vec<String>, String> {
    let Reached { stream, client, .. } = net::connect_any(pc, phone_id).map_err(|e| e.reason)?;
    let mut c = stream.try_clone().map_err(|e| e.to_string())?;
    // (the PC has nothing to say while a slow app here hands over its file)
    let _ = c.set_read_timeout(Some(Duration::from_secs(120)));
    let out = Writer::new(stream, client.seal);
    let acks = Arc::new(Acks::default());
    let (info_tx, info) = std::sync::mpsc::channel();
    {
        let (acks, mut open) = (acks.clone(), client.open);
        std::thread::spawn(move || {
            while let Some(body) = read_frame(&mut c).ok().and_then(|f| open.open(&f)) {
                match body.split_first().and_then(|(k, j)| (*k == KIND_JSON).then(|| serde_json::from_slice::<ToPhone>(j).ok()).flatten()) {
                    Some(ToPhone::Info(i)) => {
                        let _ = info_tx.send(i);
                    }
                    Some(ToPhone::File(m)) => acks.msg(&m),
                    _ => {}
                }
            }
            acks.close("The connection was lost.");
        });
    }
    let r = (|| {
        out.json(&ToPc::Info).map_err(|e| e.to_string())?;
        let info = info.recv_timeout(Duration::from_secs(15)).map_err(|_| format!("{} did not answer.", pc.name))?;
        if !info.features.iter().any(|f| f == files::FEATURE) {
            return Err(format!("The Oxide on {} is too old to receive files: update it, then try again.", pc.name));
        }
        let mut saved = vec![];
        for (file, item) in items.into_iter().enumerate() {
            let src = (item.open)().map_err(|e| format!("{}: {e}", item.name))?;
            let size = src.exact.unwrap_or(src.about);
            let mut read = AtLeast { read: src.read, left: size };
            if !step(Step { file, sent: 0, size }) {
                return Err("Cancelled.".into());
            }
            let name = files::send(&out, &acks, &item.name, src.exact, &mut read, &mut |sent| step(Step { file, sent, size })).map_err(|e| format!("{}: {e}", item.name))?;
            saved.push(name);
        }
        Ok(saved)
    })();
    out.close();
    r
}

/// Put text on the PC's clipboard.
pub fn send_text(pc: &Pc, phone_id: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("There is no text to send.".into());
    }
    if text.len() > MAX_TEXT {
        return Err(format!("The text is too long ({}).", files::human(text.len() as u64)));
    }
    net::one_shot(pc, phone_id, vec![ToPc::Action { name: "clipboard_set".into(), arg: Some(text.into()) }])
}

/// The PC for the clipboard tile, which cannot ask: the one used last.
fn usual_pc(store: &Store) -> Option<&Pc> {
    store.pcs.iter().find(|p| p.id == store.last_pc).or_else(|| store.pcs.first())
}

/// For the clipboard tile and "Clipboard on my PC" in the share sheet: what to tell the user.
pub fn send_clip(dir: &Path, text: &str) -> String {
    let store = Store::load(dir.to_path_buf());
    let Some(pc) = usual_pc(&store) else { return "Pair a PC in Oxide Remote first.".into() };
    match send_text(pc, &store.phone_id, text) {
        Ok(()) => format!("On {}'s clipboard", pc.name),
        Err(e) => e,
    }
}

// ------------------------------------------------------------------ the sheet

/// What another app shared.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Shared {
    pub text: String,
    pub files: Vec<SharedFile>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedFile {
    pub name: String,
    pub uri: String,
    /// 0: unknown
    pub size: u64,
}

/// The web address in shared text ("Title https://…"): the last word that is one.
fn link_in(text: &str) -> Option<&str> {
    text.split_whitespace().rev().find(|w| w.starts_with("https://") || w.starts_with("http://"))
}

#[derive(Default)]
struct Progress {
    step: Step,
    stop: bool,
    result: Option<Result<String, String>>,
}

enum State {
    Choose,
    Working { pc: String, p: Arc<Mutex<Progress>> },
    Finished(Result<String, String>),
}

/// The "Send to" sheet.
pub struct Sheet {
    what: Shared,
    state: State,
}

/// What the sheet wants from the app.
#[derive(PartialEq)]
pub enum Outcome {
    Stay,
    /// closed; `sent`: finished, so back to the app that shared
    Close { sent: bool },
}

impl Sheet {
    pub fn new(what: Shared) -> Self {
        Self { what, state: State::Choose }
    }

    pub fn working(&self) -> bool {
        matches!(self.state, State::Working { .. })
    }

    /// The back gesture. False: the sheet stays (it stops sending first).
    pub fn back(&mut self) -> bool {
        if let State::Working { p, .. } = &self.state {
            p.lock().unwrap().stop = true;
            return false;
        }
        true
    }

    fn title(&self) -> String {
        match self.what.files.as_slice() {
            [] => link_in(&self.what.text).map_or("Text", |_| "Link").to_string(),
            [f] => f.name.clone(),
            l => format!("{} files", l.len()),
        }
    }

    fn details(&self) -> String {
        if self.what.files.is_empty() {
            let mut t: String = self.what.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(141).collect();
            if t.chars().count() > 140 {
                t.pop();
                t.push('…');
            }
            return t;
        }
        let total: u64 = self.what.files.iter().map(|f| f.size).sum();
        // (one of unknown size: no total)
        if self.what.files.iter().any(|f| f.size == 0) {
            "To the PC's Downloads folder".into()
        } else {
            format!("{}, to the PC's Downloads folder", files::human(total))
        }
    }

    /// Do it on a thread; `open_link`: open the link on the PC instead of copying the text.
    fn start(&mut self, ctx: &egui::Context, pc: &Pc, phone_id: &str, open_link: bool) {
        let p = Arc::new(Mutex::new(Progress::default()));
        self.state = State::Working { pc: pc.name.clone(), p: p.clone() };
        let (what, pc, phone_id, ctx) = (self.what.clone(), pc.clone(), phone_id.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let r = if what.files.is_empty() {
                match link_in(&what.text).filter(|_| open_link) {
                    Some(l) => net::one_shot(&pc, &phone_id, vec![ToPc::Action { name: "open_url".into(), arg: Some(l.into()) }]).map(|_| format!("Opened on {}", pc.name)),
                    None => send_text(&pc, &phone_id, &what.text).map(|_| format!("On {}'s clipboard", pc.name)),
                }
            } else {
                let items = what.files.into_iter().map(|f| Item { name: f.name, open: Box::new(move || platform::open_shared(&f.uri, f.size)) }).collect();
                send_files(&pc, &phone_id, items, &mut |step| {
                    let mut g = p.lock().unwrap();
                    g.step = step;
                    !g.stop
                })
                .map(|saved| match saved.as_slice() {
                    [one] => format!("{one} is in the Downloads of {}", pc.name),
                    l => format!("{} files are in the Downloads of {}", l.len(), pc.name),
                })
            };
            p.lock().unwrap().result = Some(r);
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ctx: &egui::Context, store: &Store, bottom: f32) -> Outcome {
        let p = pal();
        if let State::Working { p: prog, .. } = &self.state {
            let done = prog.lock().unwrap().result.take();
            if let Some(r) = done {
                platform::haptic(if r.is_ok() { 2 } else { 1 });
                self.state = State::Finished(r);
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        let screen = ctx.content_rect();
        let mut outcome = Outcome::Stay;
        egui::Area::new(egui::Id::unique("share-scrim")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(110));
            if resp.clicked() && !self.working() {
                outcome = Outcome::Close { sent: false };
            }
        });
        let mut go: Option<(usize, bool)> = None;
        egui::Area::new(egui::Id::unique("share")).order(egui::Order::Tooltip).anchor(Align2::CENTER_BOTTOM, Vec2::ZERO).show(ctx, |ui| {
            egui::Frame::new()
                .fill(mix(p.card, p.raised, 0.3))
                .corner_radius(egui::CornerRadius { nw: 28, ne: 28, sw: 0, se: 0 })
                .inner_margin(egui::Margin { left: 20, right: 20, top: 20, bottom: (20.0 + bottom).min(127.0) as i8 })
                .show(ui, |ui| {
                    ui.set_width(screen.width() - 40.0);
                    ui.add(egui::Label::new(RichText::new(self.title()).font(semibold(20.0)).color(p.text)).truncate());
                    ui.add(egui::Label::new(RichText::new(self.details()).size(13.5).color(p.muted)).wrap());
                    ui.add_space(10.0);
                    match &self.state {
                        State::Choose if store.pcs.is_empty() => {
                            ui.label(RichText::new("Pair a PC first, then share again.").size(15.0).color(p.text));
                            ui.add_space(8.0);
                            if tap(&ui::button(ui, Kind::Filled, Some(ic::PLUS), "Add a PC", 0.0)) {
                                outcome = Outcome::Close { sent: false };
                            }
                        }
                        State::Choose => {
                            let mut item = |ui: &mut egui::Ui, glyph: &str, text: String| {
                                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                                if resp.is_pointer_button_down_on() {
                                    ui.painter().rect_filled(rect, 14.0, p.text.gamma_multiply(0.08));
                                }
                                ui::icon_at(ui, Pos2::new(rect.left() + 20.0, rect.center().y), glyph, 22.0, p.text, false);
                                ui.painter().with_clip_rect(rect).text(Pos2::new(rect.left() + 48.0, rect.center().y), Align2::LEFT_CENTER, text, medium(16.0), p.text);
                                tap(&resp)
                            };
                            let link = self.what.files.is_empty() && link_in(&self.what.text).is_some();
                            egui::ScrollArea::vertical().max_height((screen.height() * 0.5).max(120.0)).show(ui, |ui| {
                                for (i, pc) in store.pcs.iter().enumerate() {
                                    if self.what.files.is_empty() {
                                        if link && item(ui, ic::OPEN, format!("Open on {}", pc.name)) {
                                            go = Some((i, true));
                                        }
                                        if item(ui, ic::CLIPBOARD, format!("Copy to {}'s clipboard", pc.name)) {
                                            go = Some((i, false));
                                        }
                                    } else if item(ui, ic::SEND, format!("Send to {}", pc.name)) {
                                        go = Some((i, false));
                                    }
                                }
                            });
                        }
                        State::Working { pc, p: prog } => {
                            let (step, stopping) = {
                                let g = prog.lock().unwrap();
                                (g.step.clone(), g.stop)
                            };
                            let n = self.what.files.len();
                            let of = if n > 1 { format!("  ·  {} of {n}", step.file + 1) } else { String::new() };
                            let text = if stopping {
                                "Stopping…".to_string()
                            } else if step.sent == 0 {
                                format!("Connecting to {pc}…{of}")
                            } else if step.size > 0 {
                                format!("{} of {}{of}", files::human(step.sent), files::human(step.size))
                            } else {
                                format!("{}{of}", files::human(step.sent))
                            };
                            ui.label(RichText::new(text).size(15.0).color(p.text));
                            ui.add_space(8.0);
                            ui::bar(ui, if step.size > 0 { (step.sent as f32 / step.size as f32).min(1.0) } else { 0.0 }, p.accent);
                            ui.add_space(12.0);
                            // (text is one message: gone before anyone could stop it)
                            if n > 0 && !stopping && tap(&ui::button(ui, Kind::Outlined, Some(ic::STOP), "Stop", 0.0)) {
                                prog.lock().unwrap().stop = true;
                            }
                        }
                        State::Finished(r) => {
                            ui.horizontal(|ui| {
                                ui::icon(ui, if r.is_ok() { ic::CHECK } else { ic::WARNING }, 22.0, if r.is_ok() { p.good } else { p.bad });
                                let (Ok(t) | Err(t)) = r;
                                ui.add(egui::Label::new(RichText::new(t).size(15.0).color(p.text)).wrap());
                            });
                            ui.add_space(12.0);
                            let ok = r.is_ok();
                            let mut again = false;
                            ui.horizontal(|ui| {
                                if tap(&ui::button(ui, if ok { Kind::Filled } else { Kind::Outlined }, None, if ok { "Done" } else { "Close" }, 0.0)) {
                                    outcome = Outcome::Close { sent: ok };
                                }
                                again = !ok && tap(&ui::button(ui, Kind::Filled, Some(ic::REFRESH), "Try again", 0.0));
                            });
                            if again {
                                self.state = State::Choose;
                            }
                        }
                    }
                });
        });
        if let Some((i, open_link)) = go {
            self.start(ctx, &store.pcs[i], &store.phone_id, open_link);
        }
        outcome
    }
}

// ------------------------------------------------------------------ Android glue

#[cfg(target_os = "android")]
mod glue {
    use jni::{
        objects::{JClass, JString},
        sys::jstring,
        JNIEnv,
    };

    /// `ClipActivity.sendClip(String dir, String text)`: blocking; the text for the user.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_oxide_remote_ClipActivity_sendClip(mut env: JNIEnv, _c: JClass, dir: JString, text: JString) -> jstring {
        let dir: String = env.get_string(&dir).map(Into::into).unwrap_or_default();
        let text: String = env.get_string(&text).map(Into::into).unwrap_or_default();
        // a panic must not unwind into Java
        let r = std::panic::catch_unwind(|| super::send_clip(std::path::Path::new(&dir), &text)).unwrap_or_else(|_| "Something went wrong.".into());
        env.new_string(r).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::tests::{fake_pc, pc_at, FakePc, KEY};
    use oxide_remote_proto::files::{FileMsg, Folder, Receiver};

    /// A PC that takes files into `dir`, or an old one that does not know about them.
    fn pc(dir: Option<std::path::PathBuf>) -> Pc {
        pc_at(fake_pc(FakePc { id: "right", ltk: Some(KEY) }, move |mut c, mut from, mut to| {
            let mut r = dir.clone().map(|dir| Receiver::new(Arc::new(Folder { dir, free: |_| None }), files::MAX_SIZE));
            while let Ok(f) = read_frame(&mut c) {
                let body = from.open(&f).unwrap();
                let answer = if body[0] == files::KIND_FILE {
                    r.as_mut().and_then(|r| r.chunk(&body)).map(ToPhone::File)
                } else {
                    match serde_json::from_slice::<ToPc>(&body[1..]).unwrap() {
                        ToPc::Info => Some(ToPhone::Info(PcInfo { features: r.iter().map(|_| files::FEATURE.to_string()).collect(), ..Default::default() })),
                        ToPc::File(m) => r.as_mut().expect("nothing about files to an old PC").msg(&m).map(ToPhone::File),
                        ToPc::Action { name, arg } => Some(ToPhone::Done { ok: name == "clipboard_set" && arg.as_deref() == Some("hello"), message: "no".into() }),
                        _ => None,
                    }
                };
                if let Some(a) = answer {
                    write_frame(&mut c, &to.seal(&json_body(&a))).unwrap();
                }
            }
        }))
    }

    fn item(name: &str, data: Vec<u8>) -> Item {
        Item { name: name.into(), open: Box::new(move || Ok(Source { exact: Some(data.len() as u64), about: 0, read: Box::new(std::io::Cursor::new(data)) })) }
    }

    #[test]
    fn files_arrive() {
        let dir = std::env::temp_dir().join(format!("oxide-share-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pc = pc(Some(dir.clone()));
        let big: Vec<u8> = (0..3_000_000u32).map(|i| (i % 253) as u8).collect();
        let mut steps = vec![];
        let r = send_files(&pc, "p1", vec![item("a.jpg", big.clone()), item("a.jpg", vec![1]), item("empty", vec![])], &mut |s| {
            steps.push(s);
            true
        });
        assert_eq!(r, Ok(vec!["a.jpg".into(), "a (1).jpg".into(), "empty".into()]));
        assert!(std::fs::read(dir.join("a.jpg")).unwrap() == big);
        assert!(steps.contains(&Step { file: 0, sent: 3_000_000, size: 3_000_000 }) && steps.contains(&Step { file: 1, sent: 1, size: 1 }));
        // stopped: nothing is left
        assert_eq!(send_files(&pc, "p1", vec![item("stop", big)], &mut |s| s.sent == 0), Err("stop: Cancelled.".into()));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        // the app that shared it stops halfway, or does not give it at all
        let half = Item { name: "h".into(), open: Box::new(|| Ok(Source { exact: None, about: 10, read: Box::new(&b"12345"[..]) })) };
        assert!(send_files(&pc, "p1", vec![half], &mut |_| true).unwrap_err().contains("halfway"));
        let gone = Item { name: "x".into(), open: Box::new(|| Err("gone".into())) };
        assert_eq!(send_files(&pc, "p1", vec![gone], &mut |_| true), Err("x: gone".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_pc_needs_an_update() {
        let r = send_files(&pc(None), "p1", vec![item("a", vec![1])], &mut |_| true);
        assert!(r.unwrap_err().contains("update it"));
    }

    #[test]
    fn a_file_from_the_pc() {
        // the PC sends one as soon as the app says that it can take it
        let dir = std::env::temp_dir().join(format!("oxide-share-in-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let port = fake_pc(FakePc { id: "right", ltk: Some(KEY) }, |mut c, mut from, mut to| {
            let mut say = |c: &mut std::net::TcpStream, b: &[u8]| write_frame(c, &to.seal(b)).unwrap();
            while let Ok(f) = read_frame(&mut c) {
                match serde_json::from_slice::<ToPc>(&from.open(&f).unwrap()[1..]).unwrap() {
                    ToPc::Features { list } if list == [files::FEATURE] => say(&mut c, &json_body(&ToPhone::File(FileMsg::Start { id: 7, name: "../b.txt".into(), size: Some(5) }))),
                    ToPc::File(FileMsg::Ack { id: 7, got: 0 }) => {
                        say(&mut c, &files::chunk_body(7, 0, b"hello"));
                        say(&mut c, &json_body(&ToPhone::File(FileMsg::End { id: 7 })));
                    }
                    _ => {}
                }
            }
        });
        let s = net::open(&pc_at(port), "p1", Some(Arc::new(Folder { dir: dir.clone(), free: |_| None })), || {});
        let saved = std::iter::from_fn(|| s.events.recv_timeout(Duration::from_secs(20)).ok()).find_map(|e| if let net::Event::File(r) = e { Some(r) } else { None });
        assert_eq!(saved, Some(Ok("b.txt".into())));
        assert_eq!(std::fs::read(dir.join("b.txt")).unwrap(), b"hello");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_and_links() {
        let pc = pc(None);
        assert_eq!(send_text(&pc, "p1", "hello"), Ok(()));
        assert_eq!(send_text(&pc, "p1", "other"), Err("no".into()));
        assert!(send_text(&pc, "p1", " \n").is_err() && send_text(&pc, "p1", &"x".repeat(MAX_TEXT + 1)).is_err());
        assert_eq!(link_in("A page\nhttps://example.org/x?y=1"), Some("https://example.org/x?y=1"));
        assert_eq!(link_in("file:///etc/passwd javascript:x"), None);
        let mut store = Store { pcs: vec![Pc { id: "a".into(), ..Default::default() }, Pc { id: "b".into(), ..Default::default() }], ..Default::default() };
        assert_eq!(usual_pc(&store).unwrap().id, "a");
        store.last_pc = "b".into();
        assert_eq!(usual_pc(&store).unwrap().id, "b");
        let s: Shared = serde_json::from_str(r#"{"files":[{"name":"a.jpg","uri":"content://x/1","size":5}]}"#).unwrap();
        assert_eq!((s.files[0].size, s.text.as_str()), (5, ""));
    }
}
