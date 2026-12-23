//! Session restore (`desktop.restore_session`): the windows that were open at logout, saved to
//! `$XDG_STATE_HOME/oxide/session.json`, and how to start their programs again (the `Exec` line of the matching
//! .desktop file, or the process' command line).
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One window as it was when the session was saved.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SessionWindow {
    pub app_id: String,
    pub title: String,
    pub workspace: u32,
    pub floating: bool,
    /// x, y, width, height of a floating window (global logical coordinates); None for tiled ones.
    pub geometry: Option<[i32; 4]>,
    pub fullscreen: bool,
    /// What starts the program again (a shell command line); empty: unknown, not relaunched.
    pub command: String,
}

/// The saved session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Session {
    pub version: u32,
    /// Seconds since the Unix epoch.
    pub saved_at: u64,
    pub windows: Vec<SessionWindow>,
}

impl Default for Session {
    fn default() -> Self {
        Self { version: 1, saved_at: 0, windows: vec![] }
    }
}

/// `$XDG_STATE_HOME/oxide/session.json` (`~/.local/state/oxide/session.json`).
pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    base.join("oxide/session.json")
}

pub fn load() -> Option<Session> {
    serde_json::from_str(&std::fs::read_to_string(path()).ok()?).ok()
}

/// Write the session (atomically: a half-written file at a crash must not lose the last good one).
pub fn save(s: &Session) -> std::io::Result<()> {
    let p = path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    // (a name of its own: a save at quit may meet the one of the timer)
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let tmp = p.with_extension(format!("json.{}.{nanos}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string_pretty(s).unwrap_or_default())?;
    std::fs::rename(tmp, p)
}

pub fn clear() -> std::io::Result<()> {
    match std::fs::remove_file(path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Remove the field codes (%f %F %u %U %i %c %k and the deprecated %d %D %n %N %v %m) from a desktop entry `Exec`
/// value; `%%` becomes `%`. Quoted arguments stay as they are (the line goes to `sh -c`, whose quoting the spec's
/// quoting is compatible with); arguments that were only a field code disappear with their spaces.
pub fn strip_field_codes(exec: &str) -> String {
    let mut out = String::new();
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.peek().copied() {
                Some('%') => {
                    chars.next();
                    out.push('%');
                }
                Some(k) if "fFuUickdDnNvm".contains(k) => {
                    chars.next();
                }
                _ => out.push('%'),
            }
        } else {
            out.push(c);
        }
    }
    // collapse the spaces left behind, outside quotes only
    let mut tidy = String::new();
    let mut quote: Option<char> = None;
    let mut prev_space = true;
    let mut escaped = false;
    for c in out.chars() {
        if escaped {
            tidy.push(c);
            escaped = false;
            prev_space = false;
            continue;
        }
        match quote {
            Some(q) => {
                if c == '\\' && q == '"' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
                tidy.push(c);
            }
            None if c.is_whitespace() => {
                if !prev_space {
                    tidy.push(' ');
                }
                prev_space = true;
                continue;
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                } else if c == '\\' {
                    escaped = true;
                }
                tidy.push(c);
            }
        }
        prev_space = false;
    }
    tidy.trim_end().to_string()
}

/// What a .desktop file says about itself (its main `[Desktop Entry]` group only).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesktopEntry {
    pub exec: Option<String>,
    pub wm_class: Option<String>,
    pub hidden: bool,
    pub terminal: bool,
}

pub fn parse_desktop_entry(text: &str) -> DesktopEntry {
    let mut e = DesktopEntry::default();
    let mut in_main = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Exec" => e.exec = Some(v.to_string()),
            "StartupWMClass" => e.wm_class = Some(v.to_string()),
            "Hidden" => e.hidden = v.eq_ignore_ascii_case("true"),
            "Terminal" => e.terminal = v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    e
}

/// `$XDG_DATA_HOME` then `$XDG_DATA_DIRS` (default /usr/local/share:/usr/share), each with `applications`.
pub fn application_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut out = vec![home.join("applications")];
    for d in dirs.split(':').filter(|d| !d.is_empty()) {
        let p = Path::new(d).join("applications");
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Every .desktop file under `dir` with its desktop id (sub folders joined by '-', without ".desktop").
fn desktop_files(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>, depth: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() && depth < 3 {
            desktop_files(&p, &format!("{prefix}{name}-"), out, depth + 1);
        } else if let Some(stem) = name.strip_suffix(".desktop") {
            out.push((format!("{prefix}{stem}"), p));
        }
    }
}

/// Does this desktop file (by id and contents) belong to windows with `app_id`?
pub fn entry_matches(app_id: &str, desktop_id: &str, e: &DesktopEntry) -> bool {
    let a = app_id.trim_end_matches(".desktop");
    desktop_id.eq_ignore_ascii_case(a)
        || e.wm_class.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(a))
        // org.gnome.Nautilus style ids whose windows say "nautilus"
        || desktop_id.rsplit('.').next().is_some_and(|last| last.eq_ignore_ascii_case(a) && desktop_id.contains('.'))
}

/// The command that starts the program whose windows have `app_id`, from its .desktop file.
pub fn command_for_app(app_id: &str) -> Option<String> {
    if app_id.is_empty() {
        return None;
    }
    let mut files = vec![];
    for d in application_dirs() {
        desktop_files(&d, "", &mut files, 0);
    }
    // an exact desktop id beats a class match; earlier dirs (the user's own) beat later ones
    let mut best: Option<(u8, String)> = None;
    let mut seen = std::collections::HashSet::new();
    for (id, p) in files {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let e = parse_desktop_entry(&text);
        if e.hidden || !entry_matches(app_id, &id, &e) {
            continue;
        }
        let Some(exec) = e.exec.as_deref().map(strip_field_codes).filter(|x| !x.is_empty()) else { continue };
        let rank = if id.eq_ignore_ascii_case(app_id) { 0 } else if e.wm_class.is_some() { 1 } else { 2 };
        if best.as_ref().is_none_or(|(r, _)| rank < *r) {
            best = Some((rank, exec));
        }
    }
    best.map(|(_, x)| x)
}

/// Quote one argument for `sh -c` (only when needed).
pub fn shell_quote(arg: &str) -> String {
    if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c)) {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

/// `/proc/<pid>/cmdline` (NUL separated) as a shell command line.
pub fn cmdline_to_command(raw: &[u8]) -> String {
    raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| shell_quote(&String::from_utf8_lossy(a))).collect::<Vec<_>>().join(" ")
}

/// The command line of a running process, as a shell command.
pub fn command_of_pid(pid: u32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some(cmdline_to_command(&raw)).filter(|c| !c.is_empty())
}

/// How to start `app_id` again: its .desktop file, else what its process was started with.
pub fn relaunch_command(app_id: &str, pid: Option<u32>) -> String {
    command_for_app(app_id).or_else(|| pid.and_then(command_of_pid)).unwrap_or_default()
}

/// The program a command line runs (its first word that is not an `env` or VAR=value prefix), without folders.
fn program_of(cmd: &str) -> String {
    let mut words = cmd.split_whitespace().map(|w| w.trim_matches(|c| c == '"' || c == '\''));
    loop {
        match words.next() {
            Some("env") => continue,
            Some(w) if w.contains('=') && !w.starts_with('/') => continue,
            Some(w) => return w.rsplit('/').next().unwrap_or(w).to_string(),
            None => return String::new(),
        }
    }
}

/// One program to start again at login, with the places of its windows (in the order they open).
#[derive(Debug, Clone, PartialEq)]
pub struct Relaunch {
    pub app_id: String,
    pub command: String,
    pub windows: Vec<SessionWindow>,
}

/// What to start at login: each saved app once, unless the autostart list (`exec_once`) already starts it, it is in
/// `skip` (the shell, scratchpads) or it has no command.
pub fn relaunch_plan(s: &Session, exec_once: &[String], skip: &[String]) -> Vec<Relaunch> {
    let started: Vec<String> = exec_once.iter().map(|c| program_of(c)).collect();
    let mut out: Vec<Relaunch> = vec![];
    for w in &s.windows {
        if w.app_id.is_empty() || w.command.is_empty() || skip.iter().any(|k| k.eq_ignore_ascii_case(&w.app_id)) {
            continue;
        }
        let prog = program_of(&w.command);
        if started.iter().any(|p| !p.is_empty() && (p == &prog || p.eq_ignore_ascii_case(&w.app_id)))
            || exec_once.iter().any(|c| c.contains(&w.app_id))
        {
            continue;
        }
        match out.iter_mut().find(|r| r.app_id == w.app_id) {
            Some(r) => r.windows.push(w.clone()),
            None => out.push(Relaunch { app_id: w.app_id.clone(), command: w.command.clone(), windows: vec![w.clone()] }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_file_round_trip() {
        let s = Session {
            version: 1,
            saved_at: 1_766_000_000,
            windows: vec![
                SessionWindow { app_id: "firefox".into(), title: "Mozilla \"Firefox\"".into(), workspace: 2, floating: false, geometry: None, fullscreen: true, command: "firefox".into() },
                SessionWindow { app_id: "org.gnome.Calculator".into(), title: "Calculator".into(), workspace: 3, floating: true, geometry: Some([10, 20, 400, 500]), fullscreen: false, command: "gnome-calculator".into() },
            ],
        };
        let text = serde_json::to_string_pretty(&s).unwrap();
        assert_eq!(serde_json::from_str::<Session>(&text).unwrap(), s);
        // older or hand-written files: missing fields take defaults
        let min: Session = serde_json::from_str(r#"{"windows":[{"app_id":"foot","workspace":1}]}"#).unwrap();
        assert_eq!(min.version, 1);
        assert_eq!(min.windows[0].geometry, None);
        assert!(!min.windows[0].floating);
    }

    #[test]
    fn field_codes_are_stripped_and_quotes_kept() {
        assert_eq!(strip_field_codes("firefox %u"), "firefox");
        assert_eq!(strip_field_codes("code --new-window %F"), "code --new-window");
        assert_eq!(strip_field_codes("app %f %F %u %U %i %c %k --flag"), "app --flag");
        assert_eq!(strip_field_codes(r#"sh -c "echo 100%% done" %U"#), r#"sh -c "echo 100% done""#);
        assert_eq!(strip_field_codes(r#""/opt/My App/bin/app" --name "two  spaces" %u"#), r#""/opt/My App/bin/app" --name "two  spaces""#);
        assert_eq!(strip_field_codes("flatpak run --branch=stable --command=foo org.x.Foo @@u %U @@"), "flatpak run --branch=stable --command=foo org.x.Foo @@u @@");
        assert_eq!(strip_field_codes("app --file=%f"), "app --file=");
    }

    #[test]
    fn desktop_entry_main_group_only() {
        let e = parse_desktop_entry("[Desktop Entry]\nName=Foo\nExec=foo %U\nStartupWMClass=Foo-Bar\n\n[Desktop Action new]\nExec=foo --new\n");
        assert_eq!(e.exec.as_deref(), Some("foo %U"));
        assert_eq!(e.wm_class.as_deref(), Some("Foo-Bar"));
        assert!(entry_matches("foo-bar", "com.example.Foo", &e));
        assert!(entry_matches("com.example.Foo", "com.example.Foo", &DesktopEntry::default()));
        assert!(entry_matches("nautilus", "org.gnome.Nautilus", &DesktopEntry::default()));
        assert!(!entry_matches("kitty", "foot", &DesktopEntry::default()));
    }

    #[test]
    fn cmdline_is_quoted() {
        assert_eq!(cmdline_to_command(b"/usr/bin/foo\0--x\0a b\0it's\0"), r"/usr/bin/foo --x 'a b' 'it'\''s'");
    }

    #[test]
    fn plan_skips_autostart_and_groups_windows() {
        let w = |a: &str, c: &str, ws| SessionWindow { app_id: a.into(), command: c.into(), workspace: ws, ..Default::default() };
        let s = Session { windows: vec![w("firefox", "firefox", 1), w("firefox", "firefox", 2), w("discord", "env X=1 /usr/bin/discord", 3), w("kitty", "kitty", 4), w("nothing", "", 5), w("scratch-term", "foot", 9)], ..Default::default() };
        let plan = relaunch_plan(&s, &["/usr/bin/discord --start-minimized".into()], &["scratch-term".into()]);
        let ids: Vec<_> = plan.iter().map(|r| r.app_id.as_str()).collect();
        assert_eq!(ids, ["firefox", "kitty"]);
        assert_eq!(plan[0].windows.len(), 2);
    }
}
