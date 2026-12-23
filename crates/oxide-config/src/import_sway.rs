//! Best-effort import of a sway or i3 config (the same syntax) into an Oxide [`Config`].
//!
//! Reads `set $var`, `bindsym`, `exec` / `exec_always`, `gaps`, `default_border`, `floating_modifier`, `for_window`,
//! `assign`, `focus_follows_mouse`, `client.*` colors, `input` and `output`. Binding modes, bars and includes have no
//! Oxide equivalent and are listed as skipped.
use crate::import_common::{all_mods_known, boolean, dir, empty_config, hex_color, mods, plain_pattern, Imported};
use crate::{Action, Bind, Config, Monitor, MouseAction, MouseBind, MouseButton, WindowRule};

/// Split a line into words; `"quoted words"` stay together (quotes removed), `[criteria]` stays one word.
fn words(line: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut bracket = false;
    let mut has = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"') | (None, '\'') if !bracket => {
                quote = Some(c);
                has = true;
            }
            (None, '[') => {
                bracket = true;
                cur.push(c);
                has = true;
            }
            (None, ']') => {
                bracket = false;
                cur.push(c);
            }
            (None, c) if c.is_whitespace() && !bracket => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, c) => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

/// `s` without its first `n` words (the raw rest of the line, quotes untouched).
fn skip_words(s: &str, n: usize) -> &str {
    let mut s = s.trim_start();
    for _ in 0..n {
        s = s.find(char::is_whitespace).map_or("", |i| s[i..].trim_start());
    }
    s
}

/// The command of an `exec` (raw text after the word): flags dropped, one level of surrounding quotes removed.
fn exec_text(raw: &str) -> String {
    let mut r = raw.trim();
    while r.starts_with("--") {
        r = skip_words(r, 1);
    }
    let r = match r.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        Some(inner) if !inner.contains('"') => inner,
        _ => r,
    };
    r.to_string()
}

/// One sway/i3 command (the raw text after `bindsym KEYS`) as an Oxide action.
fn command(raw: &str) -> Option<Action> {
    let cmd = words(raw);
    let w: Vec<&str> = cmd.iter().map(String::as_str).collect();
    let rel = |s: &str| match s {
        "next" | "next_on_output" => Some(1),
        "prev" | "prev_on_output" => Some(-1),
        _ => None,
    };
    Some(match w.as_slice() {
        ["exec", ..] => {
            let joined = exec_text(skip_words(raw, 1));
            // `exec swaymsg exit` / `exec i3-msg exit` are how most configs quit
            if matches!(joined.as_str(), "swaymsg exit" | "i3-msg exit") {
                return Some(Action::Quit);
            }
            if joined.is_empty() {
                return None;
            }
            Action::Exec(joined)
        }
        ["kill"] => Action::Close,
        ["exit"] => Action::Quit,
        ["reload"] | ["restart"] => Action::ReloadConfig,
        ["focus", "output", d] => Action::FocusMonitor(dir(d)?),
        ["focus", "urgent"] => Action::FocusUrgent,
        ["focus", d] => Action::FocusDir(dir(d)?),
        ["move", "scratchpad"] => Action::MoveToSpecial,
        ["scratchpad", "show"] => Action::ToggleSpecial,
        ["move", "container" | "window", "to", "output", d] | ["move", "to", "output", d] => Action::MoveToMonitor(dir(d)?),
        ["move", "container" | "window", "to", "workspace", rest @ ..] | ["move", "to", "workspace", rest @ ..] => match rest {
            [r] if rel(r).is_some() => Action::MoveToWorkspaceRel(rel(r)?),
            ["number", n] | [n] => Action::MoveToWorkspace(n.parse().ok()?),
            _ => return None,
        },
        ["move", d] => Action::MoveDir(dir(d)?),
        ["workspace", "back_and_forth"] => return None,
        ["workspace", r] if rel(r).is_some() => Action::WorkspaceRel(rel(r)?),
        ["workspace", "number", n] | ["workspace", n] => Action::Workspace(n.parse().ok()?),
        ["floating", "toggle"] => Action::ToggleFloating,
        ["fullscreen"] | ["fullscreen", "toggle"] => Action::ToggleFullscreen,
        ["sticky", "toggle"] => Action::TogglePin,
        ["layout", "toggle", ..] => Action::CycleLayout,
        _ => return None,
    })
}

/// `[app_id="foo" title="bar"]` -> (app_id, title). None when it uses criteria Oxide cannot match on.
fn criteria(c: &str) -> Option<(Option<String>, Option<String>)> {
    let inner = c.strip_prefix('[')?.strip_suffix(']')?;
    let (mut app, mut title) = (None, None);
    for part in words(inner) {
        let (k, v) = part.split_once('=')?;
        let v = plain_pattern(v.trim().trim_matches('"'));
        match k.trim() {
            "app_id" | "class" | "instance" => app = Some(v),
            "title" => title = Some(v),
            _ => return None,
        }
    }
    (app.is_some() || title.is_some()).then_some((app, title))
}

/// The commands of a `for_window` (separated by `,` or `;`) applied to `rule`; false if any is not supported.
fn rule_commands(cmds: &str, rule: &mut WindowRule) -> bool {
    let mut any = false;
    for c in cmds.split([',', ';']) {
        let w = words(c);
        let w: Vec<&str> = w.iter().map(String::as_str).collect();
        match w.as_slice() {
            [] => continue,
            ["floating", "enable"] => rule.floating = Some(true),
            ["floating", "disable"] => rule.floating = Some(false),
            ["sticky", "enable"] => rule.sticky = Some(true),
            ["opacity", o] | ["opacity", "set", o] => match o.parse() {
                Ok(o) => rule.opacity = Some(o),
                Err(_) => return false,
            },
            ["move", "container" | "window", "to", "workspace", rest @ ..] | ["move", "to", "workspace", rest @ ..] => {
                match rest.last().and_then(|n| n.parse().ok()) {
                    Some(n) => rule.workspace = Some(n),
                    None => return false,
                }
            }
            _ => return false,
        }
        any = true;
    }
    any
}

fn input_setting(cfg: &mut Config, k: &str, v: &str) -> bool {
    match k {
        "xkb_layout" => cfg.input.kb_layout = v.to_string(),
        "xkb_variant" => cfg.input.kb_variant = v.to_string(),
        "xkb_options" => cfg.input.kb_options = v.to_string(),
        "repeat_rate" => return v.parse().map(|n| cfg.input.repeat_rate = n).is_ok(),
        "repeat_delay" => return v.parse().map(|n| cfg.input.repeat_delay = n).is_ok(),
        "pointer_accel" => return v.parse().map(|n| cfg.input.sensitivity = n).is_ok(),
        "natural_scroll" => cfg.input.natural_scroll = boolean(v),
        "tap" => cfg.input.tap_to_click = boolean(v),
        "dwt" => cfg.input.disable_while_typing = boolean(v),
        _ => return false,
    }
    true
}

/// `output NAME mode 1920x1080@60Hz pos 0 0 scale 1.25`
fn output(w: &[&str]) -> Option<Monitor> {
    let name = w.first()?.to_string();
    if name == "*" {
        return None;
    }
    let mut m = Monitor { name, width: 0, height: 0, refresh: None, x: None, y: None, scale: 1.0 };
    let mut i = 1;
    while i < w.len() {
        match w[i] {
            "mode" | "resolution" | "res" => {
                let mut v = *w.get(i + 1)?;
                if v.starts_with("--") {
                    i += 1;
                    v = w.get(i + 1)?;
                }
                let (res, hz) = match v.split_once('@') {
                    Some((r, hz)) => (r, hz.trim_end_matches("Hz").parse().ok()),
                    None => (v, None),
                };
                let (a, b) = res.split_once('x')?;
                m.width = a.parse().ok()?;
                m.height = b.parse().ok()?;
                m.refresh = hz;
                i += 2;
            }
            "pos" | "position" => {
                m.x = w.get(i + 1)?.parse().ok();
                m.y = w.get(i + 2)?.parse().ok();
                i += 3;
            }
            "scale" => {
                m.scale = w.get(i + 1)?.parse().ok()?;
                i += 2;
            }
            _ => return None,
        }
    }
    (m.width > 0).then_some(m)
}

pub fn import(text: &str) -> Imported {
    let mut cfg = empty_config();
    let mut skipped = vec![];
    let mut vars: Vec<(String, String)> = vec![];
    // the block a line is in: ("input", "*") style for blocks Oxide reads, or the skipped block's header
    let mut block: Vec<String> = vec![];
    let mut skipped_block: Option<(String, usize, usize)> = None; // header, depth it started at, lines in it

    // join `\` continuations first
    let mut lines: Vec<String> = vec![];
    let mut pending = String::new();
    for raw in text.lines() {
        let t = raw.trim();
        if let Some(head) = t.strip_suffix('\\') {
            pending.push_str(head);
            pending.push(' ');
            continue;
        }
        pending.push_str(t);
        lines.push(std::mem::take(&mut pending));
    }

    for line in lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // variables, longest name first so `$mod` does not eat `$modkey`
        let original = line;
        let mut line = line.to_string();
        if !line.starts_with("set ") {
            for (name, val) in &vars {
                line = line.replace(name.as_str(), val);
            }
        }
        if line == "}" {
            block.pop();
            if let Some((head, depth, n)) = &skipped_block {
                if block.len() == *depth {
                    let why = if head.starts_with("mode") { "Oxide has no binding modes" } else { "no Oxide equivalent" };
                    skipped.push(format!("{head} {{ ... }} ({n} line{}; {why})", if *n == 1 { "" } else { "s" }));
                    skipped_block = None;
                }
            }
            continue;
        }
        if let Some(head) = line.strip_suffix('{') {
            let head = head.trim().to_string();
            if skipped_block.is_none() && !head.starts_with("input ") {
                skipped_block = Some((head.clone(), block.len(), 0));
            }
            block.push(head);
            continue;
        }
        if let Some((_, _, n)) = &mut skipped_block {
            *n += 1;
            continue;
        }
        let w = words(&line);
        let w: Vec<&str> = w.iter().map(String::as_str).collect();

        // inside `input <id> { ... }`
        if let Some(head) = block.last() {
            if head.starts_with("input ") {
                if !(w.len() == 2 && input_setting(&mut cfg, w[0], w[1])) {
                    skipped.push(format!("{head} {{ {original} }}"));
                }
                continue;
            }
        }

        let ok = match w.as_slice() {
            ["set", name, rest @ ..] if name.starts_with('$') => {
                let mut val = rest.join(" ");
                for (n, v) in &vars {
                    val = val.replace(n.as_str(), v);
                }
                vars.push((name.to_string(), val));
                vars.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
                true
            }
            ["include", ..] => {
                skipped.push(format!("{original} (included files are not read: import them separately)"));
                continue;
            }
            ["bindsym", rest @ ..] => {
                let flags = rest.iter().take_while(|a| a.starts_with("--")).count();
                match rest.get(flags) {
                    Some(combo) => {
                        let parts: Vec<&str> = combo.split('+').collect();
                        let (key, mod_parts) = parts.split_last().unwrap();
                        match command(skip_words(&line, flags + 2)) {
                            Some(action) if all_mods_known(mod_parts) && !key.is_empty() => {
                                cfg.binds.push(Bind { mods: mods(&mod_parts.join("+")), key: key.to_string(), action, desc: None });
                                true
                            }
                            _ => false,
                        }
                    }
                    None => false,
                }
            }
            ["exec" | "exec_always", ..] => {
                let cmd = exec_text(skip_words(&line, 1));
                !cmd.is_empty() && {
                    cfg.exec_once.push(cmd);
                    true
                }
            }
            ["gaps", "inner", n] => n.parse().map(|n| cfg.general.gaps_in = n).is_ok(),
            ["gaps", "outer", n] => n.parse().map(|n| cfg.general.gaps_out = n).is_ok(),
            ["default_border", "none"] => {
                cfg.general.border_size = 0;
                true
            }
            ["default_border", "pixel" | "normal", n] => n.parse().map(|n| cfg.general.border_size = n).is_ok(),
            ["floating_modifier", m, mode @ ..] if all_mods_known(&m.split('+').collect::<Vec<_>>()) => {
                let (mv, rs) = if mode.first() == Some(&"inverse") {
                    (MouseButton::Right, MouseButton::Left)
                } else {
                    (MouseButton::Left, MouseButton::Right)
                };
                cfg.mouse_binds.push(MouseBind { mods: mods(m), button: mv, action: MouseAction::MoveWindow });
                cfg.mouse_binds.push(MouseBind { mods: mods(m), button: rs, action: MouseAction::ResizeWindow });
                true
            }
            ["focus_follows_mouse", v] => {
                cfg.general.focus_follows_mouse = boolean(v) || *v == "always";
                true
            }
            ["mouse_warping", v] => {
                cfg.general.cursor_follows_focus = *v != "none";
                true
            }
            ["for_window", crit, ..] => {
                let cmds = line.split_once(']').map(|(_, c)| c).unwrap_or("");
                match criteria(crit) {
                    Some((app_id, title)) => {
                        let mut rule = WindowRule { app_id, title, ..Default::default() };
                        rule_commands(cmds, &mut rule) && {
                            cfg.rules.push(rule);
                            true
                        }
                    }
                    None => false,
                }
            }
            ["assign", crit, rest @ ..] => {
                let n = rest.iter().rev().find_map(|n| n.trim_start_matches('→').parse().ok());
                let has_output = rest.contains(&"output");
                match (criteria(crit), n) {
                    (Some((app_id, title)), Some(n)) if !has_output => {
                        cfg.rules.push(WindowRule { app_id, title, workspace: Some(n), ..Default::default() });
                        true
                    }
                    _ => false,
                }
            }
            ["client.focused", border, rest @ ..] => {
                // client.focused <border> <background> <text> <indicator> <child_border>
                let c = rest.get(3).copied().unwrap_or(border);
                hex_color(c).map(|c| cfg.general.active_border = vec![c]).is_some()
            }
            ["client.unfocused", border, rest @ ..] => {
                let c = rest.get(3).copied().unwrap_or(border);
                hex_color(c).map(|c| cfg.general.inactive_border = c).is_some()
            }
            ["input", _id, k, v] => input_setting(&mut cfg, k, v),
            ["output", rest @ ..] => output(rest).map(|m| cfg.monitors.push(m)).is_some(),
            _ => false,
        };
        if !ok {
            skipped.push(original.to_string());
        }
    }
    Imported { config: cfg, skipped }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dir;

    const SWAY: &str = r#"
# sway config
set $mod Mod4
set $term foot
set $menu wofi --show drun
set $left h

include /etc/sway/config.d/*

output eDP-1 mode 1920x1080@60Hz pos 0 0 scale 1.25
output * bg ~/wall.png fill

input type:keyboard {
    xkb_layout be
    repeat_delay 300
}
input type:touchpad tap enabled

gaps inner 6
gaps outer 4
default_border pixel 3
floating_modifier $mod normal
focus_follows_mouse no
client.focused #4c7899 #285577 #ffffff #2e9ef4 #285577

exec waybar
exec_always --no-startup-id mako

bindsym $mod+Return exec $term
bindsym $mod+d exec $menu
bindsym $mod+Shift+q kill
bindsym $mod+$left focus left
bindsym $mod+Shift+Right move right
bindsym $mod+1 workspace number 1
bindsym $mod+Shift+2 move container to workspace number 2
bindsym $mod+Shift+e exec swaymsg exit
bindsym $mod+f fullscreen
bindsym $mod+Shift+space floating toggle
bindsym --locked XF86AudioMute exec pactl set-sink-mute @DEFAULT_SINK@ toggle
bindsym $mod+r mode "resize"

for_window [app_id="pavucontrol"] floating enable
for_window [app_id="^org\.gnome\.Calculator$"] floating enable, move container to workspace 3
for_window [shell="xwayland"] title_format "[X] %title"
assign [app_id="firefox"] 2

mode "resize" {
    bindsym $left resize shrink width 10px
    bindsym Escape mode "default"
}

bar {
    position top
    status_command while date; do sleep 1; done
}
"#;

    #[test]
    fn imports_sway() {
        let i = import(SWAY);
        let c = &i.config;
        assert_eq!(c.general.gaps_in, 6);
        assert_eq!(c.general.gaps_out, 4);
        assert_eq!(c.general.border_size, 3);
        assert!(!c.general.focus_follows_mouse);
        assert_eq!(c.general.active_border, vec!["#285577"]);
        assert_eq!(c.input.kb_layout, "be");
        assert_eq!(c.input.repeat_delay, 300);
        assert!(c.input.tap_to_click);
        assert_eq!(c.monitors.len(), 1);
        assert_eq!((c.monitors[0].width, c.monitors[0].scale, c.monitors[0].x), (1920, 1.25, Some(0)));
        assert_eq!(c.exec_once, vec!["waybar", "mako"]);
        let b = |key: &str| c.binds.iter().find(|b| b.key == key).map(|b| (b.mods.clone(), b.action.clone()));
        assert_eq!(b("Return"), Some(("SUPER".into(), Action::Exec("foot".into()))));
        assert_eq!(b("d"), Some(("SUPER".into(), Action::Exec("wofi --show drun".into()))));
        assert_eq!(b("q"), Some(("SUPER+SHIFT".into(), Action::Close)));
        assert_eq!(b("h"), Some(("SUPER".into(), Action::FocusDir(Dir::Left))));
        assert_eq!(b("Right"), Some(("SUPER+SHIFT".into(), Action::MoveDir(Dir::Right))));
        assert_eq!(b("1"), Some(("SUPER".into(), Action::Workspace(1))));
        assert_eq!(b("2"), Some(("SUPER+SHIFT".into(), Action::MoveToWorkspace(2))));
        assert_eq!(b("e"), Some(("SUPER+SHIFT".into(), Action::Quit)));
        assert_eq!(b("XF86AudioMute"), Some(("".into(), Action::Exec("pactl set-sink-mute @DEFAULT_SINK@ toggle".into()))));
        assert_eq!(c.mouse_binds.len(), 2);
        assert_eq!(c.rules.len(), 3);
        assert_eq!(c.rules[0].app_id.as_deref(), Some("pavucontrol"));
        assert_eq!(c.rules[1].app_id.as_deref(), Some("org.gnome.Calculator"));
        assert_eq!((c.rules[1].floating, c.rules[1].workspace), (Some(true), Some(3)));
        assert_eq!((c.rules[2].app_id.as_deref(), c.rules[2].workspace), (Some("firefox"), Some(2)));
        let s = i.skipped.join("\n");
        assert!(s.contains("include /etc/sway/config.d/*"), "{s}");
        assert!(s.contains("bindsym $mod+r mode \"resize\""), "{s}");
        assert!(s.contains("mode \"resize\" { ... } (2 lines; Oxide has no binding modes)"), "{s}");
        assert!(s.contains("bar { ... }"), "{s}");
        assert!(s.contains("output * bg"), "{s}");
        assert!(s.contains("title_format"), "{s}");
        assert_eq!(i.skipped.len(), 6, "{s}");
    }

    #[test]
    fn imports_i3() {
        let conf = "set $mod Mod1\nfont pango:monospace 8\nbindsym $mod+Return exec --no-startup-id i3-sensible-terminal\n\
                    bindsym $mod+Shift+r restart\nbindsym $mod+Shift+e exec \"i3-nagbar -t warning -m 'Exit?' -B 'Yes' 'i3-msg exit'\"\n\
                    exec --no-startup-id nm-applet\nfor_window [class=\"Pavucontrol\"] floating enable\n\
                    bindcode 107 exec scrot\n";
        let i = import(conf);
        let c = &i.config;
        assert_eq!(c.binds[0], Bind { mods: "ALT".into(), key: "Return".into(), action: Action::Exec("i3-sensible-terminal".into()), desc: None });
        assert_eq!(c.binds[1].action, Action::ReloadConfig);
        assert!(matches!(&c.binds[2].action, Action::Exec(s) if s.starts_with("i3-nagbar")));
        assert_eq!(c.exec_once, vec!["nm-applet"]);
        assert_eq!(c.rules[0].app_id.as_deref(), Some("Pavucontrol"));
        assert_eq!(i.skipped, vec!["font pango:monospace 8", "bindcode 107 exec scrot"]);
    }
}
