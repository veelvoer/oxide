//! What the phone can make the PC do. Everything goes through ordinary tools (oxide-ctl, systemctl, playerctl,
//! wpctl, wl-clipboard), so the PC behaves exactly as if you did it yourself.
use std::process::{Command, Stdio};

use oxide_ipc::{call, InputCmd, Request, Response};

fn run(cmd: &str, args: &[&str]) -> Result<(), String> {
    let st = Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    match st {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{cmd} failed ({s})")),
        Err(e) => Err(format!("{cmd}: {e}")),
    }
}

/// Start a program and go on; a thread waits for its end (otherwise it stays as a zombie while this service runs).
pub fn spawn(cmd: &str, args: &[&str]) -> Result<(), String> {
    let mut c = Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("{cmd}: {e}"))?;
    std::thread::spawn(move || c.wait());
    Ok(())
}

fn oxide(req: Request) -> Result<(), String> {
    match call(&req) {
        Ok(Response::Error { message }) => Err(message),
        Ok(_) => Ok(()),
        Err(e) => Err(format!("Oxide is not running here ({e})")),
    }
}

pub fn input(cmd: InputCmd) -> Result<(), String> {
    oxide(Request::Input { input: cmd })
}

/// The geometry of an output (global position and size), to map phone touches onto it.
pub fn output_geometry(name: Option<&str>) -> Option<(f64, f64, f64, f64)> {
    let Ok(Response::State { state }) = call(&Request::GetState) else { return None };
    let o = state.outputs.iter().find(|o| name.is_some_and(|n| n == o.name)).or_else(|| state.outputs.first())?;
    Some((o.x as f64, o.y as f64, o.width as f64, o.height as f64))
}

/// Start a program the way a shortcut does (with the desktop's environment).
pub fn start(cmd: &str) -> Result<(), String> {
    oxide(Request::Dispatch { action: oxide_config::Action::Exec(cmd.to_string()) }).or_else(|_| spawn("sh", &["-c", cmd]))
}

pub fn action(name: &str, arg: Option<&str>) -> Result<(), String> {
    match name {
        "lock" => run("oxide-ctl", &["lock"]).or_else(|_| run("loginctl", &["lock-session"])),
        "unlock" => {
            // only when the PC's owner allowed it (Settings > Phone, checked with the phone's permissions in the server
            // too); the phone asks for its biometrics before it sends this
            if !oxide_config::Config::load().map(|c| c.remote.phone_unlock).unwrap_or(false) {
                return Err("Unlocking from the phone is off. Switch it on in Oxide Settings > Phone.".into());
            }
            // unlock, then count it as activity: otherwise the idle timer (long past its limit) locks the screen again
            // a few seconds later. Asked twice: the first call can fall between the shell's restarts or a busy moment.
            let mut r = run("oxide-ctl", &["ipc", "shell", "unlock"]);
            if r.is_err() {
                std::thread::sleep(std::time::Duration::from_millis(400));
                r = run("oxide-ctl", &["ipc", "shell", "unlock"]);
            }
            let _ = run("oxide-ctl", &["activity"]);
            r
        }
        "suspend" => run("systemctl", &["suspend"]),
        "reboot" => run("systemctl", &["reboot"]),
        "shutdown" => run("systemctl", &["poweroff"]),
        "logout" => run("oxide-ctl", &["quit"]),
        "media_play_pause" => run("playerctl", &["play-pause"]),
        "media_next" => run("playerctl", &["next"]),
        "media_prev" => run("playerctl", &["previous"]),
        "mute" => run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]).or_else(|_| run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"])),
        "volume" => {
            let v: u32 = arg.and_then(|a| a.parse().ok()).ok_or("volume needs a number")?;
            let pct = format!("{}%", v.min(150));
            run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &pct]).or_else(|_| run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pct]))
        }
        "workspace" => {
            let n: u32 = arg.and_then(|a| a.parse().ok()).ok_or("workspace needs a number")?;
            oxide(Request::Dispatch { action: oxide_config::Action::Workspace(n) })
        }
        // any compositor action, as JSON: {"type":"toggle_floating"}, {"type":"workspace_existing","arg":1}, …
        "dispatch" => {
            let j = arg.ok_or("no action")?;
            let action: oxide_config::Action = serde_json::from_str(j).map_err(|e| format!("bad action: {e}"))?;
            oxide(Request::Dispatch { action })
        }
        "volume_up" => run("wpctl", &["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", "5%+"]).or_else(|_| run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "+5%"])),
        "volume_down" => run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"]).or_else(|_| run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "-5%"])),
        "brightness_up" => run("brightnessctl", &["set", "+10%"]),
        "brightness_down" => run("brightnessctl", &["set", "10%-"]),
        "screenshot" => spawn("sh", &["-c", "grim - | wl-copy -t image/png"]),
        "window_close" => crate::apps::close(arg.unwrap_or("")),
        "launch" => crate::apps::start(arg.unwrap_or("")),
        "run" => {
            let c = arg.filter(|a| !a.trim().is_empty()).ok_or("nothing to run")?;
            start(c)
        }
        "open_url" => spawn("xdg-open", &[arg.ok_or("no address")?]),
        "notify" => spawn("notify-send", &["-a", "Oxide Remote", "From your phone", arg.unwrap_or("")]),
        "clipboard_set" => {
            use std::io::Write;
            let mut c = Command::new("wl-copy").stdin(Stdio::piped()).spawn().map_err(|e| format!("wl-copy: {e}"))?;
            c.stdin.take().map(|mut s| s.write_all(arg.unwrap_or("").as_bytes()));
            c.wait().map(|_| ()).map_err(|e| e.to_string())
        }
        // wake another PC on this network: "aa:bb:cc:dd:ee:ff" or "aa:bb:cc:dd:ee:ff 192.168.1.20"
        "wake" => {
            let mut it = arg.unwrap_or("").split_whitespace();
            let mac = it.next().ok_or("no MAC address")?;
            let bcast = it.next().and_then(|ip| ip.parse::<std::net::Ipv4Addr>().ok()).map(|ip| {
                let o = ip.octets();
                std::net::Ipv4Addr::new(o[0], o[1], o[2], 255)
            });
            oxide_remote_proto::wake(mac, bcast).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown action {other}")),
    }
}

/// What the compositor says about the lock.
#[derive(Debug, PartialEq)]
enum LockAnswer {
    /// Oxide does not run here (no socket)
    NoCompositor,
    /// its socket is there, but there was no usable answer
    Silent,
    /// its state; `None`: an Oxide that does not report the lock
    State(Option<bool>),
}

/// The answer to `get_state`. Read as plain JSON, so it works with an Oxide that has no `locked` in its state yet.
fn lock_answer(line: &str) -> LockAnswer {
    match serde_json::from_str::<serde_json::Value>(line) {
        Ok(v) if v["state"].is_object() => LockAnswer::State(v["state"]["locked"].as_bool()),
        _ => LockAnswer::Silent,
    }
}

fn ask_lock(socket: &std::path::Path) -> LockAnswer {
    use std::io::{BufRead, BufReader, Write};
    if !socket.exists() {
        return LockAnswer::NoCompositor;
    }
    let ask = || -> std::io::Result<String> {
        let mut s = std::os::unix::net::UnixStream::connect(socket)?;
        let t = Some(std::time::Duration::from_secs(2));
        s.set_read_timeout(t)?;
        s.set_write_timeout(t)?;
        writeln!(s, "{}", serde_json::to_string(&Request::GetState)?)?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line)?;
        Ok(line)
    };
    ask().map_or(LockAnswer::Silent, |l| lock_answer(&l))
}

/// `marker`: Oxide's own lock screen left its marker. When the compositor should know but does not say, the PC counts as
/// locked.
fn locked(answer: LockAnswer, marker: bool) -> bool {
    match answer {
        LockAnswer::State(Some(l)) => l,
        LockAnswer::State(None) | LockAnswer::NoCompositor => marker,
        LockAnswer::Silent => true,
    }
}

/// Whether the screen is locked now, by any lock screen: the compositor knows. (Oxide's own lock screen also leaves a marker
/// in the runtime directory while it is up.)
pub fn pc_locked() -> bool {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let marker = std::fs::read_dir(dir).map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().starts_with("oxide-locked"))).unwrap_or(false);
    locked(ask_lock(&oxide_ipc::socket_path()), marker)
}

/// Password managers (KeePassXC, KDE) mark what they copy with `x-kde-passwordManagerHint`: such a clip is never synced.
pub fn clipboard_is_secret() -> bool {
    Command::new("wl-paste").arg("--list-types").output().map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.trim() == "x-kde-passwordManagerHint")).unwrap_or(false)
}

pub fn clipboard() -> String {
    Command::new("wl-paste").args(["-n", "-t", "text"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

/// The clipboard text for a phone (sync or asked for); an error when a password manager put it there.
pub fn clipboard_to_share() -> Result<String, String> {
    let secret = || Err("A password manager put a secret on the PC's clipboard: it is not sent.".to_string());
    if clipboard_is_secret() {
        return secret();
    }
    let text = clipboard();
    // it can have changed while it was read
    if clipboard_is_secret() {
        return secret();
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_or_not() {
        // the compositor decides, whatever lock screen it is
        assert!(locked(lock_answer(r#"{"status":"state","state":{"locked":true}}"#), false));
        assert!(!locked(lock_answer(r#"{"status":"state","state":{"locked":false}}"#), true));
        // an Oxide without `locked`, or no Oxide: the marker
        for m in [true, false] {
            assert_eq!(locked(lock_answer(r#"{"status":"state","state":{}}"#), m), m);
            assert_eq!(locked(LockAnswer::NoCompositor, m), m);
        }
        // it does not answer, or with something else: locked
        for l in ["", "garbage", r#"{"status":"error","message":"x"}"#] {
            assert!(locked(lock_answer(l), false), "{l}");
        }
        // a socket nobody listens on
        let p = std::env::temp_dir().join(format!("oxide-lock-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&p);
        assert_eq!(ask_lock(&p), LockAnswer::NoCompositor);
        drop(std::os::unix::net::UnixListener::bind(&p).unwrap());
        assert_eq!(ask_lock(&p), LockAnswer::Silent);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn finished_programs_are_collected() {
        spawn("true", &[]).unwrap();
        // no zombie child is left once it has ended
        let me = std::process::id().to_string();
        let zombies = || {
            std::fs::read_dir("/proc")
                .unwrap()
                .flatten()
                .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
                .filter(|s| s.contains("(true) Z ") && s.split(") Z ").nth(1).and_then(|r| r.split(' ').next()) == Some(&me))
                .count()
        };
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        std::thread::sleep(std::time::Duration::from_millis(100));
        while zombies() > 0 && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(zombies(), 0);
    }
}
