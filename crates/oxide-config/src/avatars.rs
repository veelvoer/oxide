//! The avatars of the desktop mascot (the assistant draws them itself, or makes one from a photo): where they are kept, and how
//! they are listed, worn, renamed and deleted. Used by Settings and by the assistant's `avatar` tool.
//!
//! Every avatar has a manifest `<name>.json` in `~/.config/oxide/avatars/` and the pictures it names (files carry a time stamp,
//! so a changed avatar is a new file and the shell never shows a cached one).
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub fn dir() -> PathBuf {
    crate::Config::path().with_file_name("avatars")
}

fn companion_path() -> PathBuf {
    crate::Config::path().with_file_name("companion.json")
}

/// Letters, digits, `-` and `_` (at most 32): what a name is made into.
pub fn clean_name(n: &str) -> Option<String> {
    let n: String = n.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let n = n.trim_matches('-').to_string();
    (!n.is_empty() && n.len() <= 32).then_some(n)
}

/// The names of all avatars, sorted.
pub fn names() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir()).map(|rd| rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".json").map(str::to_string)).collect()).unwrap_or_default();
    v.sort();
    v
}

pub fn read(name: &str) -> Option<Value> {
    std::fs::read_to_string(dir().join(format!("{name}.json"))).ok().and_then(|t| serde_json::from_str(&t).ok())
}

pub fn write(name: &str, m: &Value) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    std::fs::write(dir().join(format!("{name}.json")), serde_json::to_string_pretty(m).unwrap_or_default()).map_err(|e| e.to_string())
}

/// The avatar in use ("" = the original robot).
pub fn current() -> String {
    std::fs::read_to_string(companion_path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["avatar"].as_str().map(str::to_string)).unwrap_or_default()
}

/// Wear `name` ("" = the original robot): the shell reads it from companion.json at once.
pub fn set_current(name: &str) -> Result<(), String> {
    let path = companion_path();
    let mut cur: Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    cur["avatar"] = json!(name);
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    std::fs::write(&path, serde_json::to_string_pretty(&cur).unwrap_or_default()).map_err(|e| e.to_string())
}

/// Every file an avatar's manifest names.
fn files_of(m: &Value) -> Vec<String> {
    let mut out: Vec<String> = m["files"].as_object().map(|o| o.values().filter_map(|f| f.as_str().map(str::to_string)).collect()).unwrap_or_default();
    if let Some(p) = m["photo"].as_str() {
        out.push(p.to_string());
    }
    out.sort();
    out.dedup();
    out
}

pub fn delete(name: &str) -> Result<(), String> {
    let name = clean_name(name).ok_or("which avatar?")?;
    if let Some(m) = read(&name) {
        for f in files_of(&m) {
            let _ = std::fs::remove_file(dir().join(f));
        }
    }
    let _ = std::fs::remove_file(dir().join(format!("{name}.json")));
    if current() == name {
        set_current("")?;
    }
    Ok(())
}

pub fn rename(old: &str, new: &str) -> Result<String, String> {
    let old = clean_name(old).ok_or("which avatar?")?;
    let new = clean_name(new).ok_or("the new name: letters, digits, - and _ (32 at most)")?;
    if old == new {
        return Ok(new);
    }
    if names().contains(&new) {
        return Err(format!("there is already an avatar called {new}"));
    }
    let mut m = read(&old).ok_or_else(|| format!("no avatar called {old}"))?;
    m["name"] = json!(new);
    write(&new, &m)?;
    let _ = std::fs::remove_file(dir().join(format!("{old}.json")));
    if current() == old {
        set_current(&new)?;
    }
    Ok(new)
}

/// Make an avatar from a photo: it is copied next to the others and comes alive (breathing, swaying, blinking, a mouth that moves
/// while it talks). `shape` is circle, rounded or square; `anim` is gentle (breathing and swaying), alive (also blinking and
/// talking) or none; `eyes` and `mouth` are where they are in the picture, as fractions [x, y, w, h].
pub fn from_photo(name: &str, src: &str, shape: &str, anim: &str, eyes: Option<[f64; 4]>, mouth: Option<[f64; 4]>) -> Result<String, String> {
    let name = clean_name(name).ok_or("name: letters, digits, - and _ (32 at most)")?;
    let src = if let Some(rest) = src.strip_prefix("~/") { std::env::var_os("HOME").map(|h| PathBuf::from(h).join(rest)).unwrap_or_else(|| PathBuf::from(src)) } else { PathBuf::from(src.strip_prefix("file://").unwrap_or(src)) };
    let ext = src.extension().and_then(|e| e.to_str()).map(str::to_lowercase).unwrap_or_default();
    if !["png", "jpg", "jpeg", "webp", "bmp"].contains(&ext.as_str()) {
        return Err("the photo must be a png, jpg, webp or bmp file".into());
    }
    let meta = std::fs::metadata(&src).map_err(|_| format!("cannot read {}", src.display()))?;
    if meta.len() > 16 * 1024 * 1024 {
        return Err("the photo is too big (16 MB at most)".into());
    }
    let shape = if ["circle", "rounded", "square"].contains(&shape) { shape } else { "circle" };
    let anim = if ["gentle", "alive", "none"].contains(&anim) { anim } else { "alive" };
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let file = format!("{name}-{stamp}.{ext}");
    std::fs::copy(&src, dir().join(&file)).map_err(|e| e.to_string())?;
    // a photo of the same name that was there before goes
    if let Some(old) = read(&name) {
        for f in files_of(&old) {
            let _ = std::fs::remove_file(dir().join(f));
        }
    }
    let m = json!({
        "name": name, "kind": "photo", "photo": file, "files": {"default": file},
        "shape": shape, "anim": anim, "hands": false, "scale": 1.0, "parts": [],
        "eyes": eyes.unwrap_or([0.2, 0.32, 0.6, 0.12]), "mouth": mouth.unwrap_or([0.33, 0.6, 0.34, 0.13]),
    });
    write(&name, &m)?;
    Ok(name)
}
