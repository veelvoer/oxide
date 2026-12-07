//! Mods: small QML files (a bar widget, a panel, a tweak of the shell) that the assistant makes for things Settings cannot do.
//! Each lives in `~/.config/oxide/mods/<id>/` (`mod.qml` and `mod.json`) and is switched on or off with `mods.json`.
//! The shell loads the enabled ones while it runs (no reload), so a mod appears and disappears at once.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Mod {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    /// the folder that holds mod.qml
    pub dir: String,
    /// changes whenever the mod's code changes (the shell loads it again)
    pub rev: u64,
}

pub fn root() -> PathBuf {
    crate::Config::path().with_file_name("mods")
}

fn state_path() -> PathBuf {
    crate::Config::path().with_file_name("mods.json")
}

fn read_state() -> Value {
    std::fs::read_to_string(state_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}))
}

fn write_state(v: &Value) {
    let p = state_path();
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_string_pretty(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(tmp, p);
    }
}

/// A mod id is a short lowercase word with dashes: it becomes a folder name.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !id.starts_with('-')
}

pub fn list() -> Vec<Mod> {
    let state = read_state();
    let mut v = vec![];
    let Ok(rd) = std::fs::read_dir(root()) else { return v };
    for e in rd.flatten() {
        let dir = e.path();
        if !dir.join("mod.qml").exists() {
            continue;
        }
        let id = e.file_name().to_string_lossy().to_string();
        let meta: Value = std::fs::read_to_string(dir.join("mod.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
        v.push(Mod {
            name: meta["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(&id).to_string(),
            description: meta["description"].as_str().unwrap_or("").to_string(),
            enabled: state["enabled"][&id].as_bool().unwrap_or(false),
            dir: dir.display().to_string(),
            rev: state["rev"][&id].as_u64().unwrap_or(0),
            id,
        });
    }
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

pub fn set_enabled(id: &str, on: bool) {
    let mut s = read_state();
    s["enabled"][id] = json!(on);
    write_state(&s);
}

/// Make (or replace) a mod. It starts switched on.
pub fn create(id: &str, name: &str, description: &str, qml: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("the id must be lowercase letters, digits and dashes".into());
    }
    if !qml.contains("import") {
        return Err("mod.qml must be a QML file (it starts with import lines)".into());
    }
    let dir = root().join(id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("mod.qml"), qml).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("mod.json"), serde_json::to_string_pretty(&json!({"name": name, "description": description})).unwrap_or_default()).map_err(|e| e.to_string())?;
    let mut s = read_state();
    s["enabled"][id] = json!(true);
    let rev = s["rev"][id].as_u64().unwrap_or(0) + 1;
    s["rev"][id] = json!(rev);
    write_state(&s);
    Ok(())
}

pub fn remove(id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("bad id".into());
    }
    let _ = std::fs::remove_dir_all(root().join(id));
    let mut s = read_state();
    if let Some(o) = s["enabled"].as_object_mut() {
        o.remove(id);
    }
    write_state(&s);
    Ok(())
}

pub fn read_code(id: &str) -> Option<String> {
    valid_id(id).then(|| std::fs::read_to_string(root().join(id).join("mod.qml")).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert!(valid_id("clock-seconds"));
        assert!(!valid_id("../evil"));
        assert!(!valid_id("Big"));
        assert!(!valid_id(""));
    }

    #[test]
    fn make_list_toggle_remove() {
        let dir = std::env::temp_dir().join(format!("oxide-mods-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        create("hello", "Hello", "says hello", "import QtQuick\nItem {}").unwrap();
        let l = list();
        assert_eq!(l.len(), 1);
        assert!(l[0].enabled && l[0].rev == 1 && l[0].name == "Hello");
        set_enabled("hello", false);
        assert!(!list()[0].enabled);
        create("hello", "Hello", "again", "import QtQuick\nItem {}").unwrap();
        assert_eq!(list()[0].rev, 2);
        assert!(create("x y", "", "", "import QtQuick").is_err());
        remove("hello").unwrap();
        assert!(list().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
