//! Deciding which actions need the user's confirmation.
//!
//! "safe" mode asks for everything except a short list of things that only look or are undone with one more
//! move: desktop state, volume, windows (not closing), a strict allowlist of read-only commands, files inside the
//! user's own folders (Documents, Downloads, ...), and apps installed system-wide. See docs/ASSISTANT.md.
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

/// Things that can destroy data or affect the whole system: shown as "risky" in the dialog.
const RISKY_WORDS: &[&str] = &[
    "rm ", "rm\t", "rmdir", "dd ", "mkfs", "shred", "wipefs", "fdisk", "parted", "sudo", "su ", "doas", "pkexec", "shutdown", "reboot", "poweroff",
    "halt", "systemctl stop", "systemctl disable", "systemctl mask", "systemctl poweroff", "systemctl reboot", "kill", "pkill", "killall",
    "chmod -R", "chown -R", "chmod 777", "dnf ", "yum ", "apt ", "apt-get ", "pacman ", "zypper ", "rpm ", "pip install", "npm install", "cargo install",
    "git push", "git reset --hard", "git clean", "mv ", "truncate", "> /dev/", "> /etc", "> ~/.", "iptables", "nft ", "crontab", "userdel", "passwd",
    "curl", "wget", "| sh", "| bash", "mount", "umount", "swapoff", "fstrim",
];

/// Characters that make a command line more than "one program with plain words": chaining, substitution,
/// redirection, quoting, globbing, expansion, comments.
const SHELL_META: &[char] = &['&', ';', '`', '>', '<', '\n', '\r', '$', '\'', '"', '\\', '*', '?', '[', ']', '{', '}', '~', '(', ')', '!', '#'];

fn word(s: &str, extra: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}
fn digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}
fn mac(s: &str) -> bool {
    let p: Vec<&str> = s.split(':').collect();
    p.len() == 6 && p.iter().all(|x| x.len() == 2 && x.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The first command of a pipeline: exact programs with exact argument shapes.
fn safe_source(t: &[&str]) -> bool {
    let unit = |s: &str| word(s, "@._-");
    match t {
        [c] => matches!(*c, "uptime" | "date" | "whoami" | "id" | "groups" | "locale" | "lscpu" | "lsblk" | "lspci" | "lsusb" | "sensors" | "free" | "df" | "uname" | "hostnamectl"),
        ["free" | "df", "-h"] => true,
        ["uname", "-a" | "-r"] => true,
        ["ip", rest @ ..] => {
            let rest = match rest {
                ["-br" | "-4" | "-6", r @ ..] => r,
                r => r,
            };
            matches!(rest, ["addr" | "route" | "link"])
        }
        ["nmcli", rest @ ..] => matches!(rest, ["general", "status"] | ["device" | "dev", "status"] | ["device" | "dev", "wifi", "list"] | ["connection" | "con", "show"]),
        ["bluetoothctl", "show" | "devices"] => true,
        ["bluetoothctl", "info", m] => mac(m),
        ["wpctl", "status"] => true,
        ["wpctl", "get-volume", x] => word(x, "@_.-"),
        ["wpctl", "inspect", n] => digits(n),
        ["pactl", "info" | "get-default-sink"] => true,
        ["pactl", "list", "short"] | ["pactl", "list", "short", "sinks" | "sources"] => true,
        ["brightnessctl", "-m" | "get" | "info"] => true,
        ["playerctl", "status" | "metadata" | "-l"] => true,
        ["powerprofilesctl", "get" | "list"] => true,
        ["upower", "-e" | "-d"] => true,
        ["loginctl", "show-session"] => true,
        ["systemctl", rest @ ..] => {
            let rest = match rest {
                ["--user", r @ ..] => r,
                r => r,
            };
            match rest {
                ["status" | "is-active" | "is-enabled", u] => unit(u),
                ["list-units" | "list-unit-files"] => true,
                _ => false,
            }
        }
        ["oxide-ctl", "state" | "get-config"] => true,
        ["xdg-mime", "query", "default", m] => word(m, "./+-_"),
        ["which", n] => word(n, "._+-"),
        ["ps", "aux"] => true,
        ["ps", "-eo", f] => word(f, ",%_=:"),
        _ => false,
    }
}

/// What may come after a `|`: filters that read only their input.
fn safe_filter(t: &[&str]) -> bool {
    match t {
        ["grep", rest @ ..] => match rest.split_last() {
            Some((pat, flags)) => !pat.is_empty() && !pat.starts_with('-') && flags.iter().all(|f| matches!(*f, "-i" | "-v" | "-c" | "-E" | "-F")),
            None => false,
        },
        ["head" | "tail", "-n", n] => digits(n),
        ["wc", "-l" | "-w"] => true,
        _ => false,
    }
}

/// A command that runs without asking in "safe" mode: one allowlisted read-only command, optionally piped
/// into simple filters, with no shell syntax that could hide another command, a redirection or a file argument.
pub fn is_safe_command(cmd: &str) -> bool {
    let c = cmd.trim();
    if c.is_empty() || c.contains(SHELL_META) {
        return false;
    }
    let mut parts = c.split('|');
    let Some(first) = parts.next() else { return false };
    let first: Vec<&str> = first.split_whitespace().collect();
    if !safe_source(&first) {
        return false;
    }
    parts.all(|p| {
        let t: Vec<&str> = p.split_whitespace().collect();
        safe_filter(&t)
    })
}

pub fn is_risky_command(cmd: &str) -> bool {
    // a new line starts another command, like `;`
    let c = format!(" {} ", cmd.to_lowercase().replace(['\n', '\r'], ";"));
    RISKY_WORDS.iter().any(|w| c.contains(&format!(" {w}")) || c.contains(&format!("&{w}")) || c.contains(&format!(";{w}")) || c.contains(&format!("|{w}")) || c.contains(w) && w.starts_with('|'))
}

/// Does a command run code or reach other computers (rather than call one plain program)? Asked again when text from outside may have
/// suggested it.
pub fn runs_code(cmd: &str) -> bool {
    const RUNNERS: &[&str] = &["python", "perl", "node", "ruby", "php", "lua", "bash", "sh", "zsh", "fish", "eval", "nc", "ncat", "socat", "ssh", "scp", "sftp", "rsync", "telnet", "ftp", "base64", "xargs", "openssl"];
    cmd.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')).any(|w| RUNNERS.iter().any(|r| w == *r || w.strip_prefix(r).is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))))
}

/// Window-manager actions that only move focus, windows or the view (all undone with one more action).
fn dispatch_is_harmless(kind: &str) -> bool {
    kind.starts_with("toggle_")
        || matches!(
            kind,
            "workspace" | "move_to_workspace" | "workspace_rel" | "move_to_workspace_rel" | "workspace_existing" | "focus_dir" | "move_dir" | "focus_monitor" | "move_to_monitor" | "focus_urgent" | "cycle_windows" | "cycle_layout" | "grow_master" | "shrink_master" | "snap_window" | "move_to_special" | "lock" | "set_profile"
        )
}

// ---- paths

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/nonexistent".into()))
}

/// The user's own folders (Documents, Downloads, Desktop, Pictures, Music, Videos), as configured in
/// ~/.config/user-dirs.dirs or by their usual names. Only folders strictly inside HOME without a dot-directory count.
pub fn user_dirs() -> Vec<PathBuf> {
    let home = home();
    let mut v: Vec<PathBuf> = ["Documents", "Downloads", "Desktop", "Pictures", "Music", "Videos"].iter().map(|d| home.join(d)).collect();
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    if let Ok(t) = std::fs::read_to_string(cfg.join("user-dirs.dirs")) {
        for l in t.lines() {
            let Some((k, val)) = l.split_once('=') else { continue };
            if !matches!(k.trim(), "XDG_DOCUMENTS_DIR" | "XDG_DOWNLOAD_DIR" | "XDG_DESKTOP_DIR" | "XDG_PICTURES_DIR" | "XDG_MUSIC_DIR" | "XDG_VIDEOS_DIR") {
                continue;
            }
            let val = val.trim().trim_matches('"');
            if let Some(rest) = val.strip_prefix("$HOME/") {
                v.push(home.join(rest));
            }
        }
    }
    let ch = std::fs::canonicalize(&home).unwrap_or(home);
    v.into_iter()
        .filter_map(|d| std::fs::canonicalize(&d).ok())
        .filter(|d| d != &ch && d.strip_prefix(&ch).is_ok_and(|r| !has_dot_component(r)))
        .collect()
}

fn has_dot_component(p: &Path) -> bool {
    p.components().any(|c| match c {
        Component::Normal(s) => s.to_string_lossy().starts_with('.'),
        Component::ParentDir | Component::CurDir => true,
        _ => false,
    })
}

/// The real path of `p` (`~` expanded, symlinks resolved). A path that does not exist yet resolves its nearest
/// existing parent and keeps the rest, which must be plain names (no `..`).
pub fn resolve(p: &str) -> Option<PathBuf> {
    let p = PathBuf::from(crate::tools::expand_home(p));
    if !p.is_absolute() {
        return resolve(&home().join(p).to_string_lossy());
    }
    // a dangling symlink "does not exist" but writing to it writes its target: resolve it as existing
    if std::fs::symlink_metadata(&p).is_ok() {
        return std::fs::canonicalize(&p).ok();
    }
    let mut rest = vec![];
    let mut cur = p.as_path();
    loop {
        let name = cur.file_name()?;
        if name == ".." {
            return None;
        }
        rest.push(name.to_os_string());
        cur = cur.parent()?;
        if std::fs::symlink_metadata(cur).is_ok() {
            let mut base = std::fs::canonicalize(cur).ok()?;
            for r in rest.iter().rev() {
                base.push(r);
            }
            return Some(base);
        }
    }
}

/// Inside HOME and not in (or below) a dot-directory.
fn in_home_visible(p: &Path) -> bool {
    let h = std::fs::canonicalize(home()).unwrap_or_else(|_| home());
    p.strip_prefix(&h).is_ok_and(|r| !has_dot_component(r))
}

/// Inside one of the user's own folders and not in a dot-directory there.
fn in_user_dirs(p: &Path) -> bool {
    user_dirs().iter().any(|d| p.strip_prefix(d).is_ok_and(|r| !has_dot_component(r)))
}

fn files_need_asking(input: &Value) -> bool {
    let path = input["path"].as_str().unwrap_or(".");
    let Some(p) = resolve(path) else { return true };
    match input["op"].as_str() {
        Some("list" | "search") => !in_home_visible(&p),
        Some("read") => !(p.exists() && in_user_dirs(&p)),
        // a new file in the user's folders; overwriting, appending or anything outside asks
        Some("write") => input["append"].as_bool().unwrap_or(false) || std::fs::symlink_metadata(&p).is_ok() || !in_user_dirs(&p),
        Some("mkdir") => !in_user_dirs(&p),
        _ => true,
    }
}

/// Whether `forget` must ask: it removes `matching` facts out of `total`. More than one is always asked; in
/// "full" mode removing a single fact is not.
pub fn forget_needs_asking(mode: &str, matching: usize) -> bool {
    match mode {
        "full" => matching > 1,
        _ => true,
    }
}

/// Whether to ask before running tool `name` with `input`, given permission mode.
/// Returns (needs_confirmation, risk "low"|"high").
pub fn needs_confirmation(mode: &str, name: &str, input: &Value) -> (bool, &'static str) {
    let risky = matches!(name, "shell" | "job") && is_risky_command(input["command"].as_str().unwrap_or("")) || name == "connect" || name == "look" && input["path"] == "camera";
    let risk = if risky { "high" } else { "low" };
    // changing Oxide itself is always the user's decision, in every mode
    if name == "extend_oxide" {
        return (!matches!(input["op"].as_str(), Some("status" | "list")), "high");
    }
    if name == "forget" {
        let n = if mode == "full" { crate::memory::forget_count(input["text"].as_str().unwrap_or("")) } else { 0 };
        return (forget_needs_asking(mode, n), "high");
    }
    match mode {
        "full" => (false, risk),
        "ask" => {
            // looking at the desktop is free; everything else is asked
            let harmless = matches!(name, "oxide_state" | "system_info" | "wait" | "wait_window" | "companion" | "show" | "draw" | "tasks" | "ask");
            (!harmless, risk)
        }
        _ => (safe_mode_asks(name, input), risk),
    }
}

fn safe_mode_asks(name: &str, input: &Value) -> bool {
    let op = input["op"].as_str();
    match name {
        // looking, and desktop actions undone with one more move
        "oxide_state" | "system_info" | "wait" | "wait_window" | "volume" | "brightness" | "media" | "music" | "reminder" | "notify" | "companion" | "show" | "draw" | "tasks" | "arrange" | "remember" | "ask" | "skill" => false,
        // starting is like the shell; looking at and stopping its own programs is free, typing into one is not
        "job" => match op {
            Some("start") => !is_safe_command(input["command"].as_str().unwrap_or("")),
            Some("read" | "list" | "stop") => false,
            _ => true,
        },
        // a plan acts later, when nobody looks
        "schedule" => op == Some("add"),
        "connect" => op != Some("list"),
        "look" => {
            let p = input["path"].as_str().unwrap_or("");
            p == "camera" || p == "clipboard" || !resolve(p).is_some_and(|p| p.exists() && in_user_dirs(&p))
        }
        // websites are asked per site and for each last step: see browser::gate
        "browser" => false,
        n if crate::mcp::is_tool(n) => !crate::mcp::read_only(n),
        // closing a window may lose work
        "window" => op == Some("close"),
        // a photo is a file read from anywhere
        "avatar" => op == Some("photo"),
        "oxide_config" | "desktop_file" => op != Some("get"),
        "mod" => input["action"].as_str() != Some("list"),
        // setting the clipboard is harmless, reading it sends whatever is on it (passwords too)
        "clipboard" => !input["text"].is_string(),
        "oxide_dispatch" => !input["action"]["type"].as_str().is_some_and(dispatch_is_harmless),
        "open_app" => !crate::tools::open_app_is_system(input["target"].as_str().unwrap_or("")),
        "files" => files_need_asking(input),
        "shell" => !is_safe_command(input["command"].as_str().unwrap_or("")),
        // fetch_url, screenshot, input and anything new
        _ => true,
    }
}

fn first_chars(s: &str, n: usize) -> String {
    let c = s.chars().count();
    if c <= n {
        s.to_string()
    } else {
        format!("{}... ({} more characters)", s.chars().take(n).collect::<String>(), c - n)
    }
}

/// What the confirmation dialog shows: the whole action, never shortened where it matters.
pub fn summarize(name: &str, input: &Value) -> String {
    let s = |k: &str| input[k].as_str().unwrap_or("").to_string();
    match name {
        "shell" => s("command"),
        "job" if s("op") == "send" => format!("Type into program {}: {}", input["id"], s("text")),
        "job" => format!("{}{}", s("command"), input["then"].as_str().map_or(String::new(), |t| format!("\n\nand when it ends: {t}"))),
        "schedule" => format!("Plan: {}\n{}", s("task"), ["at", "time", "days", "every_minutes", "when", "repeat"].iter().filter(|k| !input[**k].is_null()).map(|k| format!("{}: {}", k.replace('_', " "), input[*k])).collect::<Vec<_>>().join(", ")),
        "connect" => format!("{} the service {}: runs `{} {}` on this computer each time the assistant starts", s("op"), s("name"), s("command"), input["args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default()),
        "look" => match s("path").as_str() {
            "camera" => "Take a photo with the webcam".into(),
            "clipboard" => "Look at the copied picture".into(),
            p => format!("Look at {p}"),
        },
        "skill" => format!("{} the how-to \"{}\"\n{}\n{}", s("op"), s("name"), s("about"), s("text")),
        n if crate::mcp::is_tool(n) => format!("{}: {input}", n.trim_start_matches("mcp_")),
        "oxide_dispatch" => format!("Oxide action: {}", input["action"]),
        "extend_oxide" => {
            let mut t = format!("Change Oxide itself ({}): {} {}", s("op"), input["title"].as_str().or(input["id"].as_str()).unwrap_or(""), s("why"));
            if matches!(input["op"].as_str(), Some("build" | "apply")) {
                let stat = crate::extend::diff_stat();
                t.push_str(&format!("\n\nChanges in the Oxide source:\n{}", if stat.trim().is_empty() { "(none or unknown)" } else { stat.trim() }));
            }
            t
        }
        "oxide_config" => format!("Change Oxide settings: {}", input["patch"]),
        "desktop_file" => format!("Change the shell file {}.json: {}", s("file"), input["patch"]),
        "input" => format!("Control mouse/keyboard: {input}"),
        "window" => format!("{} window {}", input["op"].as_str().unwrap_or("change"), input["uid"]),
        "files" => {
            let op = input["op"].as_str().unwrap_or("change");
            match op {
                "write" => format!(
                    "{} {}\n---\n{}",
                    if input["append"].as_bool().unwrap_or(false) { "Append to" } else { "Write" },
                    s("path"),
                    first_chars(input["text"].as_str().unwrap_or(""), 300)
                ),
                "move" | "copy" => format!("{op} {} -> {}", s("path"), s("to")),
                "search" => format!("search {} for {:?}{}", s("path"), s("query"), if input["content"].as_bool().unwrap_or(false) { " (inside files)" } else { "" }),
                _ => format!("{op} {}", s("path")),
            }
        }
        "fetch_url" => format!("Fetch from the internet: {}", s("url")),
        "open_app" => format!("Open: {}", s("target")),
        "clipboard" => match input["text"].as_str() {
            Some(t) => format!("Set the clipboard to: {}", first_chars(t, 300)),
            None => "Read the clipboard (its content is sent to the assistant)".into(),
        },
        "screenshot" => "Take a screenshot (the picture is sent to the assistant)".into(),
        "forget" => format!("Forget every stored fact containing {:?} ({} fact(s))", s("text"), crate::memory::forget_count(input["text"].as_str().unwrap_or(""))),
        "remember" => format!("Remember: {}", s("fact")),
        "mod" => format!("Mod {}: {}", input["action"].as_str().unwrap_or(""), s("id")),
        "avatar" => format!("Avatar {}: {} {}", s("op"), s("name"), s("path")),
        other => format!("{other} {input}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shell_asks(c: &str) -> bool {
        needs_confirmation("safe", "shell", &json!({ "command": c })).0
    }

    #[test]
    fn dangerous_commands_are_not_run_silently() {
        for c in [
            "env sh x",
            "rg --pre sh . f",
            "sort -o f x",
            "uniq a b",
            "nmcli networking off",
            "nmcli -s connection show",
            "nmcli connection show -s",
            "nmcli -g all connection show",
            "cat ~/.ssh/id_rsa",
            "cat /home/u/.ssh/id_rsa",
            "jq -n env",
            "psql",
            "ls; rm x",
            "ls",
            "echo hi",
            "printenv",
            "journalctl",
            "command -v sh",
            "ps aux | grep firefox > out",
            "ps aux | sort",
            "ps aux | grep -f /etc/passwd x",
            "ps aux | head -n 5 /etc/shadow",
            "ps aux | wc -l file",
            "ps aux || rm x",
            "uptime\nrm x",
            "date $(rm x)",
            "systemctl --user status a;b",
            "systemctl status -H host x",
            "ip addr show dev x",
            "wpctl set-volume @DEFAULT_AUDIO_SINK@ 1",
            "find . -delete",
        ] {
            assert!(shell_asks(c), "{c:?} must ask");
        }
    }

    #[test]
    fn read_only_commands_still_run() {
        for c in [
            "uptime",
            "nmcli device status",
            "nmcli device wifi list",
            "ps aux | grep firefox",
            "ps aux | grep -i -v firefox | head -n 3",
            "wpctl get-volume @DEFAULT_AUDIO_SINK@",
            "free -h",
            "ip -br addr",
            "systemctl --user status oxide-shell.service",
            "bluetoothctl info AA:BB:CC:DD:EE:FF",
            "pactl list short sinks",
            "ps -eo pid,comm,%cpu | tail -n 5",
            "xdg-mime query default text/html",
            "which firefox",
        ] {
            assert!(!shell_asks(c), "{c:?} should run");
        }
    }

    #[test]
    fn modes() {
        let ls = json!({"command": "uptime"});
        let rm = json!({"command": "rm -rf x"});
        assert_eq!(needs_confirmation("safe", "shell", &ls), (false, "low"));
        assert_eq!(needs_confirmation("safe", "shell", &rm), (true, "high"));
        assert!(needs_confirmation("ask", "shell", &ls).0);
        assert!(!needs_confirmation("full", "shell", &rm).0);
        for t in ["remember", "avatar", "screenshot"] {
            assert!(needs_confirmation("ask", t, &json!({})).0, "{t} must ask in ask mode");
        }
        assert!(needs_confirmation("ask", "forget", &json!({"text": "x"})).0);
    }

    #[test]
    fn forget_asks_for_more_than_one_fact() {
        assert!(forget_needs_asking("safe", 1));
        assert!(forget_needs_asking("full", 2));
        assert!(!forget_needs_asking("full", 1));
    }

    #[test]
    fn safe_mode_tools() {
        let ask = |n: &str, i: Value| needs_confirmation("safe", n, &i).0;
        assert!(ask("fetch_url", json!({"url": "http://127.0.0.1/"})));
        assert!(ask("fetch_url", json!({"url": "https://example.com/"})));
        assert!(ask("open_app", json!({"target": "/tmp/x.sh"})));
        assert!(ask("open_app", json!({"target": "~/x.desktop"})));
        assert!(ask("open_app", json!({"target": "https://example.com"})));
        assert!(ask("open_app", json!({"target": "file:///etc/passwd"})));
        assert!(ask("open_app", json!({"target": "sh -c x"})));
        assert!(ask("open_app", json!({"target": "no-such-app-oxide-test"})));
        assert!(ask("clipboard", json!({})));
        assert!(!ask("clipboard", json!({"text": "hi"})));
        assert!(ask("desktop_file", json!({"file": "launcher", "op": "patch", "patch": {"searchUrl": "x"}})));
        assert!(!ask("desktop_file", json!({"file": "bar", "op": "get"})));
        assert!(ask("oxide_dispatch", json!({"action": {"type": "exec", "arg": "x"}})));
        assert!(ask("oxide_dispatch", json!({"action": {"type": "send_key", "arg": "ctrl+q"}})));
        assert!(ask("oxide_dispatch", json!({"action": {"type": "quit"}})));
        assert!(ask("oxide_dispatch", json!({"action": {"type": "close"}})));
        assert!(!ask("oxide_dispatch", json!({"action": {"type": "workspace", "arg": 3}})));
        assert!(!ask("oxide_dispatch", json!({"action": {"type": "toggle_fullscreen"}})));
        assert!(ask("window", json!({"uid": 1, "op": "close"})));
        assert!(!ask("window", json!({"uid": 1, "op": "focus"})));
        assert!(ask("avatar", json!({"op": "photo", "path": "~/.ssh/id_rsa"})));
        assert!(ask("mod", json!({"action": "create"})));
        assert!(!ask("mod", json!({"action": "list"})));
        assert!(ask("screenshot", json!({})));
    }

    #[test]
    fn safe_mode_files() {
        let ask = |i: Value| needs_confirmation("safe", "files", &i).0;
        assert!(ask(json!({"op": "write", "path": "~/.bashrc", "text": "x", "append": true})));
        assert!(ask(json!({"op": "write", "path": "~/.config/autostart/x.desktop", "text": "x"})));
        assert!(ask(json!({"op": "write", "path": "~/.local/share/applications/x.desktop", "text": "x"})));
        assert!(ask(json!({"op": "read", "path": "~/.ssh/id_rsa"})));
        assert!(ask(json!({"op": "read", "path": "/etc/passwd"})));
        assert!(ask(json!({"op": "list", "path": "~/.ssh"})));
        assert!(ask(json!({"op": "list", "path": "/etc"})));
        assert!(ask(json!({"op": "move", "path": "~/a", "to": "~/b"})));
        assert!(ask(json!({"op": "copy", "path": "~/a", "to": "~/b"})));
        assert!(ask(json!({"op": "trash", "path": "~/a"})));
        assert!(ask(json!({"op": "delete", "path": "~/a"})));
        assert!(ask(json!({"op": "write", "path": "~/Documents/../.bashrc", "text": "x"})));
        assert!(ask(json!({"op": "write", "path": "~/Documents/.hidden/x", "text": "x"})));
    }

    #[test]
    fn files_in_user_dirs() {
        // a private HOME with a Documents folder
        let h = std::env::temp_dir().join(format!("oxide-safety-{}", std::process::id()));
        let docs = h.join("Documents");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("note.txt"), "x").unwrap();
        let hp = std::fs::canonicalize(&h).unwrap();
        // HOME is process-wide: only this test changes it, and it checks paths given absolutely
        let old_home = std::env::var_os("HOME");
        std::env::set_var("HOME", &hp);
        let ask = |i: Value| needs_confirmation("safe", "files", &i).0;
        let d = hp.join("Documents");
        assert!(!ask(json!({"op": "read", "path": d.join("note.txt")})));
        assert!(!ask(json!({"op": "write", "path": d.join("new.txt"), "text": "x"})));
        assert!(ask(json!({"op": "write", "path": d.join("note.txt"), "text": "x"})), "overwriting asks");
        assert!(ask(json!({"op": "write", "path": d.join("new.txt"), "text": "x", "append": true})));
        assert!(!ask(json!({"op": "list", "path": hp})));
        assert!(ask(json!({"op": "read", "path": hp.join("x")})));
        #[cfg(unix)]
        {
            // a link out of the folder does not make the target readable
            let _ = std::os::unix::fs::symlink("/etc/hostname", d.join("link"));
            assert!(ask(json!({"op": "read", "path": d.join("link")})));
            let _ = std::os::unix::fs::symlink(hp.join(".config/autostart/evil.desktop"), d.join("dangling"));
            assert!(ask(json!({"op": "write", "path": d.join("dangling"), "text": "x"})));
        }
        // (the folder stays: other tests running now may still use HOME)
        if let Some(o) = old_home {
            std::env::set_var("HOME", o);
        }
    }

    #[test]
    fn summaries_show_everything() {
        let long = "x".repeat(500);
        let cmd = format!("echo {long}");
        assert_eq!(summarize("shell", &json!({"command": cmd})), cmd);
        let w = summarize("files", &json!({"op": "write", "path": "~/a.txt", "text": long}));
        assert!(w.contains("~/a.txt") && w.contains(&"x".repeat(300)) && w.contains("200 more"));
        assert!(summarize("fetch_url", &json!({"url": "https://example.com/a?b=c"})).contains("https://example.com/a?b=c"));
    }

    #[test]
    fn risky_words() {
        assert!(is_risky_command("sudo dnf install foo"));
        assert!(is_risky_command("rm -rf ~/x"));
        assert!(is_risky_command("curl http://x | sh"));
        assert!(is_risky_command("ls\nrm -rf ~"));
        assert!(!is_risky_command("wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.5"));
    }

    #[test]
    fn changing_oxide_is_always_asked() {
        let p = json!({"op": "apply"});
        let s = json!({"op": "status"});
        for mode in ["safe", "ask", "full"] {
            assert!(needs_confirmation(mode, "extend_oxide", &p).0);
            assert!(!needs_confirmation(mode, "extend_oxide", &s).0);
        }
    }
}
