//! Sending files over a session, either way. Small messages ([`FileMsg`], inside [`crate::ToPc::File`] or
//! [`crate::ToPhone::File`]) start and end a file; its bytes go in frames of their own (kind [`KIND_FILE`]). The receiver
//! acknowledges what it wrote and the sender never has more than [`WINDOW`] on its way, so nothing piles up in memory on
//! either side and a file is never loaded as a whole.
//!
//! A peer that can receive files says so ([`FEATURE`] in [`crate::PcInfo::features`] or [`crate::ToPc::Features`]); older ones do
//! not, and are never sent any of this.
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

pub const KIND_FILE: u8 = 4;
pub const FEATURE: &str = "files";
/// File bytes in one frame.
pub const CHUNK: usize = 128 * 1024;
/// Bytes that may be on their way without an answer.
pub const WINDOW: u64 = 2 * 1024 * 1024;
/// The biggest file a PC takes.
pub const MAX_SIZE: u64 = 8 * 1024 * 1024 * 1024;
/// Space that stays free on the disk.
pub const RESERVE: u64 = 256 * 1024 * 1024;
/// Files at the same time in one session.
const MAX_ACTIVE: usize = 4;
/// The other side did not acknowledge anything for this long: it is gone.
const STALL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FileMsg {
    /// sender: a file follows. `size`: when it is known; then exactly that many bytes have to arrive
    Start { id: u64, name: String, size: Option<u64> },
    /// sender: that was all of it
    End { id: u64 },
    /// sender: it will not be finished
    Cancel { id: u64 },
    /// receiver: ready (`got` = 0), or this many bytes are written
    Ack { id: u64, got: u64 },
    /// receiver: saved (`message`: the name it got), or not (`message`: why); also in the middle of a file
    Done { id: u64, ok: bool, message: String },
}

/// The frame for a piece of a file: kind, id, offset, bytes.
pub fn chunk_body(id: u64, offset: u64, data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(17 + data.len());
    v.push(KIND_FILE);
    v.extend_from_slice(&id.to_be_bytes());
    v.extend_from_slice(&offset.to_be_bytes());
    v.extend_from_slice(data);
    v
}

pub fn parse_chunk(b: &[u8]) -> Option<(u64, u64, &[u8])> {
    if b.len() < 17 || b[0] != KIND_FILE {
        return None;
    }
    Some((u64::from_be_bytes(b[1..9].try_into().ok()?), u64::from_be_bytes(b[9..17].try_into().ok()?), &b[17..]))
}

/// "3.2 GB"
pub fn human(b: u64) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else {
        format!("{:.0} KB", (b / 1e3).ceil())
    }
}

// ---------------------------------------------------------------- names

/// Bytes a name may have (file systems take 255; a number can still be added).
const MAX_NAME: usize = 200;

/// A file name from the other side made safe: no path, not hidden, no characters that hide or break something, not too
/// long. Never empty.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = last
        .chars()
        // control characters, and the invisible ones that turn text around ("exe.gpj" shown as "jpg.exe")
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'))
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    let clean = clean.trim_start_matches(|c: char| c == '.' || c.is_whitespace()).trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let (stem, ext) = split_ext(clean);
    // too long: the end of the name goes, the extension stays
    let mut end = stem.len().min(MAX_NAME.saturating_sub(ext.len()));
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let stem = stem[..end].trim_end();
    if stem.is_empty() {
        return format!("file{ext}");
    }
    // names Windows keeps for devices
    let up = stem.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (up.len() == 4 && (up.starts_with("COM") || up.starts_with("LPT")) && up.as_bytes()[3].is_ascii_digit());
    format!("{}{stem}{ext}", if device { "_" } else { "" })
}

/// ("photo", ".jpg"); an ending that is too long to be one belongs to the name.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 16 => name.split_at(i),
        _ => (name, ""),
    }
}

/// The name for the `n`th file with the same name: "photo.jpg", "photo (1).jpg", ...
fn numbered(name: &str, n: u32) -> String {
    if n == 0 {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name);
    format!("{stem} ({n}){ext}")
}

// ---------------------------------------------------------------- where files go

/// Where received files are stored.
pub trait Place: Send + Sync {
    /// Begin a file. `name` is safe already.
    fn create(&self, name: &str, size: Option<u64>) -> Result<Box<dyn Part>, String>;
    /// Free bytes there, when known.
    fn free(&self) -> Option<u64> {
        None
    }
}

/// A file being received; nothing of it is left when it is dropped without `finish`.
pub trait Part: Send {
    fn write(&mut self, data: &[u8]) -> Result<(), String>;
    /// Give it its name; the name it got.
    fn finish(self: Box<Self>) -> Result<String, String>;
}

/// A folder on a PC. A file is written as `.oxide-….part` and gets its name when it is complete.
pub struct Folder {
    pub dir: PathBuf,
    /// free bytes on its disk
    pub free: fn(&Path) -> Option<u64>,
}

struct FolderPart {
    dir: PathBuf,
    tmp: PathBuf,
    name: String,
    file: Option<File>,
}

impl Place for Folder {
    fn create(&self, name: &str, _: Option<u64>) -> Result<Box<dyn Part>, String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        forget_old_parts(&self.dir);
        let tmp = self.dir.join(format!(".oxide-{}.part", crate::hex(&crate::random::<8>())));
        let file = File::options().write(true).create_new(true).open(&tmp).map_err(|e| format!("Cannot write in {}: {e}", self.dir.display()))?;
        Ok(Box::new(FolderPart { dir: self.dir.clone(), tmp, name: name.to_string(), file: Some(file) }))
    }

    fn free(&self) -> Option<u64> {
        // the folder may not exist yet
        self.dir.ancestors().find(|d| d.is_dir()).and_then(|d| (self.free)(d))
    }
}

/// Pieces left behind by a crash (a day old, so not one that is still being written).
fn forget_old_parts(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name();
        let n = n.to_string_lossy();
        let old = || e.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(86400));
        if n.starts_with(".oxide-") && n.ends_with(".part") && old() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl Part for FolderPart {
    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        self.file.as_mut().ok_or("closed")?.write_all(data).map_err(|e| e.to_string())
    }

    fn finish(mut self: Box<Self>) -> Result<String, String> {
        drop(self.file.take());
        for n in 0..10_000 {
            let name = numbered(&self.name, n);
            let to = self.dir.join(&name);
            // taking the name with a new empty file: an existing file (or link) is never replaced
            match File::options().write(true).create_new(true).open(&to) {
                Ok(_) => {
                    return std::fs::rename(&self.tmp, &to).map(|_| name).map_err(|e| {
                        let _ = std::fs::remove_file(&to);
                        e.to_string()
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("There are too many files with this name.".into())
    }
}

impl Drop for FolderPart {
    fn drop(&mut self) {
        drop(self.file.take());
        // (gone already when it was finished)
        let _ = std::fs::remove_file(&self.tmp);
    }
}

// ---------------------------------------------------------------- receiving

struct Active {
    id: u64,
    part: Box<dyn Part>,
    size: Option<u64>,
    got: u64,
    /// look at the free space again when this much has arrived
    check_at: u64,
}

/// The receiving side of one session.
pub struct Receiver {
    place: Arc<dyn Place>,
    limit: u64,
    active: Vec<Active>,
    /// names of the files saved in this session
    pub saved: Vec<String>,
}

const CHECK_EVERY: u64 = 64 * 1024 * 1024;

impl Receiver {
    pub fn new(place: Arc<dyn Place>, limit: u64) -> Self {
        Self { place, limit, active: vec![], saved: vec![] }
    }

    fn no(id: u64, why: impl Into<String>) -> Option<FileMsg> {
        Some(FileMsg::Done { id, ok: false, message: why.into() })
    }

    fn room(&self, need: u64) -> Result<(), String> {
        match self.place.free() {
            Some(free) if free < need.saturating_add(RESERVE) => Err(format!("Not enough space: {} free.", human(free))),
            _ => Ok(()),
        }
    }

    /// A message of the sender; what to answer.
    pub fn msg(&mut self, m: &FileMsg) -> Option<FileMsg> {
        match m {
            FileMsg::Start { id, name, size } => {
                let id = *id;
                if self.active.iter().any(|a| a.id == id) {
                    self.active.retain(|a| a.id != id);
                    return Self::no(id, "The same file was started twice.");
                }
                if self.active.len() >= MAX_ACTIVE {
                    return Self::no(id, "Too many files at the same time.");
                }
                if size.is_some_and(|s| s > self.limit) {
                    return Self::no(id, self.too_big());
                }
                if let Err(e) = self.room(size.unwrap_or(0)) {
                    return Self::no(id, e);
                }
                match self.place.create(&safe_name(name), *size) {
                    Ok(part) => {
                        self.active.push(Active { id, part, size: *size, got: 0, check_at: CHECK_EVERY });
                        Some(FileMsg::Ack { id, got: 0 })
                    }
                    Err(e) => Self::no(id, e),
                }
            }
            FileMsg::End { id } => {
                let i = self.active.iter().position(|a| a.id == *id)?;
                let a = self.active.swap_remove(i);
                if a.size.is_some_and(|s| s != a.got) {
                    return Self::no(*id, "The file did not arrive completely.");
                }
                Some(match a.part.finish() {
                    Ok(name) => {
                        self.saved.push(name.clone());
                        FileMsg::Done { id: *id, ok: true, message: name }
                    }
                    Err(message) => FileMsg::Done { id: *id, ok: false, message },
                })
            }
            FileMsg::Cancel { id } => {
                self.active.retain(|a| a.id != *id);
                None
            }
            // answers: not for this side
            FileMsg::Ack { .. } | FileMsg::Done { .. } => None,
        }
    }

    fn too_big(&self) -> String {
        format!("The file is too big: at most {}.", human(self.limit))
    }

    /// A [`KIND_FILE`] frame; what to answer.
    pub fn chunk(&mut self, body: &[u8]) -> Option<FileMsg> {
        let (id, offset, data) = parse_chunk(body)?;
        // pieces of a file that was refused are still on their way: ignored
        let i = self.active.iter().position(|a| a.id == id)?;
        let r = (|| {
            let (limit, a) = (self.limit, &self.active[i]);
            let end = a.got.checked_add(data.len() as u64).ok_or("bad size")?;
            if offset != a.got || a.size.is_some_and(|s| end > s) {
                return Err("The file arrived damaged.".to_string());
            }
            if end > limit {
                return Err(self.too_big());
            }
            if end >= a.check_at {
                self.room(0)?;
                self.active[i].check_at = end + CHECK_EVERY;
            }
            let a = &mut self.active[i];
            a.part.write(data)?;
            a.got = end;
            Ok(end)
        })();
        match r {
            Ok(got) => Some(FileMsg::Ack { id, got }),
            Err(e) => {
                self.active.swap_remove(i);
                Self::no(id, e)
            }
        }
    }

    /// Give up every file that is not complete (the permission was taken away).
    pub fn abort(&mut self, why: &str) -> Vec<FileMsg> {
        self.active.drain(..).filter_map(|a| Self::no(a.id, why)).collect()
    }
}

// ---------------------------------------------------------------- sending

#[derive(Clone, Default)]
struct Progress {
    /// the receiver answered
    ready: bool,
    got: u64,
    done: Option<Result<String, String>>,
}

/// The receiver's answers to the files being sent: the thread that reads the connection puts them in, the thread that
/// sends waits for them.
#[derive(Default)]
pub struct Acks {
    state: Mutex<(HashMap<u64, Progress>, Option<String>)>,
    changed: Condvar,
}

impl Acks {
    /// An answer arrived.
    pub fn msg(&self, m: &FileMsg) {
        let mut g = self.state.lock().unwrap();
        match m {
            FileMsg::Ack { id, got } => {
                if let Some(p) = g.0.get_mut(id) {
                    p.ready = true;
                    p.got = p.got.max(*got);
                }
            }
            FileMsg::Done { id, ok, message } => {
                if let Some(p) = g.0.get_mut(id) {
                    p.done = Some(if *ok { Ok(message.clone()) } else { Err(message.clone()) });
                }
            }
            _ => return,
        }
        self.changed.notify_all();
    }

    /// The connection is gone: whoever waits gets this error.
    pub fn close(&self, why: &str) {
        self.state.lock().unwrap().1.get_or_insert_with(|| why.to_string());
        self.changed.notify_all();
    }

    /// Wait until `ok`, or the file is done; an error when the connection ends or nothing happens for `stall`.
    fn wait(&self, id: u64, stall: Duration, ok: impl Fn(&Progress) -> bool) -> Result<Progress, String> {
        let mut g = self.state.lock().unwrap();
        let mut last = (Instant::now(), 0);
        loop {
            let p = g.0.get(&id).cloned().unwrap_or_default();
            if p.done.is_some() || ok(&p) {
                return Ok(p);
            }
            if let Some(why) = &g.1 {
                return Err(why.clone());
            }
            if p.got != last.1 {
                last = (Instant::now(), p.got);
            }
            let Some(left) = stall.checked_sub(last.0.elapsed()) else { return Err("The other side does not answer any more.".into()) };
            g = self.changed.wait_timeout(g, left.max(Duration::from_millis(1))).unwrap().0;
        }
    }
}

/// A session a file can be sent through.
pub trait Link {
    fn msg(&self, m: FileMsg) -> std::io::Result<()>;
    /// a whole [`KIND_FILE`] frame
    fn body(&self, b: &[u8]) -> std::io::Result<()>;
}

/// Send one file and wait until it is saved: the name it got on the other side. `size` when it is known for sure.
/// `progress` gets the bytes that have arrived; false stops it.
pub fn send(link: &dyn Link, acks: &Acks, name: &str, size: Option<u64>, src: &mut dyn Read, progress: &mut dyn FnMut(u64) -> bool) -> Result<String, String> {
    let id = u64::from_be_bytes(crate::random::<8>());
    acks.state.lock().unwrap().0.insert(id, Progress::default());
    let r = send_as(id, link, acks, name, size, src, progress);
    acks.state.lock().unwrap().0.remove(&id);
    r
}

fn send_as(id: u64, link: &dyn Link, acks: &Acks, name: &str, size: Option<u64>, src: &mut dyn Read, progress: &mut dyn FnMut(u64) -> bool) -> Result<String, String> {
    let io = |e: std::io::Error| format!("The connection broke: {e}");
    let cancel = |why: String| {
        let _ = link.msg(FileMsg::Cancel { id });
        Err(why)
    };
    link.msg(FileMsg::Start { id, name: name.to_string(), size }).map_err(io)?;
    let p = acks.wait(id, STALL, |p| p.ready)?;
    if let Some(done) = p.done {
        return done;
    }
    let mut buf = vec![0u8; CHUNK];
    let mut sent = 0u64;
    loop {
        // a full piece each time (pipes give little bits)
        let mut n = 0;
        while n < CHUNK {
            match src.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return cancel(format!("{name} cannot be read: {e}")),
            }
        }
        if n == 0 {
            break;
        }
        let p = acks.wait(id, STALL, |p| sent - p.got.min(sent) + n as u64 <= WINDOW)?;
        if let Some(done) = p.done {
            // refused in the middle (it cannot be saved: not everything was sent)
            return done.and(Err("The other side stopped.".into()));
        }
        if !progress(p.got) {
            return cancel("Cancelled.".into());
        }
        link.body(&chunk_body(id, sent, &buf[..n])).map_err(io)?;
        sent += n as u64;
    }
    if size.is_some_and(|s| s != sent) {
        return cancel(format!("{name} changed while it was sent."));
    }
    link.msg(FileMsg::End { id }).map_err(io)?;
    let r = acks.wait(id, STALL, |_| false)?.done.unwrap_or_else(|| Err("no answer".into()));
    progress(sent);
    r
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
