//! Unix-socket IPC server (see oxide-ipc for the protocol).
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use oxide_ipc::{Request, Response};
use smithay::reexports::calloop::{generic::Generic, timer::{TimeoutAction, Timer}, Interest, LoopHandle, Mode, PostAction};
use tracing::{info, warn};

use crate::state::Oxide;

/// inode of the socket file this process created (0 = none)
static OUR_INO: AtomicU64 = AtomicU64::new(0);

pub fn init(handle: &LoopHandle<'static, Oxide>) {
    listen(handle);
    // if the socket file is deleted or replaced by a dead one (a cleanup script, a second Oxide that exited),
    // bind it again; a file that another running Oxide listens on is left alone
    let h = handle.clone();
    let _ = handle.insert_source(Timer::from_duration(Duration::from_secs(3)), move |_, _, _| {
        let path = oxide_ipc::socket_path();
        let cur = std::fs::metadata(&path).map(|m| m.ino()).unwrap_or(0);
        let ours = OUR_INO.load(Ordering::Relaxed);
        if ours != 0 && cur != ours {
            warn!("ipc socket was replaced or removed, listening again");
            listen(&h);
        }
        TimeoutAction::ToDuration(Duration::from_secs(3))
    });
}

fn listen(handle: &LoopHandle<'static, Oxide>) {
    let path = oxide_ipc::socket_path();
    // another Oxide (for example a nested test window) is already answering here: do not take its socket
    if path.exists() && UnixStream::connect(&path).is_ok() {
        OUR_INO.store(0, Ordering::Relaxed);
        return warn!("another Oxide is listening on {}; ipc is off for this instance", path.display());
    }
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => return warn!("ipc disabled, cannot bind {}: {e}", path.display()),
    };
    // only this user talks to the compositor (the socket may sit in /tmp when there is no runtime dir)
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    OUR_INO.store(std::fs::metadata(&path).map(|m| m.ino()).unwrap_or(0), Ordering::Relaxed);
    listener.set_nonblocking(true).ok();
    info!("ipc listening on {}", path.display());
    let h = handle.clone();
    let res = handle.insert_source(Generic::new(listener, Interest::READ, Mode::Level), move |_, listener, _state| {
        while let Ok((stream, _)) = listener.accept() {
            serve(&h, stream);
        }
        Ok(PostAction::Continue)
    });
    if let Err(e) = res {
        warn!("ipc source: {e}");
    }
}

/// longest request line; a client that sends more is dropped
const MAX_LINE: usize = 1 << 20;
/// at most this many `subscribe` connections at once
const MAX_SUBS: usize = 32;
/// at most this many connections waiting for their request line
const MAX_CONNS: usize = 64;
static CONNS: AtomicUsize = AtomicUsize::new(0);

/// One open connection (counted while its event source lives).
struct Conn;
impl Drop for Conn {
    fn drop(&mut self) {
        CONNS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Read a connection's request without blocking the compositor: the stream is its own event source and its bytes are
/// collected until a whole line is there (a slow or silent client costs nothing but a file descriptor).
fn serve(handle: &LoopHandle<'static, Oxide>, stream: UnixStream) {
    if CONNS.load(Ordering::Relaxed) >= MAX_CONNS {
        return warn!("ipc: too many open connections, refusing one");
    }
    if stream.set_nonblocking(true).is_err() {
        return;
    }
    CONNS.fetch_add(1, Ordering::Relaxed);
    let conn = Conn;
    let mut buf: Vec<u8> = Vec::new();
    let res = handle.insert_source(Generic::new(stream, Interest::READ, Mode::Level), move |_, stream, state| {
        let _conn = &conn;
        let s: &UnixStream = stream;
        let mut chunk = [0u8; 8192];
        loop {
            match (&*s).read(&mut chunk) {
                Ok(0) => {
                    // closed without a newline: what came is the request
                    if !buf.is_empty() {
                        answer(state, s, &buf);
                    }
                    return Ok(PostAction::Remove);
                }
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(end) = buf.iter().position(|&b| b == b'\n') {
                        answer(state, s, &buf[..end]);
                        return Ok(PostAction::Remove);
                    }
                    if buf.len() > MAX_LINE {
                        warn!("ipc: request longer than 1 MiB, dropping the client");
                        return Ok(PostAction::Remove);
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(PostAction::Continue),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Ok(PostAction::Remove),
            }
        }
    });
    if let Err(e) = res {
        warn!("ipc connection source: {e}");
    }
}

/// Answer one request line. A subscriber keeps a copy of the stream (non-blocking, see `flush_subs`); any other reply is
/// written with a short timeout so a client that does not read cannot hold the compositor.
fn answer(state: &mut Oxide, stream: &UnixStream, line: &[u8]) {
    let line = String::from_utf8_lossy(line);
    let resp = match serde_json::from_str::<Request>(line.trim()) {
        Ok(r @ (Request::Subscribe | Request::SubscribeShell)) => {
            if state.ipc_subs.len() >= MAX_SUBS {
                Response::Error { message: format!("too many subscribers (at most {MAX_SUBS})") }
            } else {
                let shell = matches!(r, Request::SubscribeShell);
                // keep the stream: it receives a `state` line now and on every change
                let resp = Response::State { state: state.state_info() };
                let mut out = serde_json::to_string(&resp).unwrap_or_default();
                out.push('\n');
                if let Ok(stream) = stream.try_clone() {
                    state.ipc_subs.push(crate::state::Sub { stream, out: out.into_bytes(), latest: None, shell, stuck: None });
                    state.flush_subs();
                }
                return;
            }
        }
        Ok(req) => state.handle_ipc(req),
        Err(e) => Response::Error { message: format!("bad request: {e}") },
    };
    let mut out = serde_json::to_string(&resp).unwrap_or_default();
    out.push('\n');
    if stream.set_nonblocking(false).is_ok() && stream.set_write_timeout(Some(Duration::from_millis(500))).is_ok() {
        let _ = (&*stream).write_all(out.as_bytes());
    }
}

impl Oxide {
    fn handle_ipc(&mut self, req: Request) -> Response {
        match req {
            Request::GetConfig => Response::Config { config: Box::new(self.user_config.clone()) },
            Request::SetConfig { config } => match self.check_displays(&config.monitors) {
                Ok(()) => {
                    self.apply_config(*config);
                    Response::Ok
                }
                Err(message) => Response::Error { message },
            },
            Request::Displays => Response::Displays { displays: self.displays_info() },
            Request::TestDisplays { monitors, seconds } => match self.test_displays(monitors, seconds) {
                Ok(()) => Response::Ok,
                Err(message) => Response::Error { message },
            },
            Request::KeepDisplays => match self.keep_displays() {
                Ok(()) => Response::Ok,
                Err(message) => Response::Error { message },
            },
            Request::RevertDisplays => {
                self.revert_displays();
                Response::Ok
            }
            Request::SetRule { app_id, rule, clear } => {
                let mut cfg = oxide_config::Config::load().unwrap_or_else(|_| self.user_config.clone());
                let i = cfg.rules.iter().position(|r| r.title.is_none() && r.app_id.as_ref().is_some_and(|a| a.eq_ignore_ascii_case(&app_id)));
                let i = i.unwrap_or_else(|| {
                    cfg.rules.push(oxide_config::WindowRule { app_id: Some(app_id.clone()), ..Default::default() });
                    cfg.rules.len() - 1
                });
                let r = &mut cfg.rules[i];
                for f in &clear {
                    match f.as_str() {
                        "floating" => r.floating = None,
                        "workspace" => r.workspace = None,
                        "opacity" => r.opacity = None,
                        "blur" => r.blur = None,
                        _ => {}
                    }
                }
                r.floating = rule.floating.or(r.floating);
                r.workspace = rule.workspace.or(r.workspace);
                r.opacity = rule.opacity.or(r.opacity);
                r.blur = rule.blur.or(r.blur);
                if r.floating.is_none() && r.workspace.is_none() && r.opacity.is_none() && r.blur.is_none() {
                    cfg.rules.remove(i);
                }
                match cfg.save() {
                    Ok(()) => {
                        self.apply_config(cfg);
                        self.reapply_rules();
                        Response::Ok
                    }
                    Err(e) => Response::Error { message: e.to_string() },
                }
            }
            Request::Signal { pid, state } => match self.signal_from(pid, &state) {
                Ok(()) => Response::Ok,
                Err(message) => Response::Error { message },
            },
            Request::WhatsNewSeen => {
                self.whats_new_seen();
                Response::Ok
            }
            Request::Reload => match self.reload_config_from_disk() {
                Ok(()) => Response::Ok,
                Err(message) => Response::Error { message },
            },
            Request::Dispatch { action } => {
                self.dispatch_action(&action);
                Response::Ok
            }
            Request::GetState => Response::State { state: self.state_info() },
            Request::Binds => Response::Binds { binds: self.config.bind_list() },
            Request::Subscribe | Request::SubscribeShell => Response::Ok,
            Request::Input { input } => match {
                // a phone or watch steering the PC is activity too
                self.idle_notifier_state.notify_activity(&self.seat);
                self.last_input = std::time::Instant::now();
                self.inject(input)
            } {
                Ok(()) => Response::Ok,
                Err(message) => Response::Error { message },
            },
            Request::CaptureKey => {
                self.capture = Some(None);
                self.capture_deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
                Response::Ok
            }
            Request::Record { dir, frames } => {
                let _ = std::fs::create_dir_all(&dir);
                self.recorder = Some((dir, frames, 0));
                self.dirty = true;
                Response::Ok
            }
            Request::WindowOp { uid, op, workspace, rect } => match self.window_op(uid, &op, workspace, rect) {
                Ok(()) => Response::Ok,
                Err(message) => Response::Error { message },
            },
            Request::Activity => {
                self.idle_notifier_state.notify_activity(&self.seat);
                self.last_input = std::time::Instant::now();
                Response::Ok
            }
            Request::ForceUnlock => {
                // only a lock whose locker is gone (crashed, killed) is dropped; a living locker keeps the session
                // locked, otherwise anything that can reach the socket could unlock the screen
                if !self.locked() {
                    Response::Ok
                } else if self.lock_orphaned() {
                    use smithay::wayland::session_lock::SessionLockHandler;
                    self.unlock();
                    Response::Ok
                } else {
                    Response::Error {
                        message: "the screen locker is still running; unlock it with your password (force-unlock only drops a lock whose locker is gone)".into(),
                    }
                }
            }
            Request::CancelCapture => {
                self.capture = None;
                Response::Ok
            }
            Request::TakeCapture => {
                match &self.capture {
                    Some(Some(c)) => {
                        let combo = Some(c.clone());
                        self.capture = None;
                        Response::Captured { combo }
                    }
                    Some(None) if std::time::Instant::now() > self.capture_deadline => {
                        self.capture = None;
                        Response::Error { message: "capture timed out".into() }
                    }
                    Some(None) => Response::Captured { combo: None },
                    // not waiting any more (cancelled with Escape)
                    None => Response::Error { message: "no capture".into() },
                }
            }
            Request::RestartShell => {
                self.restart_shell();
                Response::Ok
            }
        }
    }
}

impl Oxide {
    /// Ask the bundled shell to run one of its functions (toggleLauncher, toggleWindow, …) over its open
    /// connection. False when no such shell listens (then the caller starts `quickshell ipc call` as before).
    pub fn shell_call(&mut self, call: &str) -> bool {
        let line = format!("{}\n", serde_json::json!({ "status": "call", "call": call }));
        for s in self.ipc_subs.iter_mut().filter(|s| s.shell) {
            s.out.extend_from_slice(line.as_bytes());
        }
        self.flush_subs();
        self.ipc_subs.iter().any(|s| s.shell)
    }

    /// Push the current state to every subscriber if it changed since the last push.
    pub fn broadcast_state(&mut self) {
        if self.ipc_subs.is_empty() {
            return;
        }
        let resp = Response::State { state: self.state_info() };
        let mut json = serde_json::to_string(&resp).unwrap_or_default();
        if json != self.last_state_json {
            self.last_state_json = json.clone();
            json.push('\n');
            // every subscriber gets the newest state; one that is busy (the shell while it animates) is not asked to take the ones
            // in between: only the latest waits for it
            for s in self.ipc_subs.iter_mut() {
                s.latest = Some(json.clone());
            }
        }
        self.flush_subs();
    }

    /// Write what the subscribers can take now. A full socket is not an error: what is left waits (a line that was half written is
    /// finished first, then the newest state). Dropped only when the connection is gone, or has taken nothing for ten seconds.
    pub fn flush_subs(&mut self) {
        self.write_subs();
        // a subscriber that was too busy to take the newest state gets it as soon as it can
        if self.subs_waiting() && !std::mem::replace(&mut self.flush_armed, true) {
            let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_millis(40)), |_, _, state| {
                state.flush_armed = false;
                state.flush_subs();
                TimeoutAction::Drop
            });
        }
    }

    fn write_subs(&mut self) {
        self.ipc_subs.retain_mut(|s| {
            loop {
                if s.out.is_empty() {
                    match s.latest.take() {
                        Some(l) => s.out = l.into_bytes(),
                        None => break,
                    }
                }
                match (&s.stream).write(&s.out) {
                    Ok(0) => return false,
                    Ok(n) => {
                        s.out.drain(..n);
                        s.stuck = None;
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        let since = *s.stuck.get_or_insert_with(std::time::Instant::now);
                        return since.elapsed() < std::time::Duration::from_secs(10) && s.out.len() < 4_000_000;
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => return false,
                }
            }
            true
        });
    }

    /// Anything waiting for a busy subscriber?
    pub fn subs_waiting(&self) -> bool {
        self.ipc_subs.iter().any(|s| !s.out.is_empty() || s.latest.is_some())
    }
}
