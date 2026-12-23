//! Which xdg-desktop-portal backends serve an Oxide session: screen sharing and screenshots go to
//! xdg-desktop-portal-wlr (it uses Oxide's wlr-screencopy), the rest (file chooser, settings...) to gtk, kde or gnome.
use std::path::{Path, PathBuf};

/// First line of the files Oxide writes: while it is there Oxide keeps the file up to date; delete it to keep your edits.
pub const MARKER: &str = "# Written by Oxide: delete this line to keep your own edits.";

/// The portals.conf Oxide wrote before it knew about screen sharing (upgraded in place).
const LEGACY_CONF: &str = "[preferred]\ndefault=gtk\n";

fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut v = vec![home];
    v.extend(dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    if !v.iter().any(|d| d == Path::new("/usr/share")) {
        v.push("/usr/share".into());
    }
    v
}

/// Is the portal backend `name` (gtk, wlr, kde, gnome...) installed? (its `<name>.portal` file is what
/// xdg-desktop-portal itself looks for)
pub fn backend_installed(name: &str) -> bool {
    data_dirs().iter().any(|d| d.join(format!("xdg-desktop-portal/portals/{name}.portal")).is_file())
        || (name == "wlr" && helper_binary("xdg-desktop-portal-wlr").is_some())
}

/// A helper that lives in libexec rather than on PATH.
pub fn helper_binary(name: &str) -> Option<PathBuf> {
    ["/usr/libexec", "/usr/lib", "/usr/lib64", "/usr/local/libexec", "/usr/local/lib", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/usr/bin"]
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
}

/// The xdg-desktop-portal service itself.
pub fn portal_installed() -> bool {
    helper_binary("xdg-desktop-portal").is_some()
        || data_dirs().iter().any(|d| d.join("dbus-1/services/org.freedesktop.portal.Desktop.service").is_file())
}

/// The backend for everything but screen sharing: the first of gtk, kde, gnome that is installed (gtk when none is).
pub fn general_backend(installed: impl Fn(&str) -> bool) -> &'static str {
    ["gtk", "kde", "gnome"].into_iter().find(|b| installed(b)).unwrap_or("gtk")
}

/// `oxide-portals.conf` for the backends that are installed.
pub fn portals_conf(installed: impl Fn(&str) -> bool) -> String {
    let mut s = format!("{MARKER}\n[preferred]\ndefault={}\n", general_backend(&installed));
    if installed("wlr") {
        s.push_str("org.freedesktop.impl.portal.ScreenCast=wlr\norg.freedesktop.impl.portal.Screenshot=wlr\n");
    }
    s
}

/// The xdg-desktop-portal-wlr config: how the screen to share is chosen. slurp (click a screen) when installed, else
/// a dmenu-style menu (wofi, fuzzel, rofi, bemenu), else the focused screen, asked from Oxide (`oxide-ctl focused-output`).
/// `ctl` is how the portal (started by D-Bus, with its own PATH) finds oxide-ctl: best an absolute path.
pub fn wlr_conf(have: impl Fn(&str) -> bool, ctl: &str) -> String {
    let (kind, cmd) = if have("slurp") {
        ("simple", "slurp -f %o -or".to_string())
    } else if have("wofi") {
        ("dmenu", "wofi -d -n --prompt 'Share which screen?'".into())
    } else if have("fuzzel") {
        ("dmenu", "fuzzel --dmenu --prompt 'Share which screen? '".into())
    } else if have("rofi") {
        ("dmenu", "rofi -dmenu -p 'Share which screen?'".into())
    } else if have("bemenu") {
        ("dmenu", "bemenu -p 'Share which screen?'".into())
    } else {
        ("simple", format!("{ctl} focused-output"))
    };
    format!("{MARKER}\n[screencast]\nchooser_type={kind}\nchooser_cmd={cmd}\nmax_fps=60\n")
}

/// May Oxide (re)write a file that holds `current` (None: it does not exist)?
pub fn may_write(current: Option<&str>) -> bool {
    match current {
        None => true,
        Some(t) => t.starts_with(MARKER) || t == LEGACY_CONF,
    }
}

fn find_on_path(bin: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(bin)).find(|p| p.is_file())
}

/// oxide-ctl: next to the running program (the compositor), else on PATH.
fn ctl_path() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|e| Some(e.parent()?.join("oxide-ctl")))
        .filter(|p| p.is_file())
        .or_else(|| find_on_path("oxide-ctl"))
        .map(|p| p.display().to_string())
        .filter(|p| !p.contains(char::is_whitespace))
        .unwrap_or_else(|| "oxide-ctl".into())
}

/// Write `~/.config/xdg-desktop-portal/oxide-portals.conf` and `~/.config/xdg-desktop-portal-wlr/oxide` (read by
/// xdg-desktop-portal-wlr when XDG_CURRENT_DESKTOP=oxide, so other sessions keep their own `config`), unless you took
/// them over. Returns whether anything changed.
pub fn write_configs(config_home: &Path) -> bool {
    let mut changed = false;
    let files = [
        (config_home.join("xdg-desktop-portal/oxide-portals.conf"), portals_conf(backend_installed)),
        (config_home.join("xdg-desktop-portal-wlr/oxide"), wlr_conf(|b| find_on_path(b).is_some(), &ctl_path())),
    ];
    for (path, want) in files {
        let cur = std::fs::read_to_string(&path).ok();
        if cur.as_deref() == Some(want.as_str()) || !may_write(cur.as_deref()) {
            continue;
        }
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        changed |= std::fs::write(&path, want).is_ok();
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_sharing_goes_to_wlr_when_installed() {
        let c = portals_conf(|b| b == "gtk" || b == "wlr");
        assert!(c.contains("default=gtk\n"));
        assert!(c.contains("ScreenCast=wlr"));
        assert!(c.contains("Screenshot=wlr"));
        let c = portals_conf(|b| b == "kde");
        assert!(c.contains("default=kde\n") && !c.contains("wlr"));
        assert!(portals_conf(|_| false).contains("default=gtk\n"));
    }

    #[test]
    fn chooser_falls_back_to_the_focused_screen() {
        assert!(wlr_conf(|b| b == "slurp" || b == "wofi", "oxide-ctl").contains("chooser_type=simple\nchooser_cmd=slurp -f %o -or"));
        assert!(wlr_conf(|b| b == "wofi", "oxide-ctl").contains("chooser_type=dmenu\nchooser_cmd=wofi"));
        assert!(wlr_conf(|_| false, "/usr/bin/oxide-ctl").contains("chooser_type=simple\nchooser_cmd=/usr/bin/oxide-ctl focused-output"));
    }

    #[test]
    fn user_files_are_left_alone() {
        assert!(may_write(None));
        assert!(may_write(Some("[preferred]\ndefault=gtk\n")));
        assert!(may_write(Some(&portals_conf(|_| true))));
        assert!(!may_write(Some("[preferred]\ndefault=kde\n")));
    }
}
