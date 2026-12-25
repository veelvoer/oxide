//! Shared configuration schema for the compositor and the settings GUI.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub mod avatars;
pub mod mods;
pub mod presets;
pub mod risk;
pub mod sync;
pub mod a11y_keys;
pub mod ai;
pub mod anim;
pub mod autotheme;
pub mod defaults;
pub mod displays;
pub mod hyprland;
pub mod import_common;
pub mod import_hyprlua;
pub mod import_niri;
pub mod import_sway;
pub mod material;
pub mod portals;
pub mod session;
pub mod theme;
pub mod zoom;

/// Workspace id used for the special (scratchpad) workspace.
pub const SPECIAL_WS: u32 = 100;
/// Workspaces of macro scratchpads: GROUP_WS + the scratchpad's index (never listed as normal workspaces).
pub const GROUP_WS: u32 = 200;

/// The layout version of the config file written by this build.
pub const CONFIG_VERSION: u32 = 1;

/// Print: the picture is copied only when an area was chosen and grim could take it. (`grim -g "$(slurp)" - | wl-copy`, the
/// first version, emptied the clipboard when the selection was cancelled.)
const AREA_SHOT: &str = "a=$(slurp) && f=$(mktemp) && { grim -g \"$a\" \"$f\" && wl-copy -t image/png < \"$f\"; rm -f \"$f\"; }";
const OLD_AREA_SHOT: &str = "grim -g \"$(slurp)\" - | wl-copy";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// The version of this file's layout. A file from before versions (or from an older one) is copied to `oxide.toml.bak-vN`
    /// before it is first rewritten, so an update can never cost you your settings.
    pub config_version: u32,
    pub general: General,
    pub decoration: Decoration,
    pub animations: Animations,
    pub input: Input,
    pub layout: LayoutCfg,
    #[serde(rename = "monitor")]
    pub monitors: Vec<Monitor>,
    #[serde(rename = "bind")]
    pub binds: Vec<Bind>,
    /// Binding modes (submaps): `[[mode]]` with a `name`, `[[mode.binds]]` and `exit` keys; entered with `enter_mode`.
    #[serde(rename = "mode", skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<Mode>,
    pub shell: ShellCfg,
    pub theme: theme::ThemeCfg,
    /// Parts that use the user's own configuration (Advanced mode); everything else is Oxide's standard.
    pub own: defaults::OwnCfg,
    pub terminal: defaults::TerminalCfg,
    #[serde(rename = "mouse_bind")]
    pub mouse_binds: Vec<MouseBind>,
    #[serde(rename = "rule")]
    pub rules: Vec<WindowRule>,
    /// Macro scratchpads: groups of apps summoned and dismissed together with one key.
    #[serde(rename = "scratchpad")]
    pub scratchpads: Vec<Scratchpad>,
    /// The phone app (Oxide Remote): run oxide-remoted so paired phones can connect.
    pub remote: RemoteCfg,
    /// Updates from the git repository (oxide-ctl update).
    pub update: UpdateCfg,
    /// The floating window manager (general.floating_mode): its own settings, separate from the tiling ones.
    pub floating: FloatingCfg,
    /// Things on the desktop itself: hot corners, night light, remembering where apps were.
    pub desktop: DesktopCfg,
    /// Performance profile, lid and idle behaviour.
    pub power: PowerCfg,
    /// Sticky, slow and bounce keys, and the middle-click paste switch.
    pub accessibility: AccessibilityCfg,
    pub exec_once: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// The Quickshell bar/shell Oxide starts and supervises.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ShellCfg {
    pub enabled: bool,
    /// Name of a folder in `shells_dir()` that contains `shell.qml`.
    pub active: String,
}

impl Default for ShellCfg {
    fn default() -> Self {
        Self { enabled: true, active: "oxide".into() }
    }
}

/// Folder holding all installed shells: `~/.config/oxide/shells`.
pub fn shells_dir() -> PathBuf {
    Config::path().with_file_name("shells")
}

/// Symlink that always points at the running shell: `~/.config/oxide/active-shell`.
/// Folders that may hold wallpapers, most personal first (the bundled photos live in the last ones).
pub fn wallpaper_dirs() -> Vec<std::path::PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share"))).unwrap_or_default();
    vec![data.join("oxide/wallpapers"), "/usr/local/share/oxide/wallpapers".into(), "/usr/share/oxide/wallpapers".into()]
}

/// Where Oxide's own QML modules live (`import Oxide`), most personal first.
pub fn qml_dirs() -> Vec<std::path::PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share"))).unwrap_or_default();
    vec![data.join("oxide/qml"), "/usr/local/share/oxide/qml".into(), "/usr/share/oxide/qml".into()]
}

/// Names (file stems) of the photos you can pick, without duplicates.
pub fn wallpaper_names() -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for d in wallpaper_dirs() {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png")) {
                if let Some(n) = p.file_stem().and_then(|x| x.to_str()) {
                    if !v.iter().any(|x| x == n) {
                        v.push(n.to_string());
                    }
                }
            }
        }
    }
    v.sort();
    v
}

pub fn active_shell_link() -> PathBuf {
    Config::path().with_file_name("active-shell")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct General {
    pub gaps_in: i32,
    pub gaps_out: i32,
    pub border_size: i32,
    /// One color, or several for a gradient ("#rrggbb" or "#rrggbbaa").
    #[serde(deserialize_with = "one_or_many")]
    pub active_border: Vec<String>,
    /// Gradient direction in degrees.
    pub border_angle: f32,
    pub inactive_border: String,
    pub layout: LayoutKind,
    pub focus_follows_mouse: bool,
    /// the pointer goes to the window that gets the focus (when it is not over it already)
    pub cursor_follows_focus: bool,
    pub cursor_theme: String,
    pub cursor_size: u32,
    /// Fraction used for the default floating window size.
    pub float_size: f32,
    /// A normal floating window manager instead of tiling: every window floats and they overlap, you move and resize them with the
    /// mouse (Super+drag, or the edges), Alt+Tab switches windows like on Windows, and there is no scratchpad.
    pub floating_mode: bool,
    /// Start XWayland for X11 applications.
    pub xwayland: bool,
    /// Super + mouse wheel switches workspaces.
    pub scroll_workspaces: bool,
    /// Which windows Alt+Tab goes through: "all" (every workspace; one elsewhere is gone to when Alt is let go),
    /// "workspace" (the current one) or "app" (the windows of the focused app).
    pub switcher_scope: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum LayoutKind {
    #[default]
    Dwindle,
    Master,
    /// Columns side by side on an endless strip that slides to the focused window.
    Scrolling,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LayoutCfg {
    /// Master layout: fraction of the screen the master area takes.
    pub master_factor: f32,
    /// Dwindle: split ratio for new windows (0.1..0.9).
    pub split_ratio: f32,
    /// A window that needs you (a build failed in it, it is in a call) grows without you resizing it.
    pub context_aware: bool,
    /// How much of its share such a window takes (0.5..0.85).
    pub focus_weight: f32,
    /// Scrolling layout: the width of a column as a fraction of the screen (0.25..1).
    pub scroll_width: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Decoration {
    pub rounding: i32,
    pub active_opacity: f32,
    pub inactive_opacity: f32,
    pub blur: Blur,
    pub shadow: Shadow,
    pub dim_inactive: f32,
    /// Borders that tell you something: a red pulse when a build fails, a sweep while it runs, a green flash when it
    /// succeeds, a slow breath during a call, and a warmer focus border when the CPU is busy.
    pub telemetry: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Blur {
    pub enabled: bool,
    pub size: u32,
    pub passes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Shadow {
    pub enabled: bool,
    pub range: u32,
    pub color: String,
}

/// A named easing: either a cubic bezier or a damped spring.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Curve {
    pub name: String,
    /// "bezier" or "spring"
    pub kind: String,
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub mass: f32,
    pub stiffness: f32,
    pub dampening: f32,
}

impl Default for Curve {
    fn default() -> Self {
        Self { name: String::new(), kind: "bezier".into(), x1: 0.25, y1: 1.0, x2: 0.5, y2: 1.0, mass: 0.7, stiffness: 130.0, dampening: 16.0 }
    }
}

impl Curve {
    pub fn is_spring(&self) -> bool {
        self.kind == "spring"
    }
    pub fn bezier(name: &str, x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { name: name.into(), kind: "bezier".into(), x1, y1, x2, y2, ..Self::default() }
    }
    pub fn spring(name: &str, mass: f32, stiffness: f32, dampening: f32) -> Self {
        Self { name: name.into(), kind: "spring".into(), mass, stiffness, dampening, ..Self::default() }
    }
}

/// One animated thing (like Hyprland's animation "leaf").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Anim {
    pub enabled: bool,
    /// Bezier curves: duration is speed x 100 ms. Springs ignore it (physics decides).
    pub speed: f32,
    /// Name of one of `Animations::curves`.
    pub curve: String,
    /// "none", "slide", "popin 90%" or "gnomed" (windows and workspaces).
    pub style: String,
}

impl Default for Anim {
    fn default() -> Self {
        Self { enabled: true, speed: 4.0, curve: "ease".into(), style: String::new() }
    }
}

impl Anim {
    pub fn new(speed: f32, curve: &str, style: &str) -> Self {
        Self { enabled: true, speed, curve: curve.into(), style: style.into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Animations {
    pub enabled: bool,
    pub curves: Vec<Curve>,
    /// Windows moving and resizing (layout changes).
    pub windows: Anim,
    pub windows_in: Anim,
    pub windows_out: Anim,
    pub fade_in: Anim,
    pub fade_out: Anim,
    pub workspaces: Anim,
    /// Border color when focus changes.
    pub border: Anim,
}

impl Animations {
    /// Look a curve up by name; unknown names fall back to a gentle ease.
    pub fn curve(&self, name: &str) -> Curve {
        self.curves
            .iter()
            .find(|c| c.name == name)
            .cloned()
            .unwrap_or_else(|| Curve::bezier("ease", 0.25, 1.0, 0.5, 1.0))
    }
}

pub fn default_curves() -> Vec<Curve> {
    vec![
        Curve::bezier("ease", 0.25, 1.0, 0.5, 1.0),
        Curve::bezier("snap", 0.15, 0.0, 0.1, 1.0),
        Curve::bezier("soft", 0.4, 0.0, 0.2, 1.0),
        Curve::bezier("linear", 0.0, 0.0, 1.0, 1.0),
        Curve::spring("spring", 0.7, 130.0, 16.0),
        Curve::spring("bounce", 0.6, 170.0, 9.0),
        // Material 3 Expressive motion (mass 1; damping = 2 * ratio * sqrt(stiffness))
        Curve::spring("m3-spatial", 1.0, 380.0, 31.2),
        Curve::spring("m3-fast", 1.0, 800.0, 33.9),
        Curve::spring("m3-effects", 1.0, 1600.0, 80.0),
    ]
}

impl Animations {
    /// Material 3 Expressive: springy moves and openings, calm fades.
    pub fn expressive() -> Self {
        Self {
            windows: Anim::new(4.0, "m3-spatial", ""),
            windows_in: Anim::new(4.0, "m3-spatial", "popin 86%"),
            windows_out: Anim::new(2.6, "m3-effects", "popin 92%"),
            workspaces: Anim::new(4.0, "m3-spatial", "slide"),
            fade_in: Anim::new(3.0, "m3-effects", ""),
            fade_out: Anim::new(2.1, "m3-effects", ""),
            border: Anim::new(4.0, "m3-effects", ""),
            ..Self::default()
        }
    }
}

impl Default for Animations {
    fn default() -> Self {
        Self {
            enabled: true,
            curves: default_curves(),
            windows: Anim::new(4.0, "spring", ""),
            windows_in: Anim::new(3.6, "spring", "gnomed"),
            windows_out: Anim::new(2.2, "spring", "gnomed"),
            fade_in: Anim::new(3.0, "ease", ""),
            fade_out: Anim::new(2.1, "ease", ""),
            workspaces: Anim::new(4.5, "spring", "slide"),
            border: Anim::new(4.0, "ease", ""),
        }
    }
}

/// Keyboard and mouse help (`[accessibility]`). The key filters apply to the physical keyboard only: keys sent by
/// `oxide-ctl input`, the phone app and send-key binds are not filtered.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AccessibilityCfg {
    /// Sticky keys: Shift, Ctrl, Alt or Super pressed and let go on its own stays on for the next key; pressed twice
    /// it stays on until pressed a third time.
    pub sticky_keys: bool,
    /// Slow keys: a key counts only after it was held this long (ms); 0 = off.
    pub slow_keys_ms: u32,
    /// Bounce keys: a key pressed again within this time (ms) after it was let go is ignored; 0 = off.
    pub bounce_keys_ms: u32,
    /// Middle-click pastes the last selected text (the primary selection). Off: apps are not offered it.
    pub middle_click_paste: bool,
    /// Screen magnifier: how much one zoom in / out (`zoom_in`, `zoom_out`, Super+Ctrl+scroll) changes the factor.
    pub zoom_step: f64,
}

impl Default for AccessibilityCfg {
    fn default() -> Self {
        Self { sticky_keys: false, slow_keys_ms: 0, bounce_keys_ms: 0, middle_click_paste: true, zoom_step: 0.5 }
    }
}

impl AccessibilityCfg {
    /// Any of the key filters is on.
    pub fn filters_keys(&self) -> bool {
        self.sticky_keys || self.slow_keys_ms > 0 || self.bounce_keys_ms > 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Input {
    pub kb_layout: String,
    pub kb_variant: String,
    pub kb_options: String,
    pub repeat_rate: i32,
    pub repeat_delay: i32,
    /// Natural scrolling on touchpads (content follows the fingers).
    pub natural_scroll: bool,
    /// Natural scrolling on mice and other pointers with a wheel, set apart from the touchpad's.
    pub mouse_natural_scroll: bool,
    /// Swipe with this many fingers on a touchpad to go to the next / previous workspace (0 = off).
    pub swipe_fingers: u32,
    /// Swiping left goes to the previous workspace instead of the next one.
    pub swipe_invert: bool,
    /// How far the fingers must travel (touchpad units) before the workspace changes.
    pub swipe_distance: f64,
    /// Pressing and letting go of Alt on its own is not passed on to apps: Electron and Chromium apps show their hidden menu bar
    /// (File, Edit, View ...) at that. Alt as part of a shortcut or a click works as always.
    pub alt_tap_quiet: bool,
    pub tap_to_click: bool,
    pub disable_while_typing: bool,
    pub sensitivity: f64,
    /// "adaptive" or "flat"
    pub accel_profile: String,
    pub scroll_factor: f64,
    pub numlock_on_start: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Monitor {
    pub name: String,
    /// 0 (or a size the screen does not offer) uses the screen's preferred mode.
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    pub refresh: Option<f64>,
    /// None places the screen automatically, to the right of the others.
    pub x: Option<i32>,
    pub y: Option<i32>,
    #[serde(default = "scale_one")]
    pub scale: f64,
    /// Turned off. The last screen that is on stays on, whatever this says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    /// Show the picture of the screen with this name instead of extending the desktop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<String>,
}

fn scale_one() -> f64 {
    1.0
}

impl Default for Monitor {
    fn default() -> Self {
        Self { name: String::new(), width: 0, height: 0, refresh: None, x: None, y: None, scale: 1.0, disabled: false, mirror: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bind {
    /// e.g. "SUPER+SHIFT", "ALT"
    pub mods: String,
    /// xkb keysym name, e.g. "Return", "q", "1"
    pub key: String,
    /// One action, or a list run in order: `action = [{ type = "exec", arg = "foo" }, { type = "workspace", arg = 2 }]`
    /// (kept as `Action::Chain` inside; written back in the single form when there is one).
    #[serde(deserialize_with = "one_or_chain", serialize_with = "ser_chain")]
    pub action: Action,
    /// What the shortcut does, in words (the shortcut sheet, Super+/); None: described from the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
}

impl Bind {
    pub fn new(mods: &str, key: &str, action: Action) -> Self {
        Self { mods: mods.into(), key: key.into(), action, desc: None }
    }

    /// The text the shortcut sheet shows: the user's own words, or one made from the action.
    pub fn describe(&self) -> String {
        match self.desc.as_deref().map(str::trim) {
            Some(d) if !d.is_empty() => d.to_string(),
            _ => self.action.describe(),
        }
    }
}

fn one_or_chain<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Action, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum V {
        One(Action),
        Many(Vec<Action>),
    }
    Ok(match V::deserialize(d)? {
        V::One(a) => a,
        V::Many(mut v) if v.len() == 1 => v.remove(0),
        V::Many(v) => Action::Chain(v),
    })
}

fn ser_chain<S: serde::Serializer>(a: &Action, s: S) -> Result<S::Ok, S::Error> {
    match a {
        Action::Chain(v) if v.len() != 1 => v.serialize(s),
        Action::Chain(v) => v[0].serialize(s),
        a => a.serialize(s),
    }
}

/// A binding mode (a submap): while it is active only its binds (and the global ones) work, other keys are swallowed,
/// and one of the `exit` keys (Escape by default) leaves it. Entered with the `enter_mode` action.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Mode {
    pub name: String,
    /// `[[mode.binds]]`, the same form as `[[bind]]`.
    #[serde(default, alias = "bind")]
    pub binds: Vec<Bind>,
    /// Keys that leave the mode, e.g. "Escape" or "SUPER+r".
    #[serde(default = "default_mode_exit")]
    pub exit: Vec<String>,
}

fn default_mode_exit() -> Vec<String> {
    vec!["Escape".into()]
}

/// "SUPER+r" -> ("SUPER", "r"); "Escape" -> ("", "Escape"). A lone "+" is the key itself.
pub fn split_combo(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.rfind('+') {
        Some(i) if i > 0 && i + 1 < s.len() => (&s[..i], &s[i + 1..]),
        _ => ("", s),
    }
}

/// One line of the shortcut sheet (`oxide-ctl binds`, the `binds` IPC request).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BindInfo {
    pub mods: String,
    pub key: String,
    pub desc: String,
    /// "Windows", "Workspaces", "Apps", "System", or "Mode: <name>" for the binds of a binding mode.
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "arg", rename_all = "snake_case")]
pub enum Action {
    Exec(String),
    Close,
    ToggleFloating,
    ToggleFullscreen,
    /// Pin the focused window: it floats and follows you to every workspace (video call, notes, a player).
    TogglePin,
    /// go to the window that asked for attention (it is marked on the bar)
    FocusUrgent,
    /// keep the window in front of the others (it floats)
    ToggleAbove,
    /// show the overlay that holding Super shows (also over a fullscreen window) for a few seconds; again hides it
    ShowOverlay,
    /// open or close the Oxide console (the full-screen interface for a controller)
    Console,
    /// the shell tells the compositor the console was closed or opened (so the controller follows)
    ConsoleOpen(bool),
    /// the console is about to start a program ("game" or "app"): its window opens fullscreen and the console is its home
    /// (Guide button). In an "app" the controller is keyboard and pointer, a "game" reads the controller itself.
    ConsoleLaunch(String),
    /// hide every window to look at the desktop; again to bring them back
    ShowDesktop,
    FocusDir(Dir),
    MoveDir(Dir),
    Workspace(u32),
    MoveToWorkspace(u32),
    /// Go to the next (+1) or previous (-1) workspace, wrapping around.
    WorkspaceRel(i32),
    /// Next (+1) or previous (-1) workspace that has windows (or is shown), like Hyprland's `e+1`.
    WorkspaceExisting(i32),
    MoveToWorkspaceRel(i32),
    /// Show or hide the special (scratchpad) workspace.
    ToggleSpecial,
    MoveToSpecial,
    /// Alt+Tab: the next (1) or previous (-1) window, most recently used first; the choice sticks when Alt is let go.
    CycleWindows(i32),
    /// Tiling <-> a normal floating window manager.
    ToggleWindowMode,
    /// Floating window manager: snap the focused window: "left", "right", "max" (up), "restore" (down), "tl", "tr", "bl", "br".
    SnapWindow(String),
    FocusMonitor(Dir),
    MoveToMonitor(Dir),
    CycleLayout,
    GrowMaster,
    ShrinkMaster,
    ReloadConfig,
    /// Press another key for the focused app, e.g. "alt+Left" or "ctrl+shift+t".
    SendKey(String),
    /// Show or hide a macro scratchpad (by name).
    ToggleScratchpad(String),
    /// Zoom out to the overview of all workspaces (and back).
    ToggleOverview,
    /// Performance profile: "eco", "normal" or "performance" (saved).
    SetProfile(String),
    /// Lock the screen now.
    Lock,
    Quit,
    /// Open or close the shortcut sheet (every bind, searchable).
    ShowShortcuts,
    /// Focus a window by its uid (see the IPC state), going to its workspace first (the launcher's window results).
    FocusWindow(u64),
    /// The next (+1) or previous (-1) window of the focused app, on any workspace (Super+`).
    CycleAppWindows(i32),
    /// Enter a binding mode (a `[[mode]]`, by name): until it is left only its keys (and the other shortcuts) work.
    EnterMode(String),
    /// Leave the binding mode (also its `exit` keys, Escape by default).
    ExitMode,
    /// Tabbed groups: make the focused window a group of tabs (one tile, one window shown); on a grouped window it
    /// dissolves the group.
    ToggleGroup,
    /// Join the window in that direction into the focused window's group (made a group first if it is not one).
    MoveIntoGroup(Dir),
    /// Show the next tab of the focused group.
    GroupNext,
    /// Show the previous tab of the focused group.
    GroupPrev,
    /// Take the focused window out of its group (it gets its own tile again).
    LeaveGroup,
    /// Screen magnifier: zoom the screen under the pointer in by `[accessibility] zoom_step` (up to 8x).
    ZoomIn,
    /// Zoom out by one step (1x is off).
    ZoomOut,
    /// Turn the zoom off.
    ZoomReset,
    /// Several actions, in order: what `action = [ ... ]` in a bind becomes.
    Chain(Vec<Action>),
}

impl Action {
    /// What the action does, in words (the shortcut sheet uses it when a bind has no `desc`).
    pub fn describe(&self) -> String {
        use Action::*;
        let dir = |d: &Dir| match d {
            Dir::Left => "left",
            Dir::Right => "right",
            Dir::Up => "up",
            Dir::Down => "down",
        };
        match self {
            Exec(cmd) => match cmd.trim() {
                "oxide-ctl launcher" | "oxide-ctl ipc shell toggleLauncher" => "Open the launcher".into(),
                "oxide-ctl terminal" => "Open a terminal".into(),
                "oxide-ctl files" => "Open the file manager".into(),
                "oxide-settings" => "Open Settings".into(),
                "oxide-ctl lock" => "Lock the screen".into(),
                c => format!("Run {c}"),
            },
            Close => "Close the window".into(),
            ToggleFloating => "Float or tile the window".into(),
            ToggleFullscreen => "Fullscreen the window".into(),
            TogglePin => "Pin the window on every workspace".into(),
            FocusUrgent => "Go to the window that wants attention".into(),
            ToggleAbove => "Keep the window above the others".into(),
            ShowOverlay => "Show the overlay".into(),
            Console => "Open the console".into(),
            ConsoleOpen(_) => "Console opened or closed".into(),
            ConsoleLaunch(_) => "The console starts a program".into(),
            ShowDesktop => "Show the desktop".into(),
            FocusDir(d) => format!("Focus the window {}", dir(d)),
            MoveDir(d) => format!("Move the window {}", dir(d)),
            Workspace(n) => format!("Go to workspace {n}"),
            MoveToWorkspace(n) => format!("Move the window to workspace {n}"),
            WorkspaceRel(d) => if *d > 0 { "Next workspace".into() } else { "Previous workspace".into() },
            WorkspaceExisting(d) => if *d > 0 { "Next workspace with windows".into() } else { "Previous workspace with windows".into() },
            MoveToWorkspaceRel(d) => if *d > 0 { "Move the window to the next workspace".into() } else { "Move the window to the previous workspace".into() },
            ToggleSpecial => "Show or hide the scratchpad".into(),
            MoveToSpecial => "Move the window to the scratchpad".into(),
            CycleWindows(d) => if *d > 0 { "Switch to the next window".into() } else { "Switch to the previous window".into() },
            ToggleWindowMode => "Switch between tiling and floating".into(),
            SnapWindow(s) => format!("Snap the window: {s}"),
            FocusMonitor(d) => format!("Focus the monitor {}", dir(d)),
            MoveToMonitor(d) => format!("Move the window to the monitor {}", dir(d)),
            CycleLayout => "Change the layout".into(),
            GrowMaster => "Make the main area bigger".into(),
            ShrinkMaster => "Make the main area smaller".into(),
            ReloadConfig => "Reload the settings".into(),
            SendKey(k) => format!("Press {k}"),
            ToggleScratchpad(n) => format!("Show or hide the {n} scratchpad"),
            ToggleOverview => "Overview of all workspaces".into(),
            SetProfile(p) => format!("Performance profile: {p}"),
            Lock => "Lock the screen".into(),
            Quit => "Log out (quit Oxide)".into(),
            ShowShortcuts => "Show every shortcut".into(),
            FocusWindow(_) => "Focus a window".into(),
            CycleAppWindows(d) => if *d > 0 { "Next window of this app".into() } else { "Previous window of this app".into() },
            EnterMode(m) => format!("Enter the {m} mode"),
            ExitMode => "Leave the mode".into(),
            ToggleGroup => "Make the window a tab group (or ungroup it)".into(),
            MoveIntoGroup(d) => format!("Put the window {} into this tab group", dir(d)),
            GroupNext => "Next tab of the group".into(),
            GroupPrev => "Previous tab of the group".into(),
            LeaveGroup => "Take the window out of its tab group".into(),
            ZoomIn => "Zoom the screen in".into(),
            ZoomOut => "Zoom the screen out".into(),
            ZoomReset => "Turn the screen zoom off".into(),
            Chain(v) => v.iter().map(Action::describe).collect::<Vec<_>>().join(", then "),
        }
    }

    /// The group of the shortcut sheet the action belongs to: "Windows", "Workspaces", "Apps" or "System".
    pub fn category(&self) -> &'static str {
        use Action::*;
        match self {
            Exec(cmd) => {
                let c = cmd.trim();
                if c.starts_with("wpctl") || c.starts_with("brightnessctl") || c.starts_with("playerctl") || c.contains("lock") || c.contains("grim") || c.contains("toggleScreenshot") {
                    "System"
                } else {
                    "Apps"
                }
            }
            Close | ToggleFloating | ToggleFullscreen | TogglePin | FocusUrgent | ToggleAbove | FocusDir(_) | MoveDir(_) | CycleWindows(_)
            | SnapWindow(_) | CycleLayout | GrowMaster | ShrinkMaster | FocusWindow(_) | CycleAppWindows(_) | ToggleGroup | MoveIntoGroup(_)
            | GroupNext | GroupPrev | LeaveGroup => "Windows",
            // keys that type other keys (Alt+J = Left arrow, ...): their own group, they are not window commands
            SendKey(_) => "Typing",
            Workspace(_) | MoveToWorkspace(_) | WorkspaceRel(_) | WorkspaceExisting(_) | MoveToWorkspaceRel(_) | ToggleSpecial | MoveToSpecial
            | FocusMonitor(_) | MoveToMonitor(_) | ToggleOverview | ShowDesktop | ToggleScratchpad(_) => "Workspaces",
            Chain(v) => v.first().map_or("System", Action::category),
            _ => "System",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MouseBind {
    pub mods: String,
    pub button: MouseButton,
    pub action: MouseAction,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MouseAction {
    MoveWindow,
    ResizeWindow,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RemoteCfg {
    pub enabled: bool,
    /// Also reachable away from home: the router is asked to forward the port (UPnP) and paired phones learn
    /// the PC's address through an encrypted note on `rendezvous`.
    pub anywhere: bool,
    /// A ntfy server (https://ntfy.sh or your own) used to tell phones where the PC is; only encrypted data goes there.
    pub rendezvous: String,
    /// Leave an encrypted note with this PC's current addresses, so paired phones find it on any network (also
    /// when the network blocks the search). Only the phones can read it.
    pub notes: bool,
    /// The phone's screen on the PC (oxide-ctl phone, Super+P): longest side in pixels, video bit rate in Mbit/s,
    /// and whether its sound plays on the PC too.
    pub phone_max_size: u32,
    pub phone_bitrate: u32,
    pub phone_audio: bool,
    /// A paired phone may unlock the lock screen (the phone asks for its fingerprint, face, PIN or pattern first).
    pub phone_unlock: bool,
    /// Keep the clipboard text the same on this PC and the connected phones and PCs (it goes through the encrypted link).
    pub clipboard_sync: bool,
}

impl Default for RemoteCfg {
    fn default() -> Self {
        Self { enabled: false, anywhere: false, rendezvous: "https://ntfy.sh".into(), notes: true, phone_max_size: 1600, phone_bitrate: 12, phone_audio: false, phone_unlock: false, clipboard_sync: false }
    }
}

/// What happens when the lid closes, and when nobody touches the computer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PowerCfg {
    /// "eco" (calm: no blur, no shadows, quick motion, power saver), "normal", or "performance" (everything on,
    /// the system's performance profile).
    pub profile: String,
    /// Also switch the system's power profile (power-profiles-daemon: power-saver / balanced / performance).
    pub system_profile: bool,
    /// Switch to eco by itself on battery below this percentage (0 = never).
    pub auto_eco_below: u32,
    /// Lid closed on battery / on power: "system" (the system decides), "nothing", "lock", "suspend", "lock_suspend".
    pub lid_battery: String,
    pub lid_ac: String,
    /// Closing the lid does nothing while an external screen is connected (a laptop used as a desktop).
    pub lid_ignore_external: bool,
    /// Wait this long (seconds) after the lid closed before acting, so a quick close and open does nothing.
    pub lid_delay: u32,
    /// Lock the screen when the lid opens again is never needed; but lock when the system goes to sleep for any reason.
    pub lock_before_sleep: bool,
    /// Lock after this many minutes without input (0 = never), on battery and on power.
    pub idle_lock_battery: u32,
    pub idle_lock_ac: u32,
    /// Suspend after this many minutes without input (0 = never).
    pub idle_suspend_battery: u32,
    pub idle_suspend_ac: u32,
    /// No idle lock or suspend while a window is fullscreen (video, presentations).
    pub idle_inhibit_fullscreen: bool,
}

impl Default for PowerCfg {
    fn default() -> Self {
        Self {
            profile: "normal".into(),
            system_profile: true,
            auto_eco_below: 0,
            lid_battery: "lock_suspend".into(),
            lid_ac: "lock".into(),
            lid_ignore_external: true,
            lid_delay: 0,
            lock_before_sleep: true,
            idle_lock_battery: 5,
            idle_lock_ac: 10,
            idle_suspend_battery: 15,
            idle_suspend_ac: 0,
            idle_inhibit_fullscreen: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UpdateCfg {
    /// Look for a new version now and then, build and install it; what changed is shown at the next login.
    pub auto: bool,
    pub repo: String,
    pub branch: String,
    /// Install only commits that carry a release tag (`v1.2.3`): the newest tagged one, not whatever the branch holds now.
    pub tagged_only: bool,
    /// Also require the release tag to carry a valid signature (`git verify-tag`; the signer's key must be in your keyring).
    pub verify_signatures: bool,
    /// The fingerprint of the key release tags must be signed with. When set, a tag is only installed if `git verify-tag`
    /// reports a valid signature by exactly this key (its primary key or a subkey).
    pub signing_key: String,
}

impl Default for UpdateCfg {
    fn default() -> Self {
        Self { auto: false, repo: "https://github.com/veelvoer/oxide".into(), branch: "main".into(), tagged_only: true, verify_signatures: false, signing_key: String::new() }
    }
}

impl UpdateCfg {
    /// The repository may only be an https:// or ssh:// address or `user@host:path` (never a local path, `ext::` or
    /// another git transport, never something git could read as an option).
    pub fn repo_ok(repo: &str) -> bool {
        let r = repo;
        if r.is_empty() || r.len() > 512 || r.starts_with('-') || r.contains("::") || r.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return false;
        }
        let host_ok = |h: &str| !h.is_empty() && !h.starts_with('-') && h.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:[]@_".contains(&b));
        if let Some(rest) = r.strip_prefix("https://").or_else(|| r.strip_prefix("ssh://")) {
            let host = rest.split('/').next().unwrap_or("");
            return host_ok(host) && rest.len() > host.len() + 1;
        }
        // scp-like: git@github.com:owner/repo.git
        match r.split_once(':') {
            Some((uh, path)) if !r.contains("://") => {
                let (user, host) = uh.split_once('@').unwrap_or(("", uh));
                !user.starts_with('-') && user.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) && uh.contains('@') && host_ok(host) && !host.contains(['@', ':']) && !path.is_empty() && !path.starts_with('-')
            }
            _ => false,
        }
    }

    /// A branch name git accepts (`git check-ref-format` rules), from `A-Z a-z 0-9 . _ / -` only.
    pub fn branch_ok(b: &str) -> bool {
        !b.is_empty()
            && b.len() <= 200
            && !b.starts_with('-')
            && b.bytes().all(|c| c.is_ascii_alphanumeric() || b"._/-".contains(&c))
            && !b.contains("..")
            && !b.contains("//")
            && !b.starts_with('/')
            && !b.ends_with('/')
            && !b.ends_with('.')
            && !b.ends_with(".lock")
            && b.split('/').all(|c| !c.starts_with('.') && !c.ends_with(".lock"))
    }

    /// The signing key as an upper-case fingerprint (spaces dropped), `None` when unset; `Some("")` when it is not a
    /// full fingerprint (40 or 64 hex digits; such a key never matches).
    pub fn signing_fpr(&self) -> Option<String> {
        let k: String = self.signing_key.chars().filter(|c| !c.is_whitespace()).collect::<String>().trim_start_matches("0x").to_ascii_uppercase();
        if k.is_empty() {
            return None;
        }
        Some(if (k.len() == 40 || k.len() == 64) && k.bytes().all(|b| b.is_ascii_hexdigit()) { k } else { String::new() })
    }
}

/// The floating window manager: a window opens as big as the screen allows (or centered at a size) and lies over the others; you snap
/// it to the edges, to halves and quarters of the screen, and Alt+Tab shows a switcher.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FloatingCfg {
    /// How a new window opens: "maximized" (fills the screen) or "centered" (at `open_size`).
    pub open: String,
    /// Size of a centered window as a fraction of the screen.
    pub open_size: f32,
    /// Windows leave the gaps (and the border) around them as in tiling; off: they go right to the screen's edge.
    pub keep_gaps: bool,
    /// Dragging a window against an edge or a corner of the screen snaps it to a half, a quarter or the whole screen.
    pub snap: bool,
    /// How close to the edge (px) the pointer must be to snap.
    pub snap_distance: i32,
    /// Show where the window will land while you drag it.
    pub snap_preview: bool,
    /// Super+arrow keys snap the window (left/right half, maximize, back to its size).
    pub keyboard_snap: bool,
    /// How wide (px) the zone around a window is where its edges and corners can be dragged to resize.
    pub resize_zone: i32,
    /// Alt+Tab shows the switcher with the apps' icons (off: it switches at once, without a picture).
    pub switcher: bool,
}

impl Default for FloatingCfg {
    fn default() -> Self {
        Self { open: "maximized".into(), open_size: 0.7, keep_gaps: true, snap: true, snap_distance: 28, snap_preview: true, keyboard_snap: true, resize_zone: 8, switcher: true }
    }
}

/// Hot corners, night light and remembered places.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct DesktopCfg {
    pub hot_corners: HotCorners,
    pub night: NightLight,
    /// A program opens where it was the last time you used it (workspace, and floating size and place). Off: it opens where the layout puts it.
    pub restore_places: bool,
    /// Programs that were open at logout start again at the next login, on their workspace (session.json in
    /// $XDG_STATE_HOME/oxide, saved every minute and at quit). Off by default.
    pub restore_session: bool,
    /// Console mode: a game controller moves the pointer, clicks and switches windows (see pad.rs for the buttons).
    pub console: bool,
}

/// The pointer rests in a corner of the screen for a moment: something happens. Each corner is "" (nothing), "overview",
/// "launcher", "control" (quick settings), "notifications", "scratchpad", "lock" or "pin" (pin or unpin the focused window).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HotCorners {
    pub enabled: bool,
    /// How long the pointer must rest in the corner (ms), so that passing through does nothing.
    pub delay_ms: u32,
    pub top_left: String,
    pub top_right: String,
    pub bottom_left: String,
    pub bottom_right: String,
}

impl Default for HotCorners {
    fn default() -> Self {
        Self { enabled: false, delay_ms: 350, top_left: "overview".into(), top_right: String::new(), bottom_left: String::new(), bottom_right: String::new() }
    }
}

/// A warm tint over the whole screen in the evening (done by the compositor itself: it works on every screen and needs no gamma tables).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NightLight {
    pub enabled: bool,
    /// 0..1: how warm.
    pub strength: f32,
    /// "always", or "schedule" (from `from` to `to`, local time, "HH:MM").
    pub mode: String,
    pub from: String,
    pub to: String,
}

impl Default for NightLight {
    fn default() -> Self {
        Self { enabled: false, strength: 0.5, mode: "schedule".into(), from: "21:00".into(), to: "07:00".into() }
    }
}

/// A group of windows that appears and disappears as one, arranged side by side over the current workspace.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Scratchpad {
    pub name: String,
    pub apps: Vec<ScratchApp>,
    /// Size of the group as a fraction of the screen.
    pub width: f32,
    pub height: f32,
}

impl Default for Scratchpad {
    fn default() -> Self {
        Self { name: String::new(), apps: vec![], width: 0.84, height: 0.72 }
    }
}

/// One member of a scratchpad: the window to take (by app id) and how to start it when it is not open.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ScratchApp {
    pub app_id: String,
    pub exec: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WindowRule {
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub floating: Option<bool>,
    pub workspace: Option<u32>,
    pub opacity: Option<f32>,
    /// Force background blur on (or off) for matching windows.
    pub blur: Option<bool>,
    /// Pin matching windows: they float and are on every workspace.
    pub sticky: Option<bool>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            gaps_in: 7,
            gaps_out: 3,
            border_size: 2,
            active_border: vec!["#88c0d0".into(), "#81a1c1".into(), "#b48ead".into()],
            border_angle: 45.0,
            inactive_border: "#4c566aaa".into(),
            layout: LayoutKind::Dwindle,
            focus_follows_mouse: true,
            cursor_follows_focus: false,
            cursor_theme: "default".into(),
            cursor_size: 24,
            float_size: 0.6,
            floating_mode: false,
            xwayland: true,
            scroll_workspaces: true,
            switcher_scope: "all".into(),
        }
    }
}
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum V {
        One(String),
        Many(Vec<String>),
    }
    Ok(match V::deserialize(d)? {
        V::One(s) => vec![s],
        V::Many(v) => v,
    })
}

impl Default for LayoutCfg {
    fn default() -> Self {
        Self { master_factor: 0.55, split_ratio: 0.5, context_aware: true, focus_weight: 0.62, scroll_width: 0.6 }
    }
}
impl Default for Decoration {
    fn default() -> Self {
        Self {
            rounding: 12,
            active_opacity: 1.0,
            inactive_opacity: 0.94,
            blur: Blur::default(),
            shadow: Shadow::default(),
            dim_inactive: 0.0,
            telemetry: true,
        }
    }
}
impl Default for Blur {
    fn default() -> Self {
        Self { enabled: true, size: 14, passes: 3 }
    }
}
impl Default for Shadow {
    fn default() -> Self {
        Self { enabled: true, range: 12, color: "#171a20aa".into() }
    }
}
/// The keyboard layout (and variant) the system is set up with, so a new install types what the keys say:
/// `$XKB_DEFAULT_LAYOUT`, /etc/default/keyboard, an X11 keyboard snippet, the console keymap, else "us".
pub fn detect_layout() -> (String, String) {
    let clean = |v: &str| v.trim().trim_matches('"').split(',').next().unwrap_or("").trim().to_string();
    if let Ok(l) = std::env::var("XKB_DEFAULT_LAYOUT") {
        if !clean(&l).is_empty() {
            return (clean(&l), std::env::var("XKB_DEFAULT_VARIANT").map(|v| clean(&v)).unwrap_or_default());
        }
    }
    let from_kv = |text: &str, lk: &str, vk: &str| -> Option<(String, String)> {
        let find = |k: &str| text.lines().filter_map(|l| l.trim().strip_prefix(k)).map(|r| r.trim_start_matches(['=', ' ']).to_string()).next();
        let l = clean(&find(lk)?);
        (!l.is_empty()).then(|| (l, find(vk).map(|v| clean(&v)).unwrap_or_default()))
    };
    if let Some(r) = std::fs::read_to_string("/etc/default/keyboard").ok().and_then(|t| from_kv(&t, "XKBLAYOUT", "XKBVARIANT")) {
        return r;
    }
    // Option "XkbLayout" "be"
    if let Ok(t) = std::fs::read_to_string("/etc/X11/xorg.conf.d/00-keyboard.conf") {
        let opt = |k: &str| t.lines().find(|l| l.contains(k)).and_then(|l| l.split('"').nth(3)).map(|v| clean(v));
        if let Some(l) = opt("XkbLayout").filter(|l| !l.is_empty()) {
            return (l, opt("XkbVariant").unwrap_or_default());
        }
    }
    if let Ok(t) = std::fs::read_to_string("/etc/vconsole.conf") {
        if let Some(k) = t.lines().find_map(|l| l.strip_prefix("KEYMAP=")) {
            // "be-latin1" -> "be", "us" -> "us", "de-nodeadkeys" -> "de"
            let l = clean(k).split(['-', '_']).next().unwrap_or("").to_string();
            if l.len() == 2 {
                return (l, String::new());
            }
        }
    }
    ("us".into(), String::new())
}

impl Default for Input {
    fn default() -> Self {
        Self {
            kb_layout: detect_layout().0,
            kb_variant: detect_layout().1,
            kb_options: String::new(),
            repeat_rate: 25,
            repeat_delay: 600,
            natural_scroll: true,
            mouse_natural_scroll: false,
            swipe_fingers: 3,
            swipe_invert: false,
            swipe_distance: 60.0,
            alt_tap_quiet: true,
            tap_to_click: true,
            disable_while_typing: true,
            sensitivity: 0.0,
            accel_profile: "flat".into(),
            scroll_factor: 1.0,
            numlock_on_start: false,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        use Action::*;
        let b = |mods: &str, key: &str, desc: &str, action| Bind { mods: mods.into(), key: key.into(), action, desc: Some(desc.into()) };
        // Defaults mirror the author's Hyprland setup: IJKL navigation (I up, J left, K down, L right).
        let mut binds = vec![
            b("SUPER", "q", "Open a terminal", Exec("oxide-ctl terminal".into())),
            b("SUPER", "c", "Close the window", Close),
            b("SUPER", "m", "Log out (quit Oxide)", Quit),
            b("SUPER", "e", "Open the file manager", Exec("oxide-ctl files".into())),
            b("SUPER", "v", "Float or tile the window", ToggleFloating),
            b("SUPER", "f", "Fullscreen the window", ToggleFullscreen),
            b("SUPER", "r", "Open the launcher", Exec("oxide-ctl launcher".into())),
            b("ALT", "space", "Open the launcher", Exec("oxide-ctl launcher".into())),
            b("SUPER", "comma", "Open Settings", Exec("oxide-settings".into())),
            b("SUPER", "a", "Open the assistant", Exec("oxide-ctl ipc ai toggle".into())),
            b("SUPER+SHIFT", "a", "Show or hide the companion", Exec("oxide-ctl ipc companion toggle".into())),
            b("SUPER", "z", "Quick settings", Exec("oxide-ctl ipc shell toggleControl".into())),
            b("SUPER", "o", "Window options", Exec("oxide-ctl ipc shell toggleWindow".into())),
            b("SUPER", "d", "Open the launcher", Exec("oxide-ctl ipc shell toggleLauncher".into())),
            // the phone's screen in a window (scrcpy)
            b("SUPER", "p", "Show the phone's screen", Exec("oxide-ctl phone".into())),
            b("SUPER+SHIFT", "p", "Unlock the phone", Exec("oxide-ctl phone unlock".into())),
            // Alt + J K I L act as the arrow keys everywhere (add Shift or Ctrl to select or jump words)
            b("ALT", "j", "Left arrow", SendKey("Left".into())),
            b("ALT", "k", "Down arrow", SendKey("Down".into())),
            b("ALT", "i", "Up arrow", SendKey("Up".into())),
            b("ALT", "l", "Right arrow", SendKey("Right".into())),
            b("ALT+SHIFT", "j", "Select left", SendKey("shift+Left".into())),
            b("ALT+SHIFT", "k", "Select down", SendKey("shift+Down".into())),
            b("ALT+SHIFT", "i", "Select up", SendKey("shift+Up".into())),
            b("ALT+SHIFT", "l", "Select right", SendKey("shift+Right".into())),
            b("ALT+CTRL", "j", "Word left", SendKey("ctrl+Left".into())),
            b("ALT+CTRL", "l", "Word right", SendKey("ctrl+Right".into())),
            b("SUPER+SHIFT", "n", "Notifications", Exec("oxide-ctl ipc shell toggleNotifications".into())),
            b("SUPER+SHIFT", "v", "Clipboard history", Exec("oxide-ctl ipc shell toggleClipboard".into())),
            b("SUPER+SHIFT", "x", "Lock the screen", Exec("oxide-ctl lock".into())),
            b("SUPER", "n", "Lock the screen", Exec("oxide-ctl lock".into())),
            b("", "Print", "Screenshot of an area (copied)", Exec(AREA_SHOT.into())),
            b("SHIFT", "Print", "Screenshot and recording panel", Exec("oxide-ctl ipc shell toggleScreenshot".into())),
            // focus: arrows and IJKL
            b("SUPER", "Left", "Focus the window to the left", FocusDir(Dir::Left)),
            b("SUPER", "Right", "Focus the window to the right", FocusDir(Dir::Right)),
            b("SUPER", "Up", "Focus the window above", FocusDir(Dir::Up)),
            b("SUPER", "Down", "Focus the window below", FocusDir(Dir::Down)),
            b("SUPER", "j", "Focus the window to the left", FocusDir(Dir::Left)),
            b("SUPER", "l", "Focus the window to the right", FocusDir(Dir::Right)),
            b("SUPER", "i", "Focus the window above", FocusDir(Dir::Up)),
            b("SUPER", "k", "Focus the window below", FocusDir(Dir::Down)),
            // move windows
            b("SUPER+CTRL", "p", "Pin the window on every workspace", TogglePin),
            b("SUPER", "u", "Go to the window that wants attention", FocusUrgent),
            b("SUPER+CTRL", "t", "Keep the window above the others", ToggleAbove),
            b("SUPER+ALT", "d", "Show the desktop", ShowDesktop),
            b("SUPER+CTRL", "j", "Move the window left", MoveDir(Dir::Left)),
            b("SUPER+CTRL", "l", "Move the window right", MoveDir(Dir::Right)),
            b("SUPER+CTRL", "i", "Move the window up", MoveDir(Dir::Up)),
            b("SUPER+CTRL", "k", "Move the window down", MoveDir(Dir::Down)),
            // tabbed groups: several windows in one tile, one shown, tabs above it
            b("SUPER", "g", "Make the window a tab group (or ungroup it)", ToggleGroup),
            b("SUPER+SHIFT", "g", "Take the window out of its tab group", LeaveGroup),
            b("SUPER", "bracketright", "Next tab of the group", GroupNext),
            b("SUPER", "bracketleft", "Previous tab of the group", GroupPrev),
            b("SUPER+ALT", "j", "Put the window to the left into this tab group", MoveIntoGroup(Dir::Left)),
            b("SUPER+ALT", "l", "Put the window to the right into this tab group", MoveIntoGroup(Dir::Right)),
            b("SUPER+ALT", "i", "Put the window above into this tab group", MoveIntoGroup(Dir::Up)),
            b("SUPER+ALT", "k", "Put the window below into this tab group", MoveIntoGroup(Dir::Down)),
            // workspaces
            b("SUPER+SHIFT", "l", "Next workspace", WorkspaceRel(1)),
            b("SUPER+SHIFT", "j", "Previous workspace", WorkspaceRel(-1)),
            b("SUPER+SHIFT+ALT", "l", "Move the window to the next workspace", MoveToWorkspaceRel(1)),
            b("SUPER+SHIFT+ALT", "j", "Move the window to the previous workspace", MoveToWorkspaceRel(-1)),
            b("ALT", "Tab", "Show or hide the scratchpad", ToggleSpecial),
            b("SUPER+SHIFT", "s", "Move the window to the scratchpad", MoveToSpecial),
            // layout and monitors (Oxide specific)
            b("SUPER", "space", "Change the layout", CycleLayout),
            b("SUPER", "Tab", "Overview of all workspaces", ToggleOverview),
            b("SUPER", "slash", "Show every shortcut", ShowShortcuts),
            b("SUPER", "grave", "Next window of this app", CycleAppWindows(1)),
            b("SUPER", "minus", "Make the main area smaller", ShrinkMaster),
            b("SUPER", "equal", "Make the main area bigger", GrowMaster),
            b("SUPER+SHIFT", "r", "Reload the settings", ReloadConfig),
            // screen magnifier (Super+= / Super+- already size the main area; GNOME uses Super+Alt+= / - too)
            b("SUPER+ALT", "equal", "Zoom the screen in", ZoomIn),
            b("SUPER+ALT", "minus", "Zoom the screen out", ZoomOut),
            b("SUPER", "0", "Turn the screen zoom off", ZoomReset),
            b("SUPER+SHIFT", "Left", "Focus the monitor to the left", FocusMonitor(Dir::Left)),
            b("SUPER+SHIFT", "Right", "Focus the monitor to the right", FocusMonitor(Dir::Right)),
            b("SUPER+CTRL", "Left", "Move the window to the left monitor", MoveToMonitor(Dir::Left)),
            b("SUPER+CTRL", "Right", "Move the window to the right monitor", MoveToMonitor(Dir::Right)),
            // media and hardware keys
            b("", "XF86AudioRaiseVolume", "Volume up", Exec("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%+ || pactl set-sink-volume @DEFAULT_SINK@ +5%".into())),
            b("", "XF86AudioLowerVolume", "Volume down", Exec("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%- || pactl set-sink-volume @DEFAULT_SINK@ -5%".into())),
            b("", "XF86AudioMute", "Mute sound", Exec("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle || pactl set-sink-mute @DEFAULT_SINK@ toggle".into())),
            b("", "XF86AudioMicMute", "Mute the microphone", Exec("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle || pactl set-source-mute @DEFAULT_SOURCE@ toggle".into())),
            b("", "XF86MonBrightnessUp", "Brighter screen", Exec("brightnessctl -e4 -n2 set 5%+".into())),
            b("", "XF86MonBrightnessDown", "Dimmer screen", Exec("brightnessctl -e4 -n2 set 5%-".into())),
            b("", "XF86AudioNext", "Next track", Exec("playerctl next".into())),
            b("", "XF86AudioPause", "Play or pause", Exec("playerctl play-pause".into())),
            b("", "XF86AudioPlay", "Play or pause", Exec("playerctl play-pause".into())),
            b("", "XF86AudioPrev", "Previous track", Exec("playerctl previous".into())),
        ];
        for n in 1..=9u32 {
            binds.push(b("SUPER", &n.to_string(), &format!("Go to workspace {n}"), Workspace(n)));
            binds.push(b("SUPER+SHIFT", &n.to_string(), &format!("Move the window to workspace {n}"), MoveToWorkspace(n)));
        }
        Self {
            config_version: CONFIG_VERSION,
            general: General::default(),
            decoration: Decoration::default(),
            animations: Animations::default(),
            input: Input::default(),
            layout: LayoutCfg::default(),
            // every screen is used as it comes (add [[monitor]] entries to set a mode, scale or position)
            monitors: vec![],
            binds,
            modes: vec![],
            mouse_binds: vec![
                MouseBind { mods: "SUPER".into(), button: MouseButton::Left, action: MouseAction::MoveWindow },
                MouseBind { mods: "SUPER".into(), button: MouseButton::Right, action: MouseAction::ResizeWindow },
            ],
            rules: ["codium", "codium-url-handler", "VSCodium", "code"]
                .iter()
                .map(|c| WindowRule { app_id: Some((*c).into()), opacity: Some(0.92), ..WindowRule::default() })
                // the phone's screen floats, at the phone's own size
                .chain(std::iter::once(WindowRule { app_id: Some("scrcpy".into()), floating: Some(true), ..WindowRule::default() }))
                .collect(),
            scratchpads: vec![],
            remote: RemoteCfg::default(),
            update: UpdateCfg::default(),
            floating: FloatingCfg::default(),
            desktop: DesktopCfg::default(),
            power: PowerCfg::default(),
            accessibility: AccessibilityCfg::default(),
            exec_once: vec![],
            shell: ShellCfg::default(),
            theme: theme::ThemeCfg::default(),
            own: defaults::OwnCfg::default(),
            terminal: defaults::TerminalCfg::default(),
            env: vec![],
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Parse(toml::de::Error),
    Ser(toml::ser::Error),
}
impl Error {
    /// The line of the config file a parse error points at (1-based).
    pub fn line(&self) -> Option<usize> {
        match self {
            Error::Parse(e) => {
                let span = e.span()?;
                let text = std::fs::read_to_string(Config::path()).ok()?;
                Some(text.get(..span.start.min(text.len()))?.matches('\n').count() + 1)
            }
            _ => None,
        }
    }

    /// The error without the source excerpt toml adds (for a one-line message).
    pub fn short(&self) -> String {
        match self {
            Error::Parse(e) => e.message().trim().to_string(),
            other => other.to_string(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Parse(e) => write!(f, "parse: {e}"),
            Error::Ser(e) => write!(f, "serialize: {e}"),
        }
    }
}
impl std::error::Error for Error {}

impl Config {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("oxide").join("oxide.toml")
    }

    pub fn from_toml(s: &str) -> Result<Self, Error> {
        toml::from_str(s).map_err(Error::Parse)
    }

    pub fn to_toml(&self) -> Result<String, Error> {
        toml::to_string_pretty(self).map_err(Error::Ser)
    }

    /// Load from disk; a missing file yields defaults.
    pub fn load() -> Result<Self, Error> {
        // safe mode (the session restarted after crashes): the defaults, whatever the file says; nothing is written either
        if std::env::var_os("OXIDE_SAFE").is_some() {
            return Ok(Self::default());
        }
        match std::fs::read_to_string(Self::path()) {
            Ok(s) => Self::from_toml(&s).map(|mut c| {
                // a file of an older layout: keep a copy of it before it is rewritten
                if !s.contains("config_version") || c.config_version < CONFIG_VERSION {
                    let old = if s.contains("config_version") { c.config_version } else { 0 };
                    let bak = Self::path().with_extension(format!("toml.bak-v{old}"));
                    if !bak.exists() {
                        let _ = std::fs::write(&bak, &s);
                    }
                    c.config_version = CONFIG_VERSION;
                } else if c.config_version > CONFIG_VERSION {
                    // written by a newer Oxide: keys this build does not know would be lost on the next save
                    let bak = Self::path().with_extension(format!("toml.bak-v{}", c.config_version));
                    if !bak.exists() {
                        let _ = std::fs::write(&bak, &s);
                        eprintln!("oxide: oxide.toml is from a newer Oxide (layout {}, this build knows {CONFIG_VERSION}); a copy is kept in {}", c.config_version, bak.display());
                    }
                }
                // the first bar lived in ~/.config/oxide/bar and was started from exec_once: the shell replaced it
                c.exec_once.retain(|cmd| !cmd.contains(".config/oxide/bar"));
                c.add_missing_shell_binds();
                // hyprlock was the first screen locker; the shell has its own lock screen now
                for b in c.binds.iter_mut() {
                    if matches!(&b.action, Action::Exec(cmd) if cmd.trim() == "hyprlock") {
                        b.action = Action::Exec("oxide-ctl lock".into());
                    }
                }
                // older configs called the shell by its path; `oxide-ctl ipc` finds the active shell by itself
                for b in c.binds.iter_mut() {
                    if let Action::Exec(cmd) = &b.action {
                        if let Some(rest) = cmd.trim().strip_prefix("quickshell -p $HOME/.config/oxide/active-shell ipc call ") {
                            b.action = Action::Exec(format!("oxide-ctl ipc {rest}"));
                        } else if cmd.trim() == "kitty -e yazi" {
                            b.action = Action::Exec("oxide-ctl files".into());
                        }
                    }
                }
                // rofi was the first launcher; the shell has its own now
                for b in c.binds.iter_mut() {
                    if matches!(&b.action, Action::Exec(cmd) if cmd.trim() == "rofi -show drun") {
                        b.action = Action::Exec("oxide-ctl launcher".into());
                    }
                }
                c.fix_old_area_shot();
                c
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Error::Io(e)),
        }
    }

    /// Load to change and save again: unlike `load().unwrap_or_default()`, a file that does not parse is never replaced
    /// by defaults. It is copied to `oxide.toml.broken-<unix time>` and the error is returned, so the caller stops.
    pub fn load_for_edit() -> Result<Self, Error> {
        Self::load().inspect_err(|e| {
            if matches!(e, Error::Parse(_)) {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let _ = std::fs::copy(Self::path(), Self::path().with_extension(format!("toml.broken-{t}")));
            }
        })
    }

    /// Every shortcut with its description and group, for the shortcut sheet (binds without a key are left out).
    pub fn bind_list(&self) -> Vec<BindInfo> {
        self.binds
            .iter()
            .filter(|b| !b.key.trim().is_empty())
            .map(|b| BindInfo { mods: b.mods.clone(), key: b.key.clone(), desc: b.describe(), category: b.action.category().into() })
            .chain(self.modes.iter().flat_map(|m| {
                let cat = format!("Mode: {}", m.name);
                m.binds
                    .iter()
                    .filter(|b| !b.key.trim().is_empty())
                    .map(move |b| BindInfo { mods: b.mods.clone(), key: b.key.clone(), desc: b.describe(), category: cat.clone() })
                    .chain(m.exit.iter().map({
                        let cat = format!("Mode: {}", m.name);
                        move |e| {
                            let (mods, key) = split_combo(e);
                            BindInfo { mods: mods.into(), key: key.into(), desc: "Leave the mode".into(), category: cat.clone() }
                        }
                    }))
            }))
            .collect()
    }

    /// True when the bundled Oxide shell is what runs (bar, launcher, wallpaper): its own settings pages apply.
    pub fn default_shell_active(&self) -> bool {
        self.shell.enabled && (!self.own.shell || self.shell.active == "oxide")
    }

    /// Older config files do not know the shell shortcuts: add them unless the key is taken.
    pub fn add_missing_shell_binds(&mut self) {
        for d in Config::default().binds.into_iter().filter(|b| matches!(&b.action, Action::SendKey(_)) || (matches!(&b.action, Action::Exec(c) if c.contains("active-shell") || c.starts_with("oxide-ctl ipc ") || c.starts_with("oxide-ctl phone")) || matches!(&b.action, Action::ToggleOverview | Action::ShowShortcuts | Action::CycleAppWindows(_)))) {
            let taken = self.binds.iter().any(|b| b.mods.eq_ignore_ascii_case(&d.mods) && b.key.eq_ignore_ascii_case(&d.key));
            let has_action = self.binds.iter().any(|b| b.action == d.action);
            if !taken && !has_action {
                self.binds.push(d);
            }
        }
    }

    /// The first Print shortcut emptied the clipboard when the selection was cancelled: configs that still have it as it was
    /// shipped get the current one.
    fn fix_old_area_shot(&mut self) {
        for b in self.binds.iter_mut() {
            if matches!(&b.action, Action::Exec(cmd) if cmd.trim() == OLD_AREA_SHOT) {
                b.action = Action::Exec(AREA_SHOT.into());
            }
        }
    }

    pub fn save(&self) -> Result<(), Error> {
        if std::env::var_os("OXIDE_SAFE").is_some() {
            return Ok(());
        }
        let p = Self::path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(Error::Io)?;
        }
        // a name of its own: the compositor, Settings and the assistant may all write at the same moment
        let tmp = p.with_extension(format!("toml.{}.tmp", std::process::id()));
        std::fs::write(&tmp, self.to_toml()?).map_err(Error::Io)?;
        std::fs::rename(&tmp, &p).map_err(Error::Io)
    }

    /// When the file on disk was last written.
    pub fn disk_stamp() -> Option<std::time::SystemTime> {
        std::fs::metadata(Self::path()).and_then(|m| m.modified()).ok()
    }

    /// Bring two edits of the same settings together: what `ours` changed since `base` is kept, everything else is `theirs`
    /// (the file as somebody else wrote it meanwhile). Lists (binds, rules...) count as one value.
    pub fn merge3(base: &Config, ours: &Config, theirs: &Config) -> Config {
        fn merge(b: &serde_json::Value, o: &serde_json::Value, t: &serde_json::Value) -> serde_json::Value {
            use serde_json::Value::Object;
            if o == b {
                return t.clone();
            }
            if t == b || t == o {
                return o.clone();
            }
            match (b, o, t) {
                (Object(bm), Object(om), Object(tm)) => {
                    let mut out = tm.clone();
                    for (k, ov) in om {
                        let bv = bm.get(k).cloned().unwrap_or(serde_json::Value::Null);
                        let tv = tm.get(k).cloned().unwrap_or(serde_json::Value::Null);
                        out.insert(k.clone(), merge(&bv, ov, &tv));
                    }
                    Object(out)
                }
                _ => o.clone(),
            }
        }
        let j = |c: &Config| serde_json::to_value(c).unwrap_or(serde_json::Value::Null);
        serde_json::from_value(merge(&j(base), &j(ours), &j(theirs))).unwrap_or_else(|_| ours.clone())
    }
}

/// Parse "#rrggbb" or "#rrggbbaa" into RGBA floats.
pub fn parse_color(s: &str) -> Option<[f32; 4]> {
    let s = s.trim();
    let h = s.strip_prefix('#').or_else(|| s.strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')))?;
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|b| b as f32 / 255.0);
    match h.len() {
        6 => Some([v(0)?, v(2)?, v(4)?, 1.0]),
        8 => Some([v(0)?, v(2)?, v(4)?, v(6)?]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessibility_defaults_and_parse() {
        let d = Config::default().accessibility;
        assert!(!d.sticky_keys && d.slow_keys_ms == 0 && d.bounce_keys_ms == 0 && d.middle_click_paste);
        assert!(!d.filters_keys());
        // a file without the section, and one with only some keys
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c.accessibility, AccessibilityCfg::default());
        let c: Config = toml::from_str("[accessibility]\nsticky_keys = true\nslow_keys_ms = 300\n").unwrap();
        assert!(c.accessibility.sticky_keys && c.accessibility.middle_click_paste);
        assert_eq!(c.accessibility.zoom_step, 0.5);
        assert_eq!((c.accessibility.slow_keys_ms, c.accessibility.bounce_keys_ms), (300, 0));
        assert!(c.accessibility.filters_keys());
        // round trip
        let mut c = Config::default();
        c.accessibility = AccessibilityCfg { sticky_keys: true, slow_keys_ms: 0, bounce_keys_ms: 250, middle_click_paste: false, zoom_step: 1.0 };
        let back: Config = toml::from_str(&toml::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.accessibility, c.accessibility);
    }

    #[test]
    fn merge_keeps_both_edits() {
        let base = Config::default();
        let mut ours = base.clone();
        ours.general.gaps_in = 17;
        let mut theirs = base.clone();
        theirs.power.profile = "eco".into();
        let m = Config::merge3(&base, &ours, &theirs);
        assert_eq!(m.general.gaps_in, 17);
        assert_eq!(m.power.profile, "eco");
        // the same field edited on both sides: ours wins
        theirs.general.gaps_in = 3;
        assert_eq!(Config::merge3(&base, &ours, &theirs).general.gaps_in, 17);
    }
    #[test]
    fn update_sources_are_checked() {
        for ok in ["https://github.com/veelvoer/oxide", "ssh://git@github.com/o/r.git", "git@github.com:o/r.git", "https://git.example.org:8443/a/b"] {
            assert!(UpdateCfg::repo_ok(ok), "{ok}");
        }
        for bad in ["--upload-pack=evil", "ext::sh -c evil", "file:///tmp/x", "/tmp/repo", "http://example.com/r", "fd::3", "https://", "git@-oProxy:x", "git@host:-x", "https://a b/c", "https://h/x\n", "host:path"] {
            assert!(!UpdateCfg::repo_ok(bad), "{bad}");
        }
        for ok in ["main", "release/1.2", "v0.40-fixes"] {
            assert!(UpdateCfg::branch_ok(ok), "{ok}");
        }
        for bad in ["-main", "--upload-pack=x", "a..b", "a b", "a/", "/a", "x.lock", ".hidden", "a//b", "a/.b", "a~1", "a^", "a:b", ""] {
            assert!(!UpdateCfg::branch_ok(bad), "{bad}");
        }
        let mut u = UpdateCfg::default();
        assert_eq!(u.signing_fpr(), None);
        u.signing_key = "abcd 1234 ABCD 1234 abcd  1234 ABCD 1234 abcd 1234".into();
        assert_eq!(u.signing_fpr().unwrap(), "ABCD1234ABCD1234ABCD1234ABCD1234ABCD1234");
        u.signing_key = "ABCD1234ABCD1234".into();
        assert_eq!(u.signing_fpr().unwrap(), "", "a short key id is not enough");
        u.signing_key = "not a key".into();
        assert_eq!(u.signing_fpr().unwrap(), "");
    }

    #[test]
    fn roundtrip() {
        let c = Config::default();
        let s = c.to_toml().unwrap();
        assert_eq!(Config::from_toml(&s).unwrap(), c);
    }
    #[test]
    fn partial_file_uses_defaults() {
        let c = Config::from_toml("[general]\ngaps_in = 1\n").unwrap();
        assert_eq!(c.general.gaps_in, 1);
        assert_eq!(c.general.gaps_out, General::default().gaps_out);
        assert!(!c.binds.is_empty());
    }
    #[test]
    fn colors() {
        assert_eq!(parse_color("#ff0000"), Some([1.0, 0.0, 0.0, 1.0]));
        assert!(parse_color("red").is_none());
    }
}

/// Where the installer puts the shells that ship with Oxide: `~/.local/share/oxide/shells`.
pub fn bundled_shells_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("oxide/shells")
}

/// Where the shipped copy of shell `name` lives: the user's data dir (a user install), else the system's
/// (/usr/local/share, /usr/share: what a distro package or `make install` provides).
pub fn bundled_shell_path(name: &str) -> Option<PathBuf> {
    [bundled_shells_dir(), "/usr/local/share/oxide/shells".into(), "/usr/share/oxide/shells".into()]
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| p.join("shell.qml").is_file())
}

/// Fingerprint of a shell folder (file names and contents).
fn dir_stamp(dir: &std::path::Path) -> u64 {
    fn walk(dir: &std::path::Path, base: &std::path::Path, files: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, base, files);
            } else if p.file_name().is_some_and(|n| n != ".managed") {
                files.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    let mut h: u64 = 0xcbf29ce484222325;
    let mut eat = |b: &[u8]| {
        for x in b {
            h ^= *x as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    for f in files {
        eat(f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().as_bytes());
        eat(&std::fs::read(&f).unwrap_or_default());
    }
    h
}

/// Copy a shell that ships with Oxide into the user's shells folder. A copy made by Oxide (it carries a
/// `.managed` stamp) is refreshed when the shipped version changes; the old one is kept in `~/.config/oxide/shell-backups`.
/// A folder without the stamp is the user's own and is never touched, except the default shell
/// named "oxide", which predates the stamp (it is refreshed once, with a backup, and stamped).
pub fn ensure_bundled_shell(name: &str) {
    let dest = shells_dir().join(name);
    let Some(src) = bundled_shell_path(name) else { return };
    let stamp = dir_stamp(&src).to_string();
    let installed = dest.join("shell.qml").is_file();
    if installed {
        let marker = std::fs::read_to_string(dest.join(".managed")).ok();
        let legacy = marker.is_none() && name == "oxide";
        let stale = marker.as_deref().map(str::trim) != Some(stamp.as_str());
        if !(legacy || (marker.is_some() && stale)) {
            return;
        }
        let bak = Config::path().with_file_name("shell-backups").join(name);
        let _ = std::fs::create_dir_all(bak.parent().unwrap_or(&dest));
        let _ = std::fs::remove_dir_all(&bak);
        let _ = std::fs::rename(&dest, &bak);
    }
    let _ = std::fs::create_dir_all(shells_dir());
    let _ = std::process::Command::new("cp").arg("-a").arg(&src).arg(&dest).status();
    let _ = std::fs::write(dest.join(".managed"), stamp);
}

#[cfg(test)]
mod round_trip_tests {
    use super::*;

    #[test]
    fn the_default_config_survives_a_write_and_a_read() {
        let c = Config::default();
        let back = Config::from_toml(&c.to_toml().unwrap()).unwrap();
        assert_eq!(c, back);
    }

    #[test]
    fn newer_settings_have_sane_defaults_and_old_files_still_load() {
        // a file from before floating, scrolling, sticky rules and tagged updates: nothing in it may be an error
        let old = "[general]\nlayout = \"dwindle\"\n[[rule]]\napp_id = \"x\"\n";
        let c = Config::from_toml(old).unwrap();
        assert!(!c.general.floating_mode);
        assert!(c.update.tagged_only);
        assert_eq!(c.floating.open, "maximized");
        assert_eq!(c.rules[0].sticky, None);
    }

    #[test]
    fn broken_and_newer_files_are_kept() {
        let d = std::env::temp_dir().join(format!("oxide-cfg-safety-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("oxide")).unwrap();
        let old = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", &d);
        let f = d.join("oxide/oxide.toml");
        std::fs::write(&f, "[general\ngaps_in = ").unwrap();
        assert!(Config::load_for_edit().is_err());
        let copies = std::fs::read_dir(d.join("oxide")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("oxide.toml.broken-")).count();
        assert_eq!(copies, 1);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "[general\ngaps_in = ");
        std::fs::write(&f, format!("config_version = {}\nfuture_key = 1\n", CONFIG_VERSION + 1)).unwrap();
        let c = Config::load_for_edit().unwrap();
        assert_eq!(c.config_version, CONFIG_VERSION + 1);
        assert!(std::fs::read_to_string(d.join(format!("oxide/oxide.toml.bak-v{}", CONFIG_VERSION + 1))).unwrap().contains("future_key"));
        match old {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn scrolling_and_pin_are_written_by_name() {
        let mut c = Config::default();
        c.general.layout = LayoutKind::Scrolling;
        c.binds.push(Bind::new("SUPER", "z", Action::TogglePin));
        let t = c.to_toml().unwrap();
        assert!(t.contains("scrolling"));
        assert!(t.contains("toggle_pin"));
        assert_eq!(Config::from_toml(&t).unwrap().general.layout, LayoutKind::Scrolling);
    }

    #[test]
    fn tab_group_actions_have_default_keys_and_round_trip() {
        let c = Config::default();
        let key = |a: Action| c.binds.iter().find(|b| b.action == a).map(|b| format!("{}+{}", b.mods, b.key));
        assert_eq!(key(Action::ToggleGroup).as_deref(), Some("SUPER+g"));
        assert_eq!(key(Action::LeaveGroup).as_deref(), Some("SUPER+SHIFT+g"));
        assert_eq!(key(Action::GroupNext).as_deref(), Some("SUPER+bracketright"));
        assert_eq!(key(Action::GroupPrev).as_deref(), Some("SUPER+bracketleft"));
        assert_eq!(key(Action::MoveIntoGroup(Dir::Left)).as_deref(), Some("SUPER+ALT+j"));
        for a in [Action::ToggleGroup, Action::MoveIntoGroup(Dir::Up), Action::GroupNext, Action::GroupPrev, Action::LeaveGroup] {
            assert_eq!(a.category(), "Windows");
        }
        let mut c = Config::default();
        c.binds = vec![Bind::new("SUPER", "x", Action::MoveIntoGroup(Dir::Right)), Bind::new("SUPER", "y", Action::GroupPrev)];
        let t = c.to_toml().unwrap();
        assert!(t.contains("move_into_group") && t.contains("group_prev"));
        assert_eq!(Config::from_toml(&t).unwrap().binds, c.binds);
    }

    #[test]
    fn zoom_actions_have_free_default_keys_and_round_trip() {
        let c = Config::default();
        let key = |a: Action| c.binds.iter().find(|b| b.action == a).map(|b| format!("{}+{}", b.mods, b.key));
        assert_eq!(key(Action::ZoomIn).as_deref(), Some("SUPER+ALT+equal"));
        assert_eq!(key(Action::ZoomOut).as_deref(), Some("SUPER+ALT+minus"));
        assert_eq!(key(Action::ZoomReset).as_deref(), Some("SUPER+0"));
        // no other default bind uses those keys
        for k in ["SUPER+ALT+equal", "SUPER+ALT+minus", "SUPER+0"] {
            assert_eq!(c.binds.iter().filter(|b| format!("{}+{}", b.mods, b.key) == k).count(), 1, "{k}");
        }
        let mut c = Config::default();
        c.binds = vec![Bind::new("SUPER", "x", Action::ZoomIn), Bind::new("SUPER", "y", Action::ZoomOut), Bind::new("SUPER", "z", Action::ZoomReset)];
        let t = c.to_toml().unwrap();
        assert!(t.contains("zoom_in") && t.contains("zoom_out") && t.contains("zoom_reset"));
        assert_eq!(Config::from_toml(&t).unwrap().binds, c.binds);
    }

    #[test]
    fn every_default_bind_is_described() {
        let c = Config::default();
        for b in &c.binds {
            assert!(b.desc.as_deref().is_some_and(|d| !d.trim().is_empty()), "{}+{} has no description", b.mods, b.key);
        }
        assert!(c.binds.iter().any(|b| b.action == Action::ShowShortcuts && b.key == "slash"));
        // a key is bound only once
        for (i, b) in c.binds.iter().enumerate() {
            assert!(!c.binds[..i].iter().any(|o| o.mods == b.mods && o.key == b.key), "{}+{} bound twice", b.mods, b.key);
        }
        let list = c.bind_list();
        assert_eq!(list.len(), c.binds.len());
        assert!(list.iter().all(|b| ["Windows", "Workspaces", "Apps", "System", "Typing"].contains(&b.category.as_str())));
    }

    #[test]
    fn switcher_scope_defaults_to_all_and_loads_from_old_files() {
        let c = Config::from_toml("[general]\ngaps_in = 4\n").unwrap();
        assert_eq!(c.general.switcher_scope, "all");
        let c = Config::from_toml("[general]\nswitcher_scope = \"app\"\n").unwrap();
        assert_eq!(c.general.switcher_scope, "app");
        let a = Action::FocusWindow(42);
        assert_eq!(serde_json::to_string(&a).unwrap(), r#"{"type":"focus_window","arg":42}"#);
        assert!(Config::default().binds.iter().any(|b| b.key == "grave" && b.action == Action::CycleAppWindows(1)));
    }

    #[test]
    fn one_action_or_several_round_trip() {
        // the old form (one action, as a sub-table or inline) loads unchanged and is written back as one action
        let old = "[[bind]]\nmods = \"SUPER\"\nkey = \"b\"\n[bind.action]\ntype = \"exec\"\narg = \"firefox\"\n\n[[bind]]\nmods = \"SUPER\"\nkey = \"x\"\naction = { type = \"close\" }\n";
        let c = Config::from_toml(old).unwrap();
        assert_eq!(c.binds[0].action, Action::Exec("firefox".into()));
        assert_eq!(c.binds[1].action, Action::Close);
        let t = c.to_toml().unwrap();
        let back = Config::from_toml(&t).unwrap();
        assert_eq!(back.binds, c.binds);
        assert!(!t.contains("chain"), "{t}");
        // a list of one is the same as one
        let one = Config::from_toml("[[bind]]\nmods = \"SUPER\"\nkey = \"b\"\naction = [{ type = \"close\" }]\n").unwrap();
        assert_eq!(one.binds[0].action, Action::Close);
        // several: kept in order, written back as a list
        let new = "[[bind]]\nmods = \"SUPER\"\nkey = \"g\"\naction = [{ type = \"workspace\", arg = 2 }, { type = \"exec\", arg = \"firefox\" }]\n";
        let c = Config::from_toml(new).unwrap();
        assert_eq!(c.binds[0].action, Action::Chain(vec![Action::Workspace(2), Action::Exec("firefox".into())]));
        let t = c.to_toml().unwrap();
        assert_eq!(Config::from_toml(&t).unwrap().binds, c.binds, "{t}");
        assert_eq!(c.binds[0].describe(), "Go to workspace 2, then Run firefox");
        // the default config writes no [[mode]] and reads back the same
        let d = Config::default();
        let t = d.to_toml().unwrap();
        assert!(!t.contains("[[mode"));
        assert_eq!(Config::from_toml(&t).unwrap(), d);
    }

    #[test]
    fn binding_modes_load_and_round_trip() {
        let t = "[[bind]]\nmods = \"SUPER\"\nkey = \"r\"\naction = { type = \"enter_mode\", arg = \"resize\" }\n\n[[mode]]\nname = \"resize\"\n\n[[mode.binds]]\nmods = \"\"\nkey = \"Left\"\naction = { type = \"shrink_master\" }\n\n[[mode.binds]]\nmods = \"\"\nkey = \"Right\"\naction = { type = \"grow_master\" }\n\n[[mode]]\nname = \"apps\"\nexit = [\"Escape\", \"SUPER+a\"]\n\n[[mode.binds]]\nmods = \"\"\nkey = \"f\"\naction = [{ type = \"exec\", arg = \"firefox\" }, { type = \"exit_mode\" }]\n";
        let c = Config::from_toml(t).unwrap();
        assert_eq!(c.binds[0].action, Action::EnterMode("resize".into()));
        assert_eq!(c.modes.len(), 2);
        assert_eq!(c.modes[0].exit, vec!["Escape".to_string()]);
        assert_eq!(c.modes[0].binds.len(), 2);
        assert_eq!(c.modes[1].exit, vec!["Escape".to_string(), "SUPER+a".to_string()]);
        assert_eq!(c.modes[1].binds[0].action, Action::Chain(vec![Action::Exec("firefox".into()), Action::ExitMode]));
        let back = Config::from_toml(&c.to_toml().unwrap()).unwrap();
        assert_eq!(back.modes, c.modes);
        let list = c.bind_list();
        assert!(list.iter().any(|b| b.category == "Mode: resize" && b.key == "Left"));
        assert!(list.iter().any(|b| b.category == "Mode: apps" && b.mods == "SUPER" && b.key == "a" && b.desc == "Leave the mode"));
        assert_eq!(split_combo("Escape"), ("", "Escape"));
        assert_eq!(split_combo("SUPER+SHIFT+r"), ("SUPER+SHIFT", "r"));
        assert_eq!(split_combo("+"), ("", "+"));
    }

    #[test]
    fn a_bind_without_desc_is_described_from_its_action() {
        let t = "[[bind]]\nmods = \"SUPER\"\nkey = \"F1\"\naction = { type = \"workspace\", arg = 4 }\n";
        let c = Config::from_toml(t).unwrap();
        assert_eq!(c.binds[0].desc, None);
        assert_eq!(c.bind_list()[0].desc, "Go to workspace 4");
        // no `desc = ...` line is written for it
        assert!(!c.to_toml().unwrap().contains("desc"));
        let mut c2 = c.clone();
        c2.binds[0].desc = Some("My workspace".into());
        let back = Config::from_toml(&c2.to_toml().unwrap()).unwrap();
        assert_eq!(back.binds[0].describe(), "My workspace");
    }

    /// Runs the shipped command with stand-ins for slurp, grim and wl-copy: only a finished picture reaches the clipboard.
    #[test]
    fn a_cancelled_area_screenshot_leaves_the_clipboard_alone() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("oxide-shot-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let clip = d.join("clip");
        let tool = |name: &str, body: &str| {
            std::fs::write(d.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(d.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let run = || {
            std::fs::write(&clip, "before").unwrap();
            let path = format!("{}:/usr/bin:/bin", d.display());
            std::process::Command::new("/bin/sh").args(["-c", AREA_SHOT]).env("PATH", path).env("TMPDIR", &d).status().unwrap();
            std::fs::read_to_string(&clip).unwrap()
        };
        tool("wl-copy", &format!("cat > {}", clip.display()));
        tool("grim", "[ \"$2\" = \"1,2 3x4\" ] && echo picture > \"$3\"");
        tool("slurp", "echo '1,2 3x4'");
        assert_eq!(run(), "picture\n");
        tool("slurp", "exit 1");
        assert_eq!(run(), "before");
        tool("slurp", "echo '1,2 3x4'");
        tool("grim", "exit 1");
        assert_eq!(run(), "before");
        // no picture is left behind
        assert!(std::fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with("tmp.")));
        std::fs::remove_dir_all(&d).unwrap();
        // an existing config with the old command gets the new one, a changed command stays
        let mut c = Config::default();
        c.binds[0].action = Action::Exec(OLD_AREA_SHOT.into());
        c.binds[1].action = Action::Exec("grim - | wl-copy".into());
        c.fix_old_area_shot();
        assert_eq!(c.binds[0].action, Action::Exec(AREA_SHOT.into()));
        assert_eq!(c.binds[1].action, Action::Exec("grim - | wl-copy".into()));
    }
}
