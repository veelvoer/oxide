//! IPC protocol: newline-delimited JSON over a Unix socket.
use oxide_config::{Action, Config};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    /// Fetch the live config.
    GetConfig,
    /// Replace the live config (not written to disk).
    SetConfig { config: Box<Config> },
    /// Re-read the config file from disk.
    Reload,
    /// Run a compositor action.
    Dispatch { action: Action },
    GetState,
    /// Keep the connection open; a `state` response is pushed on every change.
    Subscribe,
    /// Like `Subscribe`, from the bundled shell: it also receives `{"status":"call","call":"<function>"}` lines, so
    /// key binds open its panels without starting a process (much faster than `quickshell ipc call`).
    SubscribeShell,
    /// Synthesize keyboard or pointer input (used by automation and the AI assistant).
    Input { input: InputCmd },
    /// Stop and start the configured Quickshell shell again.
    RestartShell,
    /// Wait for the next key combination and hold it back from binds and apps (for the shortcut recorder).
    CaptureKey,
    /// Fetch (and clear) the combination captured after `CaptureKey`; `Captured { combo: None }` while waiting.
    TakeCapture,
    /// Stop waiting for a key.
    CancelCapture,
    /// Test aid: save the next `frames` rendered frames of every monitor as raw BGRX files in `dir`.
    Record { dir: String, frames: u32 },
    /// Change what "always" happens to windows of an app (saved to the config file and applied to open windows):
    /// the set fields of `rule` replace the stored ones, the field names in `clear` are removed.
    SetRule { app_id: String, rule: oxide_config::WindowRule, clear: Vec<String> },
    /// Tell Oxide about the state of a program, for the telemetry borders and context-aware layout:
    /// `state` is "busy", "error", "ok" or "clear"; `pid` is a process inside the window (e.g. your shell).
    Signal { pid: Option<u32>, state: String },
    /// The "Oxide was updated" note was read.
    WhatsNewSeen,
    /// Emergency: drop a screen lock whose locker is gone (also `oxide-ctl unlock` from another TTY).
    ForceUnlock,
    /// Do something to one window, by its `uid` (see `WindowInfo`): focus, close, float, tile, fullscreen, unfullscreen, maximize,
    /// minimize, restore, move_to_workspace (`workspace`), move (`x`, `y`), resize (`w`, `h`) or place (all four). Used by the assistant.
    WindowOp {
        uid: u64,
        op: String,
        #[serde(default)]
        workspace: Option<u32>,
        #[serde(default)]
        rect: Option<[i32; 4]>,
    },
    /// Count as user activity (resets the idle timers): a phone unlocking the PC is not a key press, and without this the idle
    /// lock fires again a few seconds later.
    Activity,
    /// Every key bind of the live config with its description and group (the shortcut sheet): answered with `Binds`.
    Binds,
    /// Every connected screen with its make, model and modes, also the ones that are turned off: answered with `Displays`.
    /// (Not part of `State`, which is pushed on every change and lists only the screens in use.)
    Displays,
    /// Try other `[[monitor]]` settings: they go back by themselves after `seconds` (5 to 120) unless `KeepDisplays` comes
    /// first. An error when they would turn off the last screen that is on. Not written to disk.
    TestDisplays {
        monitors: Vec<oxide_config::Monitor>,
        #[serde(default = "test_seconds")]
        seconds: u32,
    },
    /// Keep the settings of `TestDisplays` (live only, the caller saves them); an error when no test is running any more.
    KeepDisplays,
    /// End the test now and go back.
    RevertDisplays,
}

/// How long display settings are tried before they go back.
pub const DISPLAY_TEST_SECONDS: u32 = 15;

fn test_seconds() -> u32 {
    DISPLAY_TEST_SECONDS
}

/// Synthetic input, in global logical coordinates for the pointer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputCmd {
    Move { x: f64, y: f64 },
    /// Move the pointer by an offset (a touchpad on a phone).
    MoveBy { dx: f64, dy: f64 },
    /// button: "left", "right" or "middle"
    Button { button: String, pressed: bool },
    Click { x: f64, y: f64, button: String },
    DoubleClick { x: f64, y: f64 },
    Scroll { dx: f64, dy: f64 },
    /// An xkb key name such as "Return", "Escape" or "a"; `mods` e.g. ["ctrl", "shift"].
    Key { name: String, mods: Vec<String> },
    /// Press or release one key (to hold a modifier, e.g. Super for the HUD).
    KeyState { name: String, pressed: bool },
    Type { text: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Response {
    Ok,
    Config { config: Box<Config> },
    State { state: State },
    Error { message: String },
    /// Result of `TakeCapture`: (modifiers like "SUPER+SHIFT", key name).
    Captured { combo: Option<(String, String)> },
    /// Result of `Binds`.
    Binds { binds: Vec<oxide_config::BindInfo> },
    /// Result of `Displays`.
    Displays { displays: Vec<DisplayInfo> },
}

/// A connected screen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayInfo {
    /// The connector, e.g. "eDP-1" or "HDMI-A-1".
    pub name: String,
    /// From the screen's EDID; empty when it has none.
    pub make: String,
    pub model: String,
    /// Physical size in millimetres, 0 when not known.
    pub width_mm: i32,
    pub height_mm: i32,
    /// What the screen offers; empty for a nested window, which has one fixed size.
    pub modes: Vec<oxide_config::displays::DisplayMode>,
    /// The mode in use, None while the screen is off.
    pub current: Option<oxide_config::displays::DisplayMode>,
    pub enabled: bool,
    /// The screen whose picture this one shows.
    pub mirror_of: Option<String>,
    /// Place and scale on the desktop (0 when it is off or a mirror).
    pub x: i32,
    pub y: i32,
    pub scale: f64,
}

/// The open Alt+Tab switcher.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Switcher {
    pub uids: Vec<u64>,
    pub index: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub active_workspace: u32,
    pub workspaces: Vec<WorkspaceInfo>,
    /// Layout of the active workspace: "dwindle" or "master".
    pub layout: String,
    pub focused: Option<FocusedWindow>,
    pub windows: Vec<WindowInfo>,
    pub outputs: Vec<OutputInfo>,
    /// The config file has an error: Oxide keeps running with the last good settings until it is fixed.
    #[serde(default)]
    pub config_error: Option<ConfigProblem>,
    /// Oxide was updated since the last login: what changed (shown once).
    #[serde(default)]
    pub whats_new: Option<WhatsNew>,
    /// The Super key is being held on its own (the shell shows its ambient HUD while it is).
    #[serde(default)]
    pub super_held: bool,
    /// The Alt+Tab switcher is open: the windows in the order it lists them (uids) and the chosen one.
    #[serde(default)]
    pub switcher: Option<Switcher>,
    /// The performance profile in force: "eco", "normal" or "performance".
    #[serde(default)]
    pub profile: String,
    /// What the user chose (differs from `profile` while auto-eco is on).
    #[serde(default)]
    pub profile_choice: String,
    /// Running on mains power.
    #[serde(default)]
    pub on_ac: bool,
    /// "Animate things" is on (`animations.enabled`); off = reduce motion, the shell follows it.
    #[serde(default = "yes")]
    pub animations: bool,
    /// The binding mode in force (a `[[mode]]` name; the bar shows it), None for the normal binds.
    #[serde(default)]
    pub mode: Option<String>,
    /// Tabbed window groups (Super+G): one tile, one member shown. The compositor draws the tabs as plain segments; a
    /// shell can write the titles on them from this.
    #[serde(default)]
    pub groups: Vec<GroupInfo>,
    /// Sticky keys: the modifiers that are on for the next key or locked ("shift", "ctrl", "alt", "super").
    #[serde(default)]
    pub sticky: Vec<String>,
    /// The ones of `sticky` that are locked (pressed twice) rather than on for one key.
    #[serde(default)]
    pub sticky_locked: Vec<String>,
    /// Screen magnifier factor of the focused output (1.0 = off, up to 8.0).
    #[serde(default = "one")]
    pub zoom: f64,
    /// The screen is locked, by whatever lock screen.
    #[serde(default)]
    pub locked: bool,
}

/// A tabbed window group.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GroupInfo {
    pub id: u32,
    /// Window uids, in tab order.
    pub members: Vec<u64>,
    /// The uid of the member that is shown.
    pub active: u64,
    pub workspace: u32,
    /// Where each tab is drawn (x, y, width, height, global logical px), in `members` order; empty while the group
    /// is not shown (its workspace is hidden, or the shown member is fullscreen).
    #[serde(default)]
    pub tabs: Vec<[i32; 4]>,
}

fn one() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WhatsNew {
    pub version: String,
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConfigProblem {
    pub message: String,
    pub line: Option<usize>,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: u32,
    pub windows: u32,
    /// Shown on some monitor.
    pub visible: bool,
    /// The scratchpad workspace.
    pub special: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusedWindow {
    pub app_id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    /// Lasts as long as the window does (the windows' order changes; this does not).
    pub uid: u64,
    pub app_id: String,
    pub title: String,
    pub workspace: u32,
    pub floating: bool,
    pub focused: bool,
    pub fullscreen: bool,
    /// telemetry: "", "busy", "error", "ok", "call" or "audio"
    #[serde(default)]
    pub signal: String,
    /// What the config says should always happen to this app's windows (None = nothing).
    pub rule: Option<oxide_config::WindowRule>,
    /// Where the window is drawn right now (x, y, width, height); moves while animating.
    pub geometry: [i32; 4],
    /// Where it is going: the place the layout gave it (x, y, width, height), the same once the animation is over.
    #[serde(default)]
    pub target: [i32; 4],
    /// the app asked for attention and has not got it yet
    #[serde(default)]
    pub urgent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputInfo {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub refresh: f64,
    /// workspace shown on this output
    #[serde(default)]
    pub workspace: u32,
    /// the active output (new windows and popups go here)
    #[serde(default)]
    pub focused: bool,
}

pub fn socket_path() -> PathBuf {
    // tests run a second compositor next to the real one and must not touch its socket
    if let Some(p) = std::env::var_os("OXIDE_SOCKET") {
        return PathBuf::from(p);
    }
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir).join("oxide.sock"),
        None => private_tmp_dir().map_or_else(|| PathBuf::from("/dev/null/oxide-ipc-unavailable.sock"), |d| d.join("oxide.sock")),
    }
}

/// Without a runtime dir: `/tmp/oxide-<uid>`, created 0700 and only used when it is a real directory owned by us
/// (a shared `/tmp/oxide.sock` could be squatted by another user). None when it is not safe.
fn private_tmp_dir() -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let uid = std::fs::metadata("/proc/self").ok()?.uid();
    let dir = PathBuf::from(format!("/tmp/oxide-{uid}"));
    if let Err(e) = std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            eprintln!("oxide-ipc: cannot create {}: {e}", dir.display());
            return None;
        }
    }
    // not following symlinks: a link planted by someone else is refused like a foreign directory
    let m = std::fs::symlink_metadata(&dir).ok()?;
    if !m.is_dir() || m.uid() != uid {
        eprintln!("oxide-ipc: {} is not a directory owned by you; not using it (set XDG_RUNTIME_DIR)", dir.display());
        return None;
    }
    if m.mode() & 0o077 != 0 {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok()?;
    }
    Some(dir)
}

/// Send one request and wait for the reply.
pub fn call(req: &Request) -> std::io::Result<Response> {
    let mut s = UnixStream::connect(socket_path())?;
    let t = Some(std::time::Duration::from_secs(2));
    s.set_read_timeout(t)?;
    s.set_write_timeout(t)?;
    let mut line = serde_json::to_string(req).map_err(std::io::Error::other)?;
    line.push('\n');
    s.write_all(line.as_bytes())?;
    let mut buf = String::new();
    BufReader::new(s).read_line(&mut buf)?;
    serde_json::from_str(&buf).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_roundtrip() {
        let r = Request::Dispatch { action: Action::Workspace(3) };
        let s = serde_json::to_string(&r).unwrap();
        assert!(matches!(serde_json::from_str::<Request>(&s).unwrap(), Request::Dispatch { .. }));
    }

    #[test]
    fn displays_on_the_wire() {
        // the short forms a script would send
        let r: Request = serde_json::from_str(r#"{"cmd":"test_displays","monitors":[{"name":"DP-1","disabled":true}]}"#).unwrap();
        assert!(matches!(r, Request::TestDisplays { monitors, seconds: DISPLAY_TEST_SECONDS } if monitors[0].disabled));
        assert!(matches!(serde_json::from_str(r#"{"cmd":"displays"}"#).unwrap(), Request::Displays));
        // fields added or missing in another version are fine
        let r: Response = serde_json::from_str(r#"{"status":"displays","displays":[{"name":"DP-1","later":1,"modes":[{"width":1920,"height":1080,"refresh":60.0}]}]}"#).unwrap();
        let Response::Displays { displays } = r else { panic!() };
        assert_eq!((displays[0].modes[0].width, displays[0].modes[0].preferred, displays[0].enabled), (1920, false, false));
        let back: DisplayInfo = serde_json::from_str(&serde_json::to_string(&displays[0]).unwrap()).unwrap();
        assert_eq!(back, displays[0]);
    }
}
