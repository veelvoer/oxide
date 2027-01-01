//! Music: the phone's own player (YouTube Music in the app's background service, see MusicService.java; it needs no PC) and the
//! players of the PCs. Both say what they do with the same JSON, so the screens (music_ui.rs) do not care which one it is.
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use oxide_remote_proto::{ToPc, ToPhone};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    net::{self, Event, Session},
    platform,
    store::Pc,
};

/// A song, or a list that can be opened.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub sub: String,
    pub art: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub len: String,
    /// the artist's page
    #[serde(skip_serializing_if = "String::is_empty")]
    pub artist: String,
    pub like: bool,
    /// added by the player itself, because the queue was at its end
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
}

impl Track {
    pub fn song(&self) -> bool {
        self.kind == "song" || self.kind.is_empty()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Track>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Header {
    pub title: String,
    pub sub: String,
    pub art: String,
}

/// The answer to a question: a list, shelves with lists, words or a text.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Listing {
    pub header: Option<Header>,
    pub shelves: Vec<Shelf>,
    pub items: Vec<Track>,
    pub words: Vec<String>,
    pub text: String,
    pub source: String,
}

pub enum Load {
    Pending(Instant),
    Ready(Arc<Listing>),
    Failed { text: String, login: bool },
}

/// What a player does now.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Playing {
    /// loading, ready, consent, offline, login
    pub page: String,
    pub login: bool,
    pub error: String,
    /// YouTube wants an account before it plays
    pub need_login: bool,
    pub playing: bool,
    /// it should play (it may still be loading)
    pub wanted: bool,
    pub buffering: bool,
    pub ad: bool,
    /// the ad can be skipped
    pub skip: bool,
    pub pos: f64,
    pub dur: f64,
    pub index: i64,
    pub count: usize,
    pub shuffle: bool,
    pub repeat: u8,
    pub endless: bool,
    /// when it stops (ms since 1970), -1: after this song, 0: not
    pub sleep: i64,
    pub rev: u64,
    pub song: Option<Track>,
    #[serde(skip)]
    pub seen: Option<Instant>,
}

impl Playing {
    /// Where it is now (the player tells it now and then; in between it is counted on).
    pub fn now(&self) -> f64 {
        let on = if self.playing { self.seen.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 };
        let p = self.pos + on;
        if self.dur > 0.0 { p.min(self.dur) } else { p }
    }
}

#[derive(Default)]
pub struct Side {
    pub state: Playing,
    pub queue: Arc<Vec<Track>>,
}

impl Side {
    /// One message of a player. Gives back what was not about what plays.
    fn take(&mut self, v: Value) -> Option<Value> {
        match v["t"].as_str() {
            Some("state") => {
                if let Ok(mut s) = serde_json::from_value::<Playing>(v) {
                    s.seen = Some(Instant::now());
                    self.state = s;
                }
                None
            }
            Some("queue") => {
                self.queue = Arc::new(v["items"].as_array().into_iter().flatten().filter_map(|t| serde_json::from_value(t.clone()).ok()).collect());
                None
            }
            _ => Some(v),
        }
    }
}

/// A PC whose player is used from here.
pub struct Remote {
    pub id: String,
    pub name: String,
    session: Session,
    pub side: Side,
    pub connected: bool,
    pub error: Option<String>,
    /// what was asked before it was connected
    waiting: Vec<Value>,
}

pub struct Music {
    ctx: egui::Context,
    pub phone: Side,
    pub pc: Option<Remote>,
    lists: HashMap<String, Load>,
    asked: bool,
    pub say: Option<String>,
    pub art: Art,
    dir: PathBuf,
}

pub fn key(what: &str, arg: &str, arg2: &str) -> String {
    format!("{what}\n{arg}\n{arg2}")
}

impl Music {
    pub fn new(ctx: &egui::Context, dir: PathBuf) -> Self {
        Self { ctx: ctx.clone(), phone: Side::default(), pc: None, lists: HashMap::new(), asked: false, say: None, art: Art::new(ctx, dir.join("covers")), dir }
    }

    /// The player that is used: a PC's, or the phone's own.
    pub fn side(&self) -> &Side {
        self.pc.as_ref().map_or(&self.phone, |p| &p.side)
    }

    pub fn state(&self) -> &Playing {
        &self.side().state
    }

    pub fn on_pc(&self) -> bool {
        self.pc.is_some()
    }

    /// The music screens are (or were) used: the phone's player is started, without playing.
    pub fn wake(&mut self) {
        if !self.asked {
            self.asked = true;
            self.local(json!({"do": "state"}));
        }
    }

    /// Something for the phone's own player.
    pub fn local(&mut self, v: Value) {
        self.asked = true;
        platform::music_send(&v.to_string());
    }

    /// Something for the player that is used now.
    pub fn send(&mut self, v: Value) {
        match &mut self.pc {
            None => self.local(v),
            Some(p) if p.connected => {
                let _ = p.session.to_pc.send(ToPc::Music { json: v.to_string() });
            }
            Some(p) => p.waiting.push(v),
        }
    }

    pub fn play(&mut self, items: &[Track], id: &str, shuffle: Option<bool>) {
        let songs: Vec<&Track> = items.iter().filter(|t| t.song()).collect();
        if songs.is_empty() {
            self.say = Some("There are no songs in this".into());
            return;
        }
        if self.pc.is_none() {
            platform::music_permission();
        }
        let mut v = json!({"do": "play", "items": songs, "id": id});
        if let Some(on) = shuffle {
            v["shuffle"] = json!(on);
        }
        self.send(v);
    }

    pub fn toggle(&mut self) {
        // the PC's player says "resume" when it was closed in between
        let idle = self.pc.is_some() && !self.state().wanted;
        self.send(json!({"do": if idle { "resume" } else { "toggle" }}));
        // shown at once; the player's own word follows
        let on_pc = self.pc.is_some();
        let s = match &mut self.pc {
            Some(p) => &mut p.side.state,
            None => &mut self.phone.state,
        };
        s.pos = s.now();
        s.seen = Some(Instant::now());
        s.wanted = !s.wanted;
        s.playing = s.wanted && on_pc;
    }

    pub fn seek(&mut self, to: f64) {
        self.send(json!({"do": "seek", "to": to}));
        let s = match &mut self.pc {
            Some(p) => &mut p.side.state,
            None => &mut self.phone.state,
        };
        s.pos = to;
        s.seen = Some(Instant::now());
    }

    /// Use another player. What plays goes along: it stops here and goes on there from the same second.
    pub fn use_player(&mut self, pc: Option<(&Pc, &str)>) {
        if pc.map(|p| p.0.id.as_str()) == self.pc.as_ref().map(|p| p.id.as_str()) {
            return;
        }
        let (was, queue, at) = (self.state().wanted, self.side().queue.clone(), self.state().now());
        let (song, shuffle) = (self.state().song.clone(), self.state().shuffle);
        if was {
            self.send(json!({"do": if self.pc.is_some() { "toggle" } else { "pause" }}));
        }
        self.pc = pc.map(|(pc, phone_id)| {
            let ctx = self.ctx.clone();
            Remote { id: pc.id.clone(), name: pc.name.clone(), session: net::open(pc, phone_id, None, move || ctx.request_repaint()), side: Side::default(), connected: false, error: None, waiting: vec![] }
        });
        if let (true, Some(s)) = (was, song) {
            // in the order it has here: mixed songs are not mixed again
            let _ = shuffle;
            self.send(json!({"do": "play", "items": *queue, "id": s.id, "at": at, "shuffle": false}));
        }
    }

    /// A list, asked for when it is not there yet.
    pub fn list(&mut self, what: &str, arg: &str, arg2: &str) -> &Load {
        let k = key(what, arg, arg2);
        let again = match self.lists.get(&k) {
            None => true,
            // no answer: the page may have been loaded again in between
            Some(Load::Pending(t)) => t.elapsed() > Duration::from_secs(25),
            _ => false,
        };
        if again {
            self.local(json!({"do": "list", "req": 1, "key": what, "arg": arg, "arg2": arg2}));
            self.lists.insert(k.clone(), Load::Pending(Instant::now()));
        }
        &self.lists[&k]
    }

    pub fn ready(&self, what: &str, arg: &str, arg2: &str) -> Option<Arc<Listing>> {
        match self.lists.get(&key(what, arg, arg2)) {
            Some(Load::Ready(l)) => Some(l.clone()),
            _ => None,
        }
    }

    /// The heart of a song in the queue (it changes there first).
    pub fn queue_like(&self, id: &str) -> Option<bool> {
        self.phone.state.song.iter().chain(self.phone.queue.iter()).find(|t| t.id == id).map(|t| t.like)
    }

    /// Ask again (pulled down, or after an error).
    pub fn forget(&mut self, what: &str) {
        let p = format!("{what}\n");
        self.lists.retain(|k, _| !k.starts_with(&p));
    }

    fn heard(&mut self, v: Value) {
        let failed = v["t"] == "fail";
        match v["t"].as_str().unwrap_or("") {
            "list" | "fail" => {
                let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
                let k = key(&t("key"), &t("arg"), &t("arg2"));
                let l = if failed {
                    Load::Failed { text: v["text"].as_str().unwrap_or("It did not work").to_string(), login: v["login"] == true }
                } else {
                    Load::Ready(Arc::new(serde_json::from_value(v).unwrap_or_default()))
                };
                self.lists.insert(k, l);
            }
            "say" => self.say = v["text"].as_str().map(str::to_string),
            _ => {}
        }
    }

    /// What the players said since the last frame.
    pub fn poll(&mut self) {
        let was = self.phone.state.login;
        for line in platform::music_poll().lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
            if let Some(v) = self.phone.take(v) {
                self.heard(v);
            }
        }
        if was != self.phone.state.login {
            // signed in or out: other lists
            self.lists.clear();
        }
        if let Some(p) = &mut self.pc {
            while let Ok(e) = p.session.events.try_recv() {
                match e {
                    Event::Connected { .. } => {
                        p.connected = true;
                        p.error = None;
                        let _ = p.session.to_pc.send(ToPc::Info);
                        let _ = p.session.to_pc.send(ToPc::Music { json: json!({"do": "watch"}).to_string() });
                        for v in std::mem::take(&mut p.waiting) {
                            let _ = p.session.to_pc.send(ToPc::Music { json: v.to_string() });
                        }
                    }
                    Event::Reconnecting { reason, .. } => {
                        p.connected = false;
                        p.error = Some(reason);
                    }
                    Event::Closed(why) => {
                        p.connected = false;
                        p.error = Some(why);
                    }
                    Event::Msg(ToPhone::Music { json }) => {
                        if let Ok(v) = serde_json::from_str(&json) {
                            p.side.take(v);
                        }
                    }
                    Event::Msg(ToPhone::Done { ok: false, message }) => self.say = Some(message),
                    Event::Msg(ToPhone::Info(i)) if !i.features.iter().any(|f| f == "music") => p.error = Some("This PC has no music player for the phone yet: update Oxide on it".into()),
                    _ => {}
                }
            }
        }
        self.art.poll();
    }

    pub fn sign_out(&mut self) {
        self.local(json!({"do": "logout"}));
        self.lists.clear();
        let _ = &self.dir;
    }
}

// ---------------------------------------------------------------- covers

pub enum Cover {
    Loading,
    None,
    /// the picture and its main colour
    Ready(egui::TextureHandle, egui::Color32),
}

/// Pictures from YouTube Music, loaded beside the frames, kept in memory while they are used and on disk for the next time.
pub struct Art {
    have: HashMap<String, (Cover, u64)>,
    frame: u64,
    ask: Sender<(String, String)>,
    got: Receiver<(String, Option<egui::ColorImage>)>,
    ctx: egui::Context,
}

/// Textures that stay although they are not on the screen.
const KEEP: usize = 160;

/// The address of the same picture in another size.
pub fn sized(url: &str, px: u32) -> String {
    if let Some(i) = url.rfind("=w").filter(|_| url.contains("googleusercontent.com")) {
        return format!("{}=w{px}-h{px}-l90-rj", &url[..i]);
    }
    url.to_string()
}

fn load(url: &str, dir: &std::path::Path) -> Option<egui::ColorImage> {
    let name = url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
    let file = dir.join(format!("{name:016x}.jpg"));
    let bytes = match std::fs::read(&file) {
        Ok(b) if !b.is_empty() => b,
        _ => {
            // a video's picture: the signed address is sometimes not a JPEG or gone, the plain one always works
            let jpeg = |b: &Vec<u8>| b.starts_with(&[0xff, 0xd8]);
            let b = platform::fetch_picture(url).filter(jpeg).or_else(|| {
                let id = url.split("/vi/").nth(1).filter(|_| url.contains("ytimg.com"))?.split('/').next()?;
                platform::fetch_picture(&format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")).filter(jpeg)
            })?;
            let _ = std::fs::write(&file, &b);
            b
        }
    };
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).ok()?.to_rgb8();
    // video pictures are wide: the middle of them
    let (w, h) = img.dimensions();
    let s = w.min(h);
    let img = image::imageops::crop_imm(&img, (w - s) / 2, (h - s) / 2, s, s).to_image();
    Some(egui::ColorImage::from_rgb([s as usize, s as usize], img.as_raw()))
}

/// The colour that stands out: the average of the pixels, the colourful ones counting more.
fn main_color(c: &egui::ColorImage) -> egui::Color32 {
    let (mut r, mut g, mut b, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.001f32);
    for p in c.pixels.iter().step_by((c.pixels.len() / 1500).max(1)) {
        let (x, y, z) = (f32::from(p.r()), f32::from(p.g()), f32::from(p.b()));
        let (hi, lo) = (x.max(y).max(z), x.min(y).min(z));
        let w = 0.05 + ((hi - lo) / 255.0).powi(2) * (hi / 255.0);
        r += x * w;
        g += y * w;
        b += z * w;
        n += w;
    }
    egui::Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
}

impl Art {
    fn new(ctx: &egui::Context, dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let (ask, rx) = channel::<(String, String)>();
        let (tx, got) = channel();
        let rx = Arc::new(Mutex::new(rx));
        for n in 0..4 {
            let (rx, tx, dir, ctx) = (rx.clone(), tx.clone(), dir.clone(), ctx.clone());
            std::thread::spawn(move || {
                if n == 0 {
                    tidy(&dir);
                }
                loop {
                    let Ok((k, url)) = rx.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                    let img = std::panic::catch_unwind(|| load(&url, &dir)).ok().flatten();
                    if tx.send((k, img)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self { have: HashMap::new(), frame: 0, ask, got, ctx: ctx.clone() }
    }

    fn poll(&mut self) {
        self.frame += 1;
        // a few per frame: each one is sent to the graphics chip
        for (k, img) in self.got.try_iter().take(6) {
            let c = match img {
                Some(i) => {
                    let color = main_color(&i);
                    Cover::Ready(self.ctx.load_texture(&k, i, egui::TextureOptions::LINEAR), color)
                }
                None => Cover::None,
            };
            self.have.insert(k, (c, self.frame));
        }
        if self.have.len() > KEEP * 2 {
            let mut ages: Vec<u64> = self.have.values().map(|v| v.1).collect();
            ages.sort_unstable();
            let limit = ages[ages.len() - KEEP];
            self.have.retain(|_, v| v.1 >= limit);
        }
    }

    pub fn get(&mut self, url: &str, px: u32) -> &Cover {
        if url.is_empty() {
            return &Cover::None;
        }
        let k = sized(url, px);
        let f = self.frame;
        if !self.have.contains_key(&k) {
            let _ = self.ask.send((k.clone(), k.clone()));
            self.have.insert(k.clone(), (Cover::Loading, f));
        }
        let e = self.have.get_mut(&k).unwrap();
        e.1 = f;
        &e.0
    }
}

/// At most 1500 covers on the disk (about 30 MB).
fn tidy(dir: &std::path::Path) {
    let mut l: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    if l.len() > 1500 {
        l.sort();
        for (_, p) in &l[..l.len() - 1200] {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// "3:07"
pub fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_player_says() {
        let mut s = Side::default();
        assert!(s.take(json!({"t": "queue", "rev": 3, "items": [{"id": "a", "title": "A"}, {"id": "b"}]})).is_none());
        assert!(s.take(json!({"t": "state", "playing": true, "pos": 10.0, "dur": 11.0, "index": 1, "song": {"id": "b", "kind": "song"}, "new": [1]})).is_none());
        assert_eq!((s.queue.len(), s.state.index, s.state.song.as_ref().unwrap().id.as_str()), (2, 1, "b"));
        assert!(s.state.now() >= 10.0 && s.state.now() <= 11.0);
        // not past the end, and it stands still while it is paused
        s.state.seen = Some(Instant::now() - Duration::from_secs(60));
        assert_eq!(s.state.now(), 11.0);
        s.state.playing = false;
        assert_eq!(s.state.now(), 10.0);
        assert!(s.take(json!({"t": "say", "text": "x"})).is_some());
    }

    #[test]
    fn covers() {
        assert_eq!(sized("https://yt3.googleusercontent.com/abc=w120-h120-l90-rj", 544), "https://yt3.googleusercontent.com/abc=w544-h544-l90-rj");
        assert_eq!(sized("https://i.ytimg.com/vi/x/hq720.jpg?a=w1", 544), "https://i.ytimg.com/vi/x/hq720.jpg?a=w1");
        assert_eq!((clock(187.9), clock(-1.0), clock(3661.0)), ("3:07".into(), "0:00".into(), "1:01:01".into()));
    }
}
