//! What a paired phone may do on a PC. Each paired device has its own [`Permissions`] (stored with it on the PC);
//! every request is checked against them before the PC acts on it.
use serde::{Deserialize, Serialize};

use crate::{files::FileMsg, ToPc};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(from = "Stored")]
pub struct Permissions {
    /// see the screen, move the pointer, type, workspaces and other window actions
    pub input: bool,
    /// play/pause, volume, brightness
    pub media: bool,
    /// lock, suspend, reboot, shut down, log out, wake other PCs
    pub power: bool,
    /// run commands (`run`, `dispatch` of exec-like actions, opening non-web addresses, the assistant)
    pub run: bool,
    /// unlock the PC (also needs "Let my phone unlock this PC" in Settings > Phone)
    pub unlock: bool,
    /// read and set the clipboard (and clipboard sync)
    pub clipboard: bool,
    /// send files to the PC (they land in the Downloads folder). Phones stored before this existed: as `input`
    pub files: bool,
}

/// The permissions as they are in remote.json: what is missing there gets its default, and `files` the one of `input` (a phone
/// that may not control the PC does not get a new permission by an update).
#[derive(Deserialize, Default)]
#[serde(default)]
struct Stored {
    input: Option<bool>,
    media: Option<bool>,
    power: Option<bool>,
    run: Option<bool>,
    unlock: Option<bool>,
    clipboard: Option<bool>,
    files: Option<bool>,
}

impl From<Stored> for Permissions {
    fn from(s: Stored) -> Self {
        let d = Self::default();
        let input = s.input.unwrap_or(d.input);
        Self {
            input,
            media: s.media.unwrap_or(d.media),
            power: s.power.unwrap_or(d.power),
            run: s.run.unwrap_or(d.run),
            unlock: s.unlock.unwrap_or(d.unlock),
            clipboard: s.clipboard.unwrap_or(d.clipboard),
            files: s.files.unwrap_or(input),
        }
    }
}

impl Default for Permissions {
    fn default() -> Self {
        Self { input: true, media: true, power: true, run: false, unlock: true, clipboard: true, files: true }
    }
}

impl Permissions {
    pub const NAMES: [&'static str; 7] = ["input", "media", "power", "run", "unlock", "clipboard", "files"];

    pub fn get(&self, name: &str) -> Option<bool> {
        Some(match name {
            "input" => self.input,
            "media" => self.media,
            "power" => self.power,
            "run" => self.run,
            "unlock" => self.unlock,
            "clipboard" => self.clipboard,
            "files" => self.files,
            _ => return None,
        })
    }

    pub fn set(&mut self, name: &str, on: bool) -> bool {
        let f = match name {
            "input" => &mut self.input,
            "media" => &mut self.media,
            "power" => &mut self.power,
            "run" => &mut self.run,
            "unlock" => &mut self.unlock,
            "clipboard" => &mut self.clipboard,
            "files" => &mut self.files,
            _ => return false,
        };
        *f = on;
        true
    }
}

/// The permission a request needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Nothing,
    Input,
    Media,
    Power,
    Run,
    Unlock,
    Clipboard,
    Files,
}

/// Window actions (`dispatch`, JSON `{"type": ...}`) that need no more than controlling the PC. A list of what is known to be
/// harmless: everything else, also actions added later, needs the permission to run commands.
const WINDOW_ACTIONS: &[&str] = &[
    "close", "toggle_floating", "toggle_fullscreen", "toggle_pin", "focus_urgent", "toggle_above", "show_overlay", "console", "show_desktop", "focus_dir",
    "move_dir", "workspace", "move_to_workspace", "workspace_rel", "workspace_existing", "move_to_workspace_rel", "toggle_special", "move_to_special",
    "cycle_windows", "toggle_window_mode", "snap_window", "focus_monitor", "move_to_monitor", "cycle_layout", "grow_master", "shrink_master", "toggle_overview",
    "set_profile", "show_shortcuts", "focus_window", "cycle_app_windows", "exit_mode", "toggle_group", "move_into_group", "group_next", "group_prev",
    "leave_group", "zoom_in", "zoom_out", "zoom_reset",
];

/// The permission one action needs. A `chain` is only as harmless as each action in it.
fn action_need(v: &serde_json::Value) -> Need {
    match v["type"].as_str().unwrap_or("") {
        "lock" | "quit" => Need::Power,
        "chain" => match v["arg"].as_array() {
            Some(list) if list.iter().all(|a| action_need(a) == Need::Input) => Need::Input,
            _ => Need::Run,
        },
        t if WINDOW_ACTIONS.contains(&t) => Need::Input,
        _ => Need::Run,
    }
}

fn dispatch_need(json: Option<&str>) -> Need {
    json.and_then(|j| serde_json::from_str(j).ok()).map_or(Need::Run, |v| action_need(&v))
}

pub fn need(msg: &ToPc) -> Need {
    match msg {
        ToPc::Ping | ToPc::Info | ToPc::Stats | ToPc::FrameAck { .. } | ToPc::ScreenStop | ToPc::AskCancel | ToPc::AskReset | ToPc::Features { .. } => Need::Nothing,
        // answers to a file this PC sends
        ToPc::File(FileMsg::Ack { .. } | FileMsg::Done { .. }) => Need::Nothing,
        ToPc::File(_) => Need::Files,
        ToPc::ScreenStart { .. } | ToPc::PointerTo { .. } | ToPc::PointerBy { .. } | ToPc::Click { .. } | ToPc::ButtonState { .. } | ToPc::Scroll { .. } | ToPc::Key { .. } | ToPc::Text { .. } => Need::Input,
        ToPc::Music { .. } => Need::Media,
        ToPc::Windows | ToPc::Apps => Need::Input,
        ToPc::ClipboardGet => Need::Clipboard,
        // the assistant can run commands on the PC
        ToPc::Ask { .. } | ToPc::AskConfirm { .. } => Need::Run,
        ToPc::Action { name, arg } => match name.as_str() {
            "lock" | "suspend" | "reboot" | "shutdown" | "logout" | "wake" => Need::Power,
            "unlock" => Need::Unlock,
            "media_play_pause" | "media_next" | "media_prev" | "volume" | "volume_up" | "volume_down" | "mute" | "brightness_up" | "brightness_down" => Need::Media,
            // ("launch" starts an installed program by its id, like a click in the launcher; "run" is any command)
            "workspace" | "notify" | "screenshot" | "window_close" | "launch" => Need::Input,
            "open_url" => {
                let a = arg.as_deref().unwrap_or("").trim().to_ascii_lowercase();
                if a.starts_with("https://") || a.starts_with("http://") {
                    Need::Input
                } else {
                    Need::Run
                }
            }
            "clipboard_set" => Need::Clipboard,
            "dispatch" => dispatch_need(arg.as_deref()),
            _ => Need::Run,
        },
    }
}

/// Whether `p` allows `msg`. `locked`: the PC's screen is locked now; `unlock_on`: "Let my phone unlock this PC".
/// While the PC is locked, running commands and compositor actions count as unlocking (`oxide-ctl unlock` could be run).
pub fn check(p: &Permissions, msg: &ToPc, locked: impl FnOnce() -> bool, unlock_on: impl FnOnce() -> bool) -> Result<(), String> {
    let n = need(msg);
    let ok = match n {
        Need::Nothing => true,
        Need::Input => p.input,
        Need::Media => p.media,
        Need::Power => p.power,
        Need::Run => p.run,
        Need::Unlock => p.unlock,
        Need::Clipboard => p.clipboard,
        Need::Files => p.files,
    };
    if !ok {
        let what = match n {
            Need::Input => "control this PC",
            Need::Media => "change media and volume",
            Need::Power => "lock, suspend or power off this PC",
            Need::Run => "run commands",
            Need::Unlock => "unlock this PC",
            Need::Clipboard => "use the clipboard",
            Need::Files => "send files",
            Need::Nothing => "",
        };
        return Err(format!("This phone may not {what}. Allow it on the PC in Settings > Phone."));
    }
    let dispatch = matches!(msg, ToPc::Action { name, .. } if name == "dispatch");
    if matches!(n, Need::Run | Need::Unlock) || dispatch {
        let unlock_allowed = p.unlock && unlock_on();
        if n == Need::Unlock && !unlock_allowed {
            return Err("Unlocking from the phone is off. Switch it on in Oxide Settings > Phone.".into());
        }
        if n != Need::Unlock && !unlock_allowed && locked() {
            return Err("The PC is locked. Unlock it first.".into());
        }
    }
    Ok(())
}

/// What a watch (through the phone's bridge) may send: the pointer, keys, media and a few safe actions. Never
/// commands, the clipboard, unlocking or the screen.
pub fn watch_allowed(msg: &ToPc) -> bool {
    match msg {
        ToPc::Ping | ToPc::Info | ToPc::Stats => true,
        ToPc::PointerTo { .. } | ToPc::PointerBy { .. } | ToPc::Click { .. } | ToPc::ButtonState { .. } | ToPc::Scroll { .. } | ToPc::Key { .. } | ToPc::Text { .. } => true,
        ToPc::Action { name, arg } => match name.as_str() {
            "lock" | "suspend" | "media_play_pause" | "media_next" | "media_prev" | "volume" | "volume_up" | "volume_down" | "mute" | "workspace" | "brightness_up" | "brightness_down" => true,
            "dispatch" => dispatch_need(arg.as_deref()) == Need::Input,
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(n: &str, a: Option<&str>) -> ToPc {
        ToPc::Action { name: n.into(), arg: a.map(String::from) }
    }

    #[test]
    fn defaults_and_run() {
        let p = Permissions::default();
        assert!(check(&p, &ToPc::Click { button: "left".into() }, || false, || false).is_ok());
        assert!(check(&p, &act("run", Some("ls")), || false, || true).is_err(), "run is off by default");
        assert!(check(&p, &act("dispatch", Some(r#"{"type":"exec","arg":"oxide-ctl unlock"}"#)), || false, || true).is_err());
        assert!(check(&p, &act("dispatch", Some(r#"{"type":"toggle_overview"}"#)), || false, || false).is_ok());
        assert!(check(&p, &act("open_url", Some("file:///etc/passwd")), || false, || false).is_err());
        assert!(check(&p, &act("open_url", Some("https://example.org")), || false, || false).is_ok());
    }

    #[test]
    fn a_chain_hides_nothing() {
        let p = Permissions::default();
        for bad in [
            r#"{"type":"chain","arg":[{"type":"exec","arg":"x"}]}"#,
            r#"{"type":"chain","arg":[{"type":"workspace","arg":2},{"type":"chain","arg":[{"type":"exec","arg":"x"}]}]}"#,
            r#"{"type":"chain","arg":[{"type":"quit"}]}"#,
            r#"{"type":"chain"}"#,
            r#"{"type":"enter_mode","arg":"x"}"#,
            r#"{"type":"something_new"}"#,
            r#"[{"type":"exec","arg":"x"}]"#,
        ] {
            assert!(check(&p, &act("dispatch", Some(bad)), || false, || true).is_err(), "{bad}");
            assert!(!watch_allowed(&act("dispatch", Some(bad))), "{bad}");
        }
        assert!(check(&p, &act("dispatch", Some(r#"{"type":"chain","arg":[{"type":"workspace","arg":2},{"type":"close"}]}"#)), || false, || false).is_ok());
    }

    #[test]
    fn locked_pc() {
        let p = Permissions { run: true, ..Default::default() };
        // run while locked would allow `oxide-ctl unlock`: only when unlocking is allowed
        assert!(check(&p, &act("run", Some("oxide-ctl unlock")), || true, || false).is_err());
        assert!(check(&p, &act("run", Some("x")), || true, || true).is_ok());
        assert!(check(&p, &act("dispatch", Some(r#"{"type":"toggle_overview"}"#)), || true, || false).is_err());
        assert!(check(&p, &act("unlock", None), || true, || false).is_err());
        assert!(check(&Permissions { unlock: false, ..p }, &act("unlock", None), || true, || true).is_err());
        assert!(check(&p, &act("unlock", None), || true, || true).is_ok());
    }

    #[test]
    fn files() {
        let start = ToPc::File(FileMsg::Start { id: 1, name: "a".into(), size: None });
        let p = Permissions::default();
        // allowed by default, also on a locked PC; the PC asks for nothing else
        assert!(check(&p, &start, || true, || false).is_ok());
        let off = Permissions { files: false, ..p };
        assert!(check(&off, &start, || false, || true).unwrap_err().contains("send files"));
        // answers to a file the PC sends itself always pass
        assert!(check(&off, &ToPc::File(FileMsg::Ack { id: 1, got: 5 }), || false, || false).is_ok());
        // never from a watch
        for m in [start, ToPc::File(FileMsg::End { id: 1 }), ToPc::File(FileMsg::Ack { id: 1, got: 5 }), ToPc::Features { list: vec![] }] {
            assert!(!watch_allowed(&m), "{m:?}");
        }
        // phones stored before this permission existed: as control
        let old = |j: &str| serde_json::from_str::<Permissions>(j).unwrap();
        assert_eq!(old("{}"), Permissions::default());
        assert!(old(r#"{"input":true,"media":false}"#).files);
        assert!(!old(r#"{"input":false}"#).files);
        assert!(old(r#"{"input":false,"files":true}"#).files);
        assert_eq!(old(&serde_json::to_string(&off).unwrap()), off);
        for n in Permissions::NAMES {
            let mut p = Permissions::default();
            assert!(p.set(n, false) && p.get(n) == Some(false));
        }
    }

    #[test]
    fn watch_allowlist() {
        assert!(watch_allowed(&ToPc::PointerBy { dx: 1.0, dy: 0.0 }));
        assert!(watch_allowed(&act("dispatch", Some(r#"{"type":"toggle_overview"}"#))));
        for bad in [act("run", Some("x")), act("unlock", None), act("clipboard_set", Some("x")), act("dispatch", Some(r#"{"type":"exec","arg":"x"}"#)), ToPc::ClipboardGet, ToPc::Ask { text: "x".into() }] {
            assert!(!watch_allowed(&bad), "{bad:?}");
        }
    }
}
