//! Files to and from phones (the transfer itself is in `oxide_remote_proto::files`): where they go on this PC, the notification,
//! and `oxide-ctl phone send`.
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use oxide_remote_proto::{
    files::{self, Acks, FileMsg, Folder, Link, Receiver, MAX_SIZE},
    ToPhone,
};
use serde_json::{json, Value};

use crate::server::Sender;

/// The user's Downloads folder (XDG).
pub fn downloads() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into());
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    downloads_in(&std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default(), &home)
}

/// From the text of user-dirs.dirs: `XDG_DOWNLOAD_DIR="$HOME/Downloads"`. The home folder itself means "none": then
/// ~/Downloads, like without the file.
fn downloads_in(user_dirs: &str, home: &Path) -> PathBuf {
    user_dirs
        .lines()
        .filter_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?.trim().strip_prefix('"')?.strip_suffix('"'))
        .filter_map(|v| match v.strip_prefix("$HOME") {
            Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
            None => v.starts_with('/').then(|| PathBuf::from(v)),
        })
        .next_back()
        .filter(|d| d != home)
        .unwrap_or_else(|| home.join("Downloads"))
}

fn free(dir: &Path) -> Option<u64> {
    let s = rustix::fs::statvfs(dir).ok()?;
    Some(s.f_bavail.saturating_mul(s.f_frsize))
}

pub fn receiver() -> Receiver {
    Receiver::new(Arc::new(Folder { dir: downloads(), free }), MAX_SIZE)
}

/// Tell what arrived, with a button for the folder. Nothing is ever opened by itself.
pub fn notify(from: &str, names: Vec<String>) {
    let Some(first) = names.first() else { return };
    let title = if names.len() == 1 { format!("File from {from}") } else { format!("{} files from {from}", names.len()) };
    let mut body = first.clone();
    if names.len() > 1 {
        body = names.iter().take(4).cloned().collect::<Vec<_>>().join("\n");
        if names.len() > 4 {
            body += &format!("\nand {} more", names.len() - 4);
        }
    }
    // the body is markup
    let body = body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let dir = downloads();
    std::thread::spawn(move || {
        // waits until the button is pressed or the notification is gone; at most ten minutes
        let child = Command::new("notify-send")
            .args(["-a", "Oxide Remote", "-i", "folder-download", "-A", "open=Open folder", "--", &title, &body])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut c) = child else { return };
        let until = Instant::now() + Duration::from_secs(600);
        let status = loop {
            match c.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(300)),
                _ => {
                    let _ = c.kill();
                    let _ = c.wait();
                    return;
                }
            }
        };
        if !status.success() {
            // an old notify-send without buttons
            let _ = crate::actions::spawn("notify-send", &["-a", "Oxide Remote", "--", &title, &body]);
            return;
        }
        let mut out = String::new();
        let _ = c.stdout.take().map(|mut o| std::io::Read::read_to_string(&mut o, &mut out));
        if out.trim() == "open" {
            let _ = crate::actions::spawn("xdg-open", &[&dir.to_string_lossy()]);
        }
    });
}

// ---------------------------------------------------------------- PC to phone

/// An open session, for sending something to the phone.
pub struct Peer {
    pub phone_id: String,
    pub name: String,
    pub sender: Arc<Sender>,
    pub acks: Acks,
    /// the app said that it can take files
    pub takes_files: AtomicBool,
}

impl Link for Peer {
    fn msg(&self, m: FileMsg) -> std::io::Result<()> {
        self.sender.json(&ToPhone::File(m))
    }
    fn body(&self, b: &[u8]) -> std::io::Result<()> {
        self.sender.send(b)
    }
}

#[derive(Clone, Default)]
pub struct Peers(Arc<Mutex<Vec<Arc<Peer>>>>);

/// Takes its session out of the list when the session ends.
pub struct PeerGuard(Peers, pub Arc<Peer>);

impl Drop for PeerGuard {
    fn drop(&mut self) {
        self.1.acks.close("The phone disconnected.");
        if let Ok(mut l) = self.0 .0.lock() {
            l.retain(|p| !Arc::ptr_eq(p, &self.1));
        }
    }
}

impl Peers {
    pub fn add(&self, phone_id: &str, name: &str, sender: Arc<Sender>) -> PeerGuard {
        let p = Arc::new(Peer { phone_id: phone_id.into(), name: name.into(), sender, acks: Acks::default(), takes_files: AtomicBool::new(false) });
        self.0.lock().unwrap().push(p.clone());
        PeerGuard(self.clone(), p)
    }

    /// The phone to send to; `to`: its name or id, needed when several are connected.
    fn pick(&self, to: Option<&str>) -> Result<Arc<Peer>, String> {
        let all: Vec<Arc<Peer>> = self.0.lock().unwrap().iter().filter(|p| !p.sender.is_closed()).cloned().collect();
        let wanted: Vec<&Arc<Peer>> = all.iter().filter(|p| to.is_none_or(|t| p.phone_id == t || p.name.eq_ignore_ascii_case(t))).collect();
        if wanted.is_empty() {
            return Err(match to {
                Some(t) => format!("{t} is not connected. Open Oxide Remote on it and connect to this PC."),
                None => "No phone is connected. Open Oxide Remote on the phone, connect to this PC, and try again.".into(),
            });
        }
        // the newest session first
        let able: Vec<&Arc<Peer>> = wanted.iter().rev().filter(|p| p.takes_files.load(Ordering::SeqCst)).copied().collect();
        let Some(first) = able.first() else {
            return Err(format!("{} cannot receive files: open Oxide Remote there and connect to this PC; if it is open, update it to 0.11 or newer.", wanted[0].name));
        };
        if able.iter().any(|p| p.phone_id != first.phone_id) {
            let mut names: Vec<&str> = able.iter().map(|p| p.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            return Err(format!("Several phones are connected ({}): choose one with --to NAME.", names.join(", ")));
        }
        Ok((*first).clone())
    }

    /// `{"files": [paths], "to": name or null}`. `say` gets progress lines, then one with "ok" or "error".
    pub fn send(&self, request: &str, say: &mut dyn FnMut(Value) -> bool) {
        let r = self.send_all(request, say);
        say(match r {
            Ok((phone, n)) => json!({ "ok": true, "phone": phone, "files": n }),
            Err(e) => json!({ "error": e }),
        });
    }

    fn send_all(&self, request: &str, say: &mut dyn FnMut(Value) -> bool) -> Result<(String, usize), String> {
        let v: Value = serde_json::from_str(request).map_err(|e| e.to_string())?;
        let paths: Vec<PathBuf> = v["files"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).map(PathBuf::from).collect();
        if paths.is_empty() {
            return Err("no files".into());
        }
        let peer = self.pick(v["to"].as_str())?;
        // looked at first, so a mistake in the last name is not found after sending the others
        let mut open = vec![];
        for p in &paths {
            let bad = |e: String| format!("{}: {e}", p.display());
            // (not opening a pipe, which would wait)
            let m = std::fs::metadata(p).map_err(|e| bad(e.to_string()))?;
            if !m.is_file() {
                return Err(bad("not a file".into()));
            }
            open.push((p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), std::fs::File::open(p).map_err(|e| bad(e.to_string()))?, m.len()));
        }
        for (name, mut file, size) in open {
            let mut said = Instant::now() - Duration::from_secs(1);
            let saved = files::send(&*peer, &peer.acks, &name, Some(size), &mut file, &mut |sent| {
                if said.elapsed() < Duration::from_millis(200) {
                    return true;
                }
                said = Instant::now();
                say(json!({ "name": name, "sent": sent, "size": size }))
            })
            .map_err(|e| format!("{name}: {e}"))?;
            say(json!({ "saved": saved, "name": name }));
        }
        Ok((peer.name.clone(), paths.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_downloads_folder() {
        let h = Path::new("/home/me");
        assert_eq!(downloads_in("", h), h.join("Downloads"));
        assert_eq!(downloads_in("# x\nXDG_DESKTOP_DIR=\"$HOME/Bureaublad\"\nXDG_DOWNLOAD_DIR=\"$HOME/My files\"\n", h), h.join("My files"));
        assert_eq!(downloads_in("XDG_DOWNLOAD_DIR=\"/data/dl\"", h), Path::new("/data/dl"));
        assert_eq!(downloads_in("XDG_DOWNLOAD_DIR=\"$HOME/\"", h), h.join("Downloads"));
        assert_eq!(downloads_in("XDG_DOWNLOAD_DIR=\"relative\"", h), h.join("Downloads"));
    }

    #[test]
    fn nobody_connected_is_said() {
        let mut out = vec![];
        Peers::default().send(r#"{"files":["/etc/hostname"]}"#, &mut |v| {
            out.push(v);
            true
        });
        assert_eq!(out.len(), 1);
        assert!(out[0]["error"].as_str().unwrap().contains("No phone is connected"));
    }
}
