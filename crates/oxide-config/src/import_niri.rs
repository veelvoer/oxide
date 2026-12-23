//! Best-effort import of a niri `config.kdl` into an Oxide [`Config`].
//!
//! Comes with a small, forgiving KDL reader (nodes, strings, raw strings, numbers, booleans, properties, children,
//! `//` `/* */` and `/-` comments). Reads binds, layout (gaps, borders, column width), spawn-at-startup, window rules,
//! input, outputs, environment, cursor and animations; everything else is listed as skipped.
use crate::import_common::{all_mods_known, empty_config, hex_color, mods, plain_pattern, shell_join, Imported};
use crate::{Action, Bind, Config, Dir, LayoutKind, Monitor, WindowRule};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Val {
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
}

impl Val {
    fn text(&self) -> String {
        match self {
            Val::Str(s) => s.clone(),
            Val::Num(n) => n.to_string(),
            Val::Bool(b) => b.to_string(),
            Val::Null => "null".into(),
        }
    }
    fn num(&self) -> Option<f64> {
        match self {
            Val::Num(n) => Some(*n),
            Val::Str(s) => s.parse().ok(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Node {
    pub name: String,
    pub args: Vec<Val>,
    pub props: Vec<(String, Val)>,
    pub children: Vec<Node>,
}

impl Node {
    fn arg(&self, i: usize) -> Option<&Val> {
        self.args.get(i)
    }
    fn prop(&self, k: &str) -> Option<&Val> {
        self.props.iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    /// `flag` or `flag true` / `flag #true` is on; `flag false` is off.
    fn on(&self) -> bool {
        !matches!(self.arg(0), Some(Val::Bool(false)))
    }
    /// The node as one line, for the skipped list.
    fn summary(&self) -> String {
        let mut s = self.name.clone();
        for a in &self.args {
            match a {
                Val::Str(t) => s.push_str(&format!(" \"{t}\"")),
                v => s.push_str(&format!(" {}", v.text())),
            }
        }
        for (k, v) in &self.props {
            s.push_str(&format!(" {k}={}", v.text()));
        }
        if !self.children.is_empty() {
            s.push_str(" { ... }");
        }
        s
    }
}

/// A forgiving KDL reader: what it cannot read it steps over, it never fails.
struct Kdl<'a> {
    s: &'a [u8],
    src: &'a str,
    i: usize,
}

impl<'a> Kdl<'a> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn at(&self, p: &str) -> bool {
        self.src[self.i..].starts_with(p)
    }
    /// Skip spaces, comments and `\` line continuations; stops at a newline when `newlines` is false.
    fn ws(&mut self, newlines: bool) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r') => self.i += 1,
                Some(b'\n') if newlines => self.i += 1,
                Some(b'\\') => {
                    // line continuation
                    self.i += 1;
                    while self.peek().is_some_and(|c| c != b'\n') {
                        self.i += 1;
                    }
                    self.i += 1;
                }
                Some(b'/') if self.at("//") => {
                    while self.peek().is_some_and(|c| c != b'\n') {
                        self.i += 1;
                    }
                }
                Some(b'/') if self.at("/*") => {
                    let mut depth = 0;
                    while self.i < self.s.len() {
                        if self.at("/*") {
                            depth += 1;
                            self.i += 2;
                        } else if self.at("*/") {
                            depth -= 1;
                            self.i += 2;
                            if depth == 0 {
                                break;
                            }
                        } else {
                            self.i += 1;
                        }
                    }
                }
                _ => return,
            }
        }
    }

    fn string(&mut self) -> String {
        // at the opening quote
        self.i += 1;
        let mut out = String::new();
        while let Some(c) = self.src[self.i..].chars().next() {
            self.i += c.len_utf8();
            match c {
                '"' => break,
                '\\' => {
                    let Some(e) = self.src[self.i..].chars().next() else { break };
                    self.i += e.len_utf8();
                    match e {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        c if c.is_whitespace() => {
                            while self.peek().is_some_and(|c| (c as char).is_whitespace()) {
                                self.i += 1;
                            }
                        }
                        other => {
                            out.push('\\');
                            out.push(other);
                        }
                    }
                }
                c => out.push(c),
            }
        }
        out
    }

    /// `r"..."`, `r#"..."#` (KDL 1) or `#"..."#` (KDL 2); at the `r` or `#`.
    fn raw_string(&mut self) -> String {
        if self.peek() == Some(b'r') {
            self.i += 1;
        }
        let hashes = self.src[self.i..].bytes().take_while(|b| *b == b'#').count();
        self.i += hashes + 1; // hashes and the quote
        let end = format!("\"{}", "#".repeat(hashes));
        match self.src[self.i..].find(&end) {
            Some(n) => {
                let s = self.src[self.i..self.i + n].to_string();
                self.i += n + end.len();
                s
            }
            None => {
                let s = self.src[self.i..].to_string();
                self.i = self.s.len();
                s
            }
        }
    }

    fn bare(&mut self) -> String {
        let start = self.i;
        while let Some(c) = self.src[self.i..].chars().next() {
            if c.is_whitespace() || "(){};[]=\"\\".contains(c) || (c == '/' && (self.at("//") || self.at("/*"))) {
                break;
            }
            self.i += c.len_utf8();
        }
        self.src[start..self.i].to_string()
    }

    /// A value or a name: a string, a raw string, or a bare word.
    fn word(&mut self) -> (String, bool) {
        // skip a `(type)` annotation
        if self.peek() == Some(b'(') {
            while self.peek().is_some_and(|c| c != b')') {
                self.i += 1;
            }
            self.i += 1;
        }
        if self.peek() == Some(b'"') {
            (self.string(), true)
        } else if self.at("r\"") || self.at("r#") || self.at("#\"") || self.at("##") {
            (self.raw_string(), true)
        } else {
            (self.bare(), false)
        }
    }

    fn value(word: String, quoted: bool) -> Val {
        if quoted {
            return Val::Str(word);
        }
        match word.as_str() {
            "true" | "#true" => Val::Bool(true),
            "false" | "#false" => Val::Bool(false),
            "null" | "#null" => Val::Null,
            w => w.replace('_', "").parse().map(Val::Num).unwrap_or_else(|_| Val::Str(word)),
        }
    }

    /// Nodes until `}` or the end.
    fn nodes(&mut self) -> Vec<Node> {
        let mut out = vec![];
        loop {
            self.ws(true);
            match self.peek() {
                None => return out,
                Some(b'}') => {
                    self.i += 1;
                    return out;
                }
                Some(b';') => {
                    self.i += 1;
                    continue;
                }
                _ => {}
            }
            let slashdash = self.at("/-");
            if slashdash {
                self.i += 2;
                self.ws(true);
            }
            let before = self.i;
            let node = self.node();
            if self.i == before {
                self.i += 1; // never loop on something unreadable
            }
            if !slashdash {
                out.push(node);
            }
        }
    }

    fn node(&mut self) -> Node {
        let (name, _) = self.word();
        let mut node = Node { name, ..Default::default() };
        loop {
            self.ws(false);
            match self.peek() {
                None | Some(b'\n') | Some(b';') => {
                    if self.peek().is_some() {
                        self.i += 1;
                    }
                    return node;
                }
                Some(b'}') => return node,
                Some(b'{') => {
                    self.i += 1;
                    node.children = self.nodes();
                    return node;
                }
                _ => {}
            }
            let slashdash = self.at("/-");
            if slashdash {
                self.i += 2;
                self.ws(false);
                if self.peek() == Some(b'{') {
                    self.i += 1;
                    self.nodes();
                    continue;
                }
            }
            let before = self.i;
            let (w, quoted) = self.word();
            if self.i == before {
                self.i += 1;
                continue;
            }
            if !quoted && self.peek() == Some(b'=') {
                self.i += 1;
                let (v, q) = self.word();
                if !slashdash {
                    node.props.push((w, Self::value(v, q)));
                }
            } else if !slashdash {
                node.args.push(Self::value(w, quoted));
            }
        }
    }
}

/// Parse KDL into its top-level nodes.
pub(crate) fn parse_kdl(src: &str) -> Vec<Node> {
    let mut p = Kdl { s: src.as_bytes(), src, i: 0 };
    let mut all = vec![];
    while p.i < p.s.len() {
        all.extend(p.nodes()); // a stray `}` ends `nodes` early: carry on after it
    }
    all
}

fn int(n: &Node) -> Option<i32> {
    n.arg(0)?.num().map(|v| v.round() as i32)
}

fn args_text(n: &Node) -> Vec<String> {
    n.args.iter().map(Val::text).collect()
}

/// The action inside a bind block (`spawn "kitty";`, `close-window;`).
fn action(n: &Node) -> Option<Action> {
    let num = || n.arg(0).and_then(Val::num).map(|v| v as u32);
    let side = |s: &str| -> Option<Dir> {
        match s {
            "left" => Some(Dir::Left),
            "right" => Some(Dir::Right),
            "up" => Some(Dir::Up),
            "down" => Some(Dir::Down),
            _ => None,
        }
    };
    let name = n.name.as_str();
    Some(match name {
        "spawn" if !n.args.is_empty() => Action::Exec(shell_join(&args_text(n))),
        "spawn-sh" => Action::Exec(n.arg(0)?.text()),
        "close-window" => Action::Close,
        "toggle-window-floating" => Action::ToggleFloating,
        "fullscreen-window" => Action::ToggleFullscreen,
        "toggle-overview" | "open-overview" => Action::ToggleOverview,
        "quit" => Action::Quit,
        "focus-workspace" => Action::Workspace(num()?),
        "focus-workspace-down" => Action::WorkspaceRel(1),
        "focus-workspace-up" => Action::WorkspaceRel(-1),
        "move-column-to-workspace" | "move-window-to-workspace" => Action::MoveToWorkspace(num()?),
        "move-column-to-workspace-down" | "move-window-to-workspace-down" => Action::MoveToWorkspaceRel(1),
        "move-column-to-workspace-up" | "move-window-to-workspace-up" => Action::MoveToWorkspaceRel(-1),
        "switch-preset-column-width" | "switch-layout" => return None,
        _ => {
            for (prefix, make) in [
                ("focus-monitor-", Action::FocusMonitor as fn(Dir) -> Action),
                ("move-column-to-monitor-", Action::MoveToMonitor),
                ("move-window-to-monitor-", Action::MoveToMonitor),
                ("focus-column-", Action::FocusDir),
                ("focus-window-", Action::FocusDir),
                ("focus-window-or-workspace-", Action::FocusDir),
                ("move-column-", Action::MoveDir),
                ("move-window-", Action::MoveDir),
            ] {
                if let Some(d) = name.strip_prefix(prefix).and_then(side) {
                    return Some(make(d));
                }
            }
            return None;
        }
    })
}

fn bind(cfg: &mut Config, n: &Node) -> bool {
    let parts: Vec<&str> = n.name.split('+').collect();
    let Some((key, mod_parts)) = parts.split_last() else { return false };
    let key_lc = key.to_ascii_lowercase();
    if key.is_empty() || !all_mods_known(mod_parts) || key_lc.starts_with("wheel") || key_lc.starts_with("touchpad") || key_lc.starts_with("mouse") {
        return false;
    }
    // one action per bind; niri allows only one
    match n.children.as_slice() {
        [a] => match action(a) {
            Some(action) => {
                cfg.binds.push(Bind { mods: mods(&mod_parts.join("+")), key: key.to_string(), action, desc: None });
                true
            }
            None => false,
        },
        _ => false,
    }
}

fn layout(cfg: &mut Config, n: &Node, skipped: &mut Vec<String>) {
    cfg.general.layout = LayoutKind::Scrolling;
    let mut border_set = false;
    for c in &n.children {
        let ok = match c.name.as_str() {
            "gaps" => int(c).map(|g| (cfg.general.gaps_in, cfg.general.gaps_out) = (g, g)).is_some(),
            "default-column-width" => c
                .child("proportion")
                .and_then(|p| p.arg(0)?.num())
                .map(|p| cfg.layout.scroll_width = p as f32)
                .is_some(),
            // niri draws either a border or a focus ring; Oxide has one border
            "border" | "focus-ring" => {
                let off = c.child("off").is_some();
                if off || (border_set && c.name == "focus-ring") {
                    true
                } else {
                    if let Some(w) = c.child("width").and_then(int) {
                        cfg.general.border_size = w;
                    }
                    if let Some(col) = c.child("active-color").and_then(|a| hex_color(&a.arg(0)?.text())) {
                        cfg.general.active_border = vec![col];
                    }
                    if let Some(col) = c.child("inactive-color").and_then(|a| hex_color(&a.arg(0)?.text())) {
                        cfg.general.inactive_border = col;
                    }
                    border_set = c.name == "border";
                    true
                }
            }
            _ => false,
        };
        if !ok {
            skipped.push(format!("layout {{ {} }}", c.summary()));
        }
    }
}

fn window_rule(n: &Node, skipped: &mut Vec<String>) -> Option<WindowRule> {
    let mut rule = WindowRule::default();
    let mut matched = false;
    let mut used = false;
    for c in &n.children {
        match c.name.as_str() {
            "match" if !matched => {
                rule.app_id = c.prop("app-id").map(|v| plain_pattern(&v.text()));
                rule.title = c.prop("title").map(|v| plain_pattern(&v.text()));
                matched = rule.app_id.is_some() || rule.title.is_some();
                if !matched {
                    return None;
                }
            }
            "match" => skipped.push(format!("window-rule: only the first match is used, not {}", c.summary())),
            "open-floating" => {
                rule.floating = Some(c.on());
                used = true;
            }
            "open-on-workspace" => match c.arg(0).and_then(Val::num) {
                Some(w) => {
                    rule.workspace = Some(w as u32);
                    used = true;
                }
                None => skipped.push(format!("window-rule {{ {} }} (named workspaces are not supported)", c.summary())),
            },
            "opacity" => {
                if let Some(o) = c.arg(0).and_then(Val::num) {
                    rule.opacity = Some(o as f32);
                    used = true;
                }
            }
            _ => skipped.push(format!("window-rule {{ {} }}", c.summary())),
        }
    }
    (matched && used).then_some(rule)
}

fn input(cfg: &mut Config, n: &Node, skipped: &mut Vec<String>) {
    for c in &n.children {
        let ok = match c.name.as_str() {
            "keyboard" => {
                for k in &c.children {
                    let ok = match k.name.as_str() {
                        "xkb" => {
                            for x in &k.children {
                                let v = x.arg(0).map(Val::text).unwrap_or_default();
                                match x.name.as_str() {
                                    "layout" => cfg.input.kb_layout = v,
                                    "variant" => cfg.input.kb_variant = v,
                                    "options" => cfg.input.kb_options = v,
                                    _ => skipped.push(format!("input keyboard xkb {{ {} }}", x.summary())),
                                }
                            }
                            true
                        }
                        "repeat-delay" => int(k).map(|v| cfg.input.repeat_delay = v).is_some(),
                        "repeat-rate" => int(k).map(|v| cfg.input.repeat_rate = v).is_some(),
                        _ => false,
                    };
                    if !ok {
                        skipped.push(format!("input keyboard {{ {} }}", k.summary()));
                    }
                }
                true
            }
            "touchpad" => {
                for t in &c.children {
                    match t.name.as_str() {
                        "tap" => cfg.input.tap_to_click = t.on(),
                        "natural-scroll" => cfg.input.natural_scroll = t.on(),
                        "dwt" => cfg.input.disable_while_typing = t.on(),
                        "accel-speed" => cfg.input.sensitivity = t.arg(0).and_then(Val::num).unwrap_or(0.0) as _,
                        _ => skipped.push(format!("input touchpad {{ {} }}", t.summary())),
                    }
                }
                true
            }
            "focus-follows-mouse" => {
                cfg.general.focus_follows_mouse = c.on();
                true
            }
            "warp-mouse-to-focus" => {
                cfg.general.cursor_follows_focus = c.on();
                true
            }
            _ => false,
        };
        if !ok {
            skipped.push(format!("input {{ {} }}", c.summary()));
        }
    }
}

fn output(n: &Node) -> Option<Monitor> {
    if n.child("off").is_some() {
        return None;
    }
    let name = n.arg(0)?.text();
    let mode = n.child("mode")?.arg(0)?.text();
    let (res, hz) = match mode.split_once('@') {
        Some((r, hz)) => (r.to_string(), hz.parse().ok()),
        None => (mode.clone(), None),
    };
    let (w, h) = res.split_once('x')?;
    let pos = n.child("position");
    Some(Monitor {
        name,
        width: w.parse().ok()?,
        height: h.parse().ok()?,
        refresh: hz,
        x: pos.and_then(|p| p.prop("x")?.num()).map(|v| v as i32),
        y: pos.and_then(|p| p.prop("y")?.num()).map(|v| v as i32),
        scale: n.child("scale").and_then(|s| s.arg(0)?.num()).unwrap_or(1.0),
        ..Default::default()
    })
}

pub fn import(text: &str) -> Imported {
    let mut cfg = empty_config();
    let mut skipped = vec![];
    // niri's own defaults where they differ from Oxide's
    cfg.general.focus_follows_mouse = false;
    for n in parse_kdl(text) {
        let ok = match n.name.as_str() {
            "binds" => {
                for b in &n.children {
                    if !bind(&mut cfg, b) {
                        skipped.push(format!("binds {{ {} {{ {} }} }}", b.name, b.children.iter().map(Node::summary).collect::<Vec<_>>().join("; ")));
                    }
                }
                true
            }
            "layout" => {
                layout(&mut cfg, &n, &mut skipped);
                true
            }
            "spawn-at-startup" if !n.args.is_empty() => {
                cfg.exec_once.push(shell_join(&args_text(&n)));
                true
            }
            "spawn-sh-at-startup" if !n.args.is_empty() => {
                cfg.exec_once.push(n.args[0].text());
                true
            }
            "window-rule" => match window_rule(&n, &mut skipped) {
                Some(r) => {
                    cfg.rules.push(r);
                    true
                }
                None => false,
            },
            "input" => {
                input(&mut cfg, &n, &mut skipped);
                true
            }
            "output" => output(&n).map(|m| cfg.monitors.push(m)).is_some(),
            "environment" => {
                for e in &n.children {
                    match e.arg(0) {
                        Some(Val::Null) | None => skipped.push(format!("environment {{ {} }}", e.summary())),
                        Some(v) => cfg.env.push((e.name.clone(), v.text())),
                    }
                }
                true
            }
            "cursor" => {
                for c in &n.children {
                    match c.name.as_str() {
                        "xcursor-theme" => cfg.general.cursor_theme = c.arg(0).map(Val::text).unwrap_or_default(),
                        "xcursor-size" => cfg.general.cursor_size = int(c).unwrap_or(24).max(1) as u32,
                        _ => skipped.push(format!("cursor {{ {} }}", c.summary())),
                    }
                }
                true
            }
            "animations" => {
                if n.child("off").is_some() {
                    cfg.animations.enabled = false;
                }
                n.children.iter().all(|c| c.name == "off")
            }
            _ => false,
        };
        if !ok {
            let note = match n.name.as_str() {
                "prefer-no-csd" => " (no Oxide setting)",
                "include" => " (included files are not read: import them separately)",
                _ => "",
            };
            skipped.push(format!("{}{note}", n.summary()));
        }
    }
    Imported { config: cfg, skipped }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIRI: &str = r##"
// niri config
input {
    keyboard {
        xkb {
            layout "us,be"
            options "grp:win_space_toggle"
        }
        repeat-delay 250
    }
    touchpad {
        tap
        natural-scroll
    }
    focus-follows-mouse max-scroll-amount="0%"
}

output "eDP-1" {
    mode "2560x1600@120.000"
    scale 1.5
    position x=0 y=0
}

layout {
    gaps 16
    center-focused-column "never"
    default-column-width { proportion 0.5; }
    focus-ring {
        width 4
        active-color "#7fc8ff"
        inactive-color "#505050"
    }
    border {
        off
    }
}

prefer-no-csd
spawn-at-startup "waybar"
spawn-at-startup "sh" "-c" "swaybg -i ~/wall.png"
spawn-sh-at-startup "mako & nm-applet"
screenshot-path "~/Pictures/Screenshots/%Y-%m-%d.png"

environment {
    QT_QPA_PLATFORM "wayland"
    DISPLAY null
}

/-window-rule {
    match app-id="disabled"
    open-floating true
}

window-rule {
    match app-id=r#"^org\.gnome\.Calculator$"#
    open-floating true
}

window-rule {
    match app-id="firefox$" title="^Picture-in-Picture$"
    open-on-workspace "3"
    geometry-corner-radius 12
}

window-rule {
    geometry-corner-radius 12
    clip-to-geometry true
}

binds {
    Mod+Shift+Slash { show-hotkey-overlay; }
    Mod+T hotkey-overlay-title="Open a Terminal" { spawn "alacritty"; }
    Mod+D { spawn "fuzzel"; }
    Super+Alt+L { spawn-sh "swaylock -f"; }
    XF86AudioRaiseVolume allow-when-locked=true { spawn "wpctl" "set-volume" "@DEFAULT_AUDIO_SINK@" "0.1+"; }
    Mod+Q { close-window; }
    Mod+Left  { focus-column-left; }
    Mod+J     { focus-window-down; }
    Mod+Ctrl+Right { move-column-right; }
    Mod+Shift+Left { focus-monitor-left; }
    Mod+1 { focus-workspace 1; }
    Mod+Ctrl+2 { move-column-to-workspace 2; }
    Mod+Page_Down { focus-workspace-down; }
    Mod+V { toggle-window-floating; }
    Mod+WheelScrollDown cooldown-ms=150 { focus-workspace-down; }
    Mod+R { switch-preset-column-width; }
    Mod+Shift+E { quit; }
}
"##;

    #[test]
    fn kdl_reader() {
        let n = parse_kdl("a 1 \"two\" k=#true { b; c r#\"x\"y\"#; }\n/- d\ne /* c */ 2.5 // end\n");
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].args, vec![Val::Num(1.0), Val::Str("two".into())]);
        assert_eq!(n[0].props, vec![("k".into(), Val::Bool(true))]);
        assert_eq!(n[0].children[1].args, vec![Val::Str("x\"y".into())]);
        assert_eq!(n[1].name, "e");
        assert_eq!(n[1].args, vec![Val::Num(2.5)]);
    }

    #[test]
    fn imports_niri() {
        let i = import(NIRI);
        let c = &i.config;
        let s = i.skipped.join("\n");
        assert_eq!((c.general.gaps_in, c.general.gaps_out), (16, 16));
        assert_eq!(c.general.layout, LayoutKind::Scrolling);
        assert_eq!(c.layout.scroll_width, 0.5);
        assert_eq!(c.general.border_size, 4);
        assert_eq!(c.general.active_border, vec!["#7fc8ff"]);
        assert_eq!(c.input.kb_layout, "us,be");
        assert_eq!(c.input.repeat_delay, 250);
        assert!(c.input.tap_to_click && c.input.natural_scroll);
        assert!(c.general.focus_follows_mouse);
        assert_eq!((c.monitors[0].width, c.monitors[0].refresh, c.monitors[0].scale), (2560, Some(120.0), 1.5));
        assert_eq!(c.exec_once, vec!["waybar", "sh -c 'swaybg -i ~/wall.png'", "mako & nm-applet"]);
        assert_eq!(c.env, vec![("QT_QPA_PLATFORM".to_string(), "wayland".to_string())]);

        assert_eq!(c.rules.len(), 2, "{s}");
        assert_eq!((c.rules[0].app_id.as_deref(), c.rules[0].floating), (Some("org.gnome.Calculator"), Some(true)));
        assert_eq!((c.rules[1].app_id.as_deref(), c.rules[1].title.as_deref(), c.rules[1].workspace), (Some("firefox"), Some("Picture-in-Picture"), Some(3)));

        let b = |key: &str| c.binds.iter().find(|b| b.key == key).map(|b| (b.mods.clone(), b.action.clone()));
        assert_eq!(b("T"), Some(("SUPER".into(), Action::Exec("alacritty".into()))));
        assert_eq!(b("L"), Some(("SUPER+ALT".into(), Action::Exec("swaylock -f".into()))));
        assert_eq!(b("XF86AudioRaiseVolume"), Some(("".into(), Action::Exec("wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.1+".into()))));
        assert_eq!(b("Q"), Some(("SUPER".into(), Action::Close)));
        assert_eq!(b("Left"), Some(("SUPER".into(), Action::FocusDir(Dir::Left))));
        assert_eq!(b("J"), Some(("SUPER".into(), Action::FocusDir(Dir::Down))));
        assert_eq!(b("Right"), Some(("SUPER+CTRL".into(), Action::MoveDir(Dir::Right))));
        assert_eq!(b("1"), Some(("SUPER".into(), Action::Workspace(1))));
        assert_eq!(b("2"), Some(("SUPER+CTRL".into(), Action::MoveToWorkspace(2))));
        assert_eq!(b("Page_Down"), Some(("SUPER".into(), Action::WorkspaceRel(1))));
        assert_eq!(b("E"), Some(("SUPER+SHIFT".into(), Action::Quit)));
        assert!(c.binds.iter().any(|b| b.action == Action::FocusMonitor(Dir::Left)));

        for want in [
            "prefer-no-csd (no Oxide setting)",
            "screenshot-path",
            "layout { center-focused-column \"never\" }",
            "binds { Mod+Shift+Slash { show-hotkey-overlay } }",
            "binds { Mod+WheelScrollDown",
            "binds { Mod+R { switch-preset-column-width } }",
            "window-rule { geometry-corner-radius 12 }",
            "environment { DISPLAY null }",
        ] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
        assert!(!s.contains("disabled"), "{s}");
    }
}
