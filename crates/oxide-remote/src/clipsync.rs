//! Clipboard sync, PC to phone: what is copied on this PC goes to a connected phone while the sync is on (Settings > Phone).
//! `wl-paste --watch` tells when the clipboard changed; nothing is polled and nothing runs while the sync is off.
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, RecvTimeoutError},
        Arc, Mutex,
    },
    time::Duration,
};

use oxide_remote_proto::{sender::Sender, ToPhone};

use crate::actions;

/// A running `wl-paste --watch`: one line for every change of the clipboard.
struct Watch {
    child: Child,
    changes: Receiver<()>,
}

impl Watch {
    fn start() -> Option<Watch> {
        // the helper ends wl-paste when nobody listens any more, so none is left behind when this program is killed
        let mut child = Command::new("wl-paste")
            .args(["--watch", "sh", "-c", "trap '' PIPE; echo c 2>/dev/null || kill $PPID"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        let (tx, changes) = channel();
        std::thread::spawn(move || {
            for _ in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(()).is_err() {
                    break;
                }
            }
        });
        Some(Watch { child, changes })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Send changes to one phone until `stop`. `last`: the text both sides have (what the phone sent does not come straight
/// back). `allowed`: this phone may use the clipboard now.
pub fn run(sender: Arc<Sender>, last: Arc<Mutex<String>>, stop: Arc<AtomicBool>, allowed: impl Fn() -> bool + Send + 'static) {
    std::thread::spawn(move || {
        let mut watch: Option<Watch> = None;
        while !stop.load(Ordering::Relaxed) {
            if !oxide_config::Config::load().map(|c| c.remote.clipboard_sync).unwrap_or(false) || !allowed() {
                watch = None;
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            if watch.is_none() {
                watch = Watch::start();
            }
            // (it reports the clipboard as it is once at the start)
            match watch.as_ref().map(|w| w.changes.recv_timeout(Duration::from_secs(1))) {
                Some(Ok(())) => while watch.as_ref().is_some_and(|w| w.changes.try_recv().is_ok()) {},
                Some(Err(RecvTimeoutError::Timeout)) => continue,
                // no wl-paste, or a desktop that cannot watch the clipboard: look now and then
                Some(Err(RecvTimeoutError::Disconnected)) | None => {
                    watch = None;
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
            let Ok(text) = actions::clipboard_to_share() else { continue };
            if text.is_empty() || text.len() >= 1_000_000 {
                continue;
            }
            let changed = {
                let mut l = last.lock().unwrap();
                let c = *l != text;
                if c {
                    l.clone_from(&text);
                }
                c
            };
            if changed && sender.json(&ToPhone::Clipboard { text, auto: true }).is_err() {
                break;
            }
        }
    });
}
