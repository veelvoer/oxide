//! What a paired phone may do on a PC. Each paired device has its own [`Permissions`] (stored with it on the PC);
//! every request is checked against them before the PC acts on it.
use serde::{Deserialize, Serialize};

use crate::ToPc;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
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
}

impl Default for Permissions {
    fn default() -> Self {
        Self { input: true, media: true, power: true, run: false, unlock: true, clipboard: true }
    }
}

impl Permissions {
    pub const NAMES: [&'static str; 6] = ["input", "media", "power", "run", "unlock", "clipboard"];

    pub fn get(&self, name: &str) -> Option<bool> {
        Some(match name {
            "input" => self.input,
            "media" => self.media,
            "power" => self.power,
            "run" => self.run,
            "unlock" => self.unlock,
            "clipboard" => self.clipboard,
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
}

/// Compositor actions (`dispatch`, JSON `{"type": ...}`) that start programs.
fn dispatch_need(json: Option<&str>) -> Need {
    let t = json.and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok()).and_then(|v| v["type"].as_str().map(str::to_string)).unwrap_or_default();
    match t.as_str() {
        "lock" | "quit" => Need::Power,
        // anything unknown or that runs something
        "" | "exec" | "toggle_scratchpad" => Need::Run,
        _ => Need::Input,
    }
}

pub fn need(msg: &ToPc) -> Need {
    match msg {
        ToPc::Ping | ToPc::Info | ToPc::Stats | ToPc::FrameAck { .. } | ToPc::ScreenStop | ToPc::AskCancel | ToPc::AskReset => Need::Nothing,
        ToPc::ScreenStart { .. } | ToPc::PointerTo { .. } | ToPc::PointerBy { .. } | ToPc::Click { .. } | ToPc::ButtonState { .. } | ToPc::Scroll { .. } | ToPc::Key { .. } | ToPc::Text { .. } => Need::Input,
        ToPc::ClipboardGet => Need::Clipboard,
        // the assistant can run commands on the PC
        ToPc::Ask { .. } | ToPc::AskConfirm { .. } => Need::Run,
        ToPc::Action { name, arg } => match name.as_str() {
            "lock" | "suspend" | "reboot" | "shutdown" | "logout" | "wake" => Need::Power,
            "unlock" => Need::Unlock,
            "media_play_pause" | "media_next" | "media_prev" | "volume" | "volume_up" | "volume_down" | "mute" | "brightness_up" | "brightness_down" => Need::Media,
            "workspace" | "notify" | "screenshot" => Need::Input,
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
    };
    if !ok {
        let what = match n {
            Need::Input => "control this PC",
            Need::Media => "change media and volume",
            Need::Power => "lock, suspend or power off this PC",
            Need::Run => "run commands",
            Need::Unlock => "unlock this PC",
            Need::Clipboard => "use the clipboard",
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
    fn watch_allowlist() {
        assert!(watch_allowed(&ToPc::PointerBy { dx: 1.0, dy: 0.0 }));
        assert!(watch_allowed(&act("dispatch", Some(r#"{"type":"toggle_overview"}"#))));
        for bad in [act("run", Some("x")), act("unlock", None), act("clipboard_set", Some("x")), act("dispatch", Some(r#"{"type":"exec","arg":"x"}"#)), ToPc::ClipboardGet, ToPc::Ask { text: "x".into() }] {
            assert!(!watch_allowed(&bad), "{bad:?}");
        }
    }
}
