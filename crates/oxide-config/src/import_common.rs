//! What every config importer (Hyprland, sway / i3, niri) shares: the result type, small value helpers, where each
//! program keeps its config, and one entry point that picks the right reader for a file.
use std::path::{Path, PathBuf};

use crate::{risk::RiskReport, Config, Dir};

/// Result of an import: the config plus lines that could not be mapped.
pub struct Imported {
    pub config: Config,
    pub skipped: Vec<String>,
}

/// The programs Oxide can import a config from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Hyprland,
    Sway,
    I3,
    Niri,
}

impl Source {
    pub const ALL: [Source; 4] = [Source::Hyprland, Source::Sway, Source::I3, Source::Niri];

    pub fn parse(s: &str) -> Option<Source> {
        match s.to_ascii_lowercase().as_str() {
            "hyprland" | "hypr" => Some(Source::Hyprland),
            "sway" => Some(Source::Sway),
            "i3" => Some(Source::I3),
            "niri" => Some(Source::Niri),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Source::Hyprland => "Hyprland",
            Source::Sway => "sway",
            Source::I3 => "i3",
            Source::Niri => "niri",
        }
    }

    /// Where the program keeps its config, most likely first. Hyprland 0.57+ only reads `hyprland.lua`, so that wins.
    pub fn default_paths(self) -> Vec<PathBuf> {
        let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
        let xdg = std::env::var("XDG_CONFIG_HOME").ok().filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
        match self {
            Source::Hyprland => vec![xdg.join("hypr/hyprland.lua"), xdg.join("hypr/hyprland.conf")],
            Source::Sway => vec![xdg.join("sway/config")],
            Source::I3 => vec![xdg.join("i3/config"), home.join(".i3/config")],
            Source::Niri => vec![xdg.join("niri/config.kdl")],
        }
    }

    /// The first config file of this program that exists.
    pub fn find(self) -> Option<PathBuf> {
        self.default_paths().into_iter().find(|p| p.is_file())
    }

    /// Read `text` (the contents of `path`) with the right importer.
    pub fn import(self, path: &Path, text: &str) -> Imported {
        match self {
            Source::Hyprland if path.extension().is_some_and(|e| e == "lua") => crate::import_hyprlua::import(text),
            Source::Hyprland => crate::hyprland::import(text),
            Source::Sway | Source::I3 => crate::import_sway::import(text),
            Source::Niri => crate::import_niri::import(text),
        }
    }
}

/// Every program whose config file exists on this machine, with that file.
pub fn detect() -> Vec<(Source, PathBuf)> {
    Source::ALL.iter().filter_map(|s| s.find().map(|p| (*s, p))).collect()
}

/// Read and convert `path` (or the program's usual config file when `path` is None).
pub fn import_file(source: Source, path: Option<&Path>) -> Result<(PathBuf, Imported), String> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => source.find().ok_or_else(|| {
            let tried: Vec<String> = source.default_paths().iter().map(|p| p.display().to_string()).collect();
            format!("no {} config found (looked for {})", source.name(), tried.join(", "))
        })?,
    };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let imported = source.import(&path, &text);
    Ok((path, imported))
}

/// What writing `new` over `current` would start running: commands at login, keys bound to commands, environment.
/// Every importer goes through this before anything is saved.
pub fn risks(current: &Config, new: &Config) -> RiskReport {
    let mut rep = RiskReport::default();
    crate::risk::config_risks(current, new, &mut rep);
    rep
}

/// A default config without the parts an import replaces (binds, startup commands, monitors, rules).
pub(crate) fn empty_config() -> Config {
    let mut cfg = Config::default();
    cfg.binds.clear();
    cfg.mouse_binds.clear();
    cfg.exec_once.clear();
    cfg.monitors.clear();
    cfg.rules.clear();
    cfg
}

pub(crate) fn boolean(v: &str) -> bool {
    matches!(v.trim().trim_matches('"').to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1" | "enable" | "enabled" | "#true")
}

pub(crate) fn dir(s: &str) -> Option<Dir> {
    match s.trim().to_ascii_lowercase().as_str() {
        "l" | "left" => Some(Dir::Left),
        "r" | "right" => Some(Dir::Right),
        "u" | "up" | "t" | "top" => Some(Dir::Up),
        "d" | "down" | "b" | "bottom" => Some(Dir::Down),
        _ => None,
    }
}

/// Modifier names of every importer (Hyprland `SUPER SHIFT`, i3 `Mod4+Shift`, niri `Mod+Ctrl`) to Oxide's `SUPER+SHIFT`.
pub(crate) fn mods(s: &str) -> String {
    s.split(|c: char| c == '+' || c.is_whitespace())
        .filter(|m| !m.is_empty())
        .map(|m| match m.to_ascii_uppercase().as_str() {
            "SUPER" | "WIN" | "MOD4" | "LOGO" | "MOD" => "SUPER",
            "CTRL" | "CONTROL" => "CTRL",
            "ALT" | "MOD1" => "ALT",
            "SHIFT" => "SHIFT",
            _ => "",
        })
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join("+")
}

/// True when every part of a `A+B+C` modifier list is a modifier Oxide knows.
pub(crate) fn all_mods_known(parts: &[&str]) -> bool {
    parts.iter().all(|p| !mods(p).is_empty())
}

/// `^(org\.gnome\.Calculator)$` -> `org.gnome.Calculator`: Oxide matches app ids and titles as plain text.
pub(crate) fn plain_pattern(p: &str) -> String {
    let p = p.trim().trim_start_matches('^').trim_end_matches('$');
    let p = p.strip_prefix('(').and_then(|q| q.strip_suffix(')')).unwrap_or(p);
    p.replace("\\.", ".").replace("\\-", "-")
}

/// Join a program and its arguments into one shell command, quoting where needed.
pub(crate) fn shell_join(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c)) {
                a.clone()
            } else {
                format!("'{}'", a.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A hex color in the forms the configs use (`#rgb`, `#rrggbb`, `#rrggbbaa`) as Oxide's `#rrggbb[aa]`.
pub(crate) fn hex_color(v: &str) -> Option<String> {
    let h = v.trim().trim_matches('"').strip_prefix('#')?;
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match h.len() {
        3 => Some(format!("#{}", h.chars().flat_map(|c| [c, c]).collect::<String>())),
        6 | 8 => Some(format!("#{}", h.to_ascii_lowercase())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(mods("Mod4+Shift"), "SUPER+SHIFT");
        assert_eq!(mods("Mod+Ctrl"), "SUPER+CTRL");
        assert_eq!(plain_pattern("^(org\\.gnome\\.Calculator)$"), "org.gnome.Calculator");
        assert_eq!(shell_join(&["sh".into(), "-c".into(), "echo hi".into()]), "sh -c 'echo hi'");
        assert_eq!(hex_color("#7FC8FF"), Some("#7fc8ff".into()));
        assert_eq!(Source::parse("I3"), Some(Source::I3));
    }
}
