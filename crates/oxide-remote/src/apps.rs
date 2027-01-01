//! The open windows and the installed programs, for the phone.
use std::{collections::BTreeMap, path::PathBuf};

use oxide_ipc::{Request, Response};
use oxide_remote_proto::{AppEntry, Window};

pub fn windows() -> Vec<Window> {
    let Ok(Response::State { state }) = oxide_ipc::call(&Request::GetState) else { return vec![] };
    let mut l: Vec<Window> = state
        .windows
        .iter()
        .filter(|w| w.workspace < 100)
        .map(|w| Window { id: w.uid, app: w.app_id.clone(), title: w.title.chars().take(200).collect(), workspace: w.workspace, focused: w.focused })
        .collect();
    l.sort_by_key(|w| w.workspace);
    l
}

pub fn close(uid: &str) -> Result<(), String> {
    let uid: u64 = uid.parse().map_err(|_| "no window")?;
    match oxide_ipc::call(&Request::WindowOp { uid, op: "close".into(), workspace: None, rect: None }) {
        Ok(Response::Error { message }) => Err(message),
        Ok(_) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let sys = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::iter::once(data.clone())
        .chain(sys.split(':').map(PathBuf::from))
        .chain([data.join("flatpak/exports/share"), PathBuf::from("/var/lib/flatpak/exports/share")])
        .map(|d| d.join("applications"))
        .collect()
}

struct Entry {
    name: String,
    exec: String,
    terminal: bool,
}

/// One .desktop file; None: not for a menu.
fn parse(text: &str) -> Option<Entry> {
    let (mut here, mut name, mut exec, mut terminal, mut app) = (false, None, None, false, false);
    for l in text.lines() {
        if l.starts_with('[') {
            here = l.trim() == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = l.split_once('=').filter(|_| here) else { continue };
        let v = v.trim();
        match k.trim() {
            "Type" => app = v == "Application",
            "Name" => name = Some(v.to_string()),
            "Exec" => exec = Some(v.to_string()),
            "Terminal" => terminal = v == "true",
            "NoDisplay" | "Hidden" if v == "true" => return None,
            _ => {}
        }
    }
    // the field codes (%U, %f, ...) stand for files: there are none
    let exec = exec?.split(' ').filter(|w| !(w.len() == 2 && w.starts_with('%'))).collect::<Vec<_>>().join(" ");
    (app && !exec.is_empty()).then_some(Entry { name: name?, exec, terminal })
}

fn all() -> BTreeMap<String, Option<Entry>> {
    let mut m = BTreeMap::new();
    for d in dirs() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let id = f.file_name().to_string_lossy().to_string();
            // the first folder wins: a user's own file replaces the system's
            if let Some(id) = id.strip_suffix(".desktop").filter(|id| !m.contains_key(*id)) {
                m.insert(id.to_string(), std::fs::read_to_string(f.path()).ok().and_then(|t| parse(&t)));
            }
        }
    }
    m
}

pub fn list() -> Vec<AppEntry> {
    let mut l: Vec<AppEntry> = all().into_iter().filter_map(|(id, e)| e.map(|e| AppEntry { id, name: e.name.chars().take(80).collect() })).collect();
    l.sort_by_key(|a| a.name.to_lowercase());
    l.truncate(600);
    l
}

/// Start an installed program by its id (never a command from the phone).
pub fn start(id: &str) -> Result<(), String> {
    let e = all().remove(id).flatten().ok_or("this program is not installed")?;
    let cmd = if e.terminal { format!("oxide-ctl terminal {}", e.exec) } else { e.exec };
    crate::actions::start(&cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_entry() {
        let e = parse("[Desktop Entry]\nType=Application\nName=Files\nName[nl]=Bestanden\nExec=nautilus --new-window %U\n[Desktop Action x]\nExec=rm\nName=Other\n").unwrap();
        assert_eq!((e.name.as_str(), e.exec.as_str(), e.terminal), ("Files", "nautilus --new-window", false));
        assert!(parse("[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n").is_none());
        assert!(parse("[Desktop Entry]\nType=Link\nName=X\n").is_none());
    }
}
