//! Helpers that make the default shortcuts work on any distro: find a terminal or file manager that is
//! installed, call the running shell, and check what the system is missing (`oxide-ctl doctor`).
use std::process::{Command, Stdio};

fn which(bin: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(bin)).find(|p| p.is_file())
}

fn spawn(bin: &str, args: &[&str]) -> bool {
    Command::new(bin).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

/// Terminals in the order Oxide prefers them; `$TERMINAL` wins when it is set and installed.
const TERMINALS: &[&str] = &["kitty", "foot", "alacritty", "wezterm", "ghostty", "gnome-terminal", "konsole", "xfce4-terminal", "tilix", "xterm"];

pub fn terminal_bin() -> Option<String> {
    if let Some(t) = std::env::var("TERMINAL").ok().filter(|t| !t.is_empty() && which(t.split_whitespace().next().unwrap_or("")).is_some()) {
        return Some(t);
    }
    TERMINALS.iter().find(|t| which(t).is_some()).map(|t| t.to_string())
}

/// `oxide-ctl terminal [command...]`: open a terminal (running a command when given).
pub fn terminal(args: &[String]) -> ! {
    let Some(t) = terminal_bin() else {
        eprintln!("no terminal found: install kitty, foot, alacritty or another one (see `oxide-ctl doctor`)");
        std::process::exit(1)
    };
    let mut parts = t.split_whitespace();
    let bin = parts.next().unwrap_or("xterm").to_string();
    let mut cmd = Command::new(&bin);
    cmd.args(parts);
    if !args.is_empty() {
        // -e works for nearly all of them; gnome-terminal wants --
        if bin == "gnome-terminal" {
            cmd.arg("--");
        } else {
            cmd.arg("-e");
        }
        cmd.args(args);
    }
    let ok = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok();
    std::process::exit(if ok { 0 } else { 1 })
}

/// `oxide-ctl files`: a terminal file manager when there is one, else the desktop's file manager on $HOME.
pub fn files() -> ! {
    for tui in ["yazi", "ranger", "lf", "nnn", "mc"] {
        if which(tui).is_some() && terminal_bin().is_some() {
            terminal(&[tui.to_string()]);
        }
    }
    for gui in ["nautilus", "dolphin", "thunar", "pcmanfm", "nemo", "caja"] {
        if which(gui).is_some() && spawn(gui, &[]) {
            std::process::exit(0)
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    std::process::exit(if spawn("xdg-open", &[&home]) { 0 } else { 1 })
}

/// `oxide-ctl ipc <target> <function> [args]`: call a function of the running shell (e.g. `ipc shell toggleControl`).
/// Works with whatever shell is active; quietly does nothing when none is running.
pub fn ipc(args: &[String]) -> ! {
    let link = oxide_config::active_shell_link();
    // the assistant is a program of its own next to the shell (assistant.qml), so reloading the shell does not close it
    let assistant = link.join("assistant.qml");
    let target = if args.first().is_some_and(|t| t == "ai" || t == "companion") && assistant.exists() { assistant.clone() } else { link };
    let call = |target: &std::path::Path| {
        Command::new("quickshell")
            .arg("-p")
            .arg(target)
            .args(["ipc", "call"])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    let mut ok = call(&target);
    if !ok && target == assistant {
        // not running (it was never started, or it was closed): start it and ask again
        start_assistant();
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            if call(&target) {
                ok = true;
                break;
            }
        }
    }
    std::process::exit(if ok { 0 } else { 1 })
}

/// Start the assistant next to the shell (when this shell has one and it is not running yet).
pub fn start_assistant() {
    let assistant = oxide_config::active_shell_link().join("assistant.qml");
    if !assistant.exists() {
        return;
    }
    let mut c = Command::new("quickshell");
    if let Ok(p) = std::env::join_paths(oxide_config::qml_dirs().into_iter().filter(|d| d.is_dir())) {
        c.env("QML_IMPORT_PATH", p);
    }
    let _ = c.arg("-n").arg("-p").arg(&assistant).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

struct Check {
    what: &'static str,
    needed_for: &'static str,
    bins: &'static [&'static str],
    /// package names: (apt, dnf, pacman)
    pkg: (&'static str, &'static str, &'static str),
    required: bool,
}

const CHECKS: &[Check] = &[
    Check { what: "Quickshell", needed_for: "the bar, launcher and panels", bins: &["quickshell"], pkg: ("quickshell (see docs)", "quickshell", "quickshell"), required: true },
    Check { what: "A terminal", needed_for: "Super+Q", bins: &["kitty", "foot", "alacritty", "wezterm", "ghostty", "gnome-terminal", "konsole", "xterm"], pkg: ("kitty", "kitty", "kitty"), required: true },
    Check { what: "Xwayland", needed_for: "older X11 apps", bins: &["Xwayland"], pkg: ("xwayland", "xorg-x11-server-Xwayland", "xorg-xwayland"), required: false },
    Check { what: "grim + slurp", needed_for: "screenshots (Print)", bins: &["grim", "slurp"], pkg: ("grim slurp", "grim slurp", "grim slurp"), required: false },
    Check { what: "wf-recorder", needed_for: "recording the screen (Shift+Print)", bins: &["wf-recorder"], pkg: ("wf-recorder", "wf-recorder", "wf-recorder"), required: false },
    Check { what: "satty or swappy", needed_for: "drawing on a screenshot", bins: &["satty", "swappy"], pkg: ("swappy", "swappy", "satty"), required: false },
    Check { what: "wl-clipboard", needed_for: "clipboard history and copying screenshots", bins: &["wl-copy", "wl-paste"], pkg: ("wl-clipboard", "wl-clipboard", "wl-clipboard"), required: false },
    Check { what: "PipeWire (wpctl) or PulseAudio (pactl)", needed_for: "volume keys and sound settings", bins: &["wpctl", "pactl"], pkg: ("wireplumber", "wireplumber", "wireplumber"), required: false },
    Check { what: "brightnessctl", needed_for: "brightness keys", bins: &["brightnessctl"], pkg: ("brightnessctl", "brightnessctl", "brightnessctl"), required: false },
    Check { what: "playerctl", needed_for: "media keys", bins: &["playerctl"], pkg: ("playerctl", "playerctl", "playerctl"), required: false },
    Check { what: "NetworkManager (nmcli)", needed_for: "the Wi-Fi page and tile", bins: &["nmcli"], pkg: ("network-manager", "NetworkManager", "networkmanager"), required: false },
    Check { what: "BlueZ (bluetoothctl)", needed_for: "the Bluetooth page and tile", bins: &["bluetoothctl"], pkg: ("bluez", "bluez", "bluez"), required: false },
    Check { what: "A polkit agent", needed_for: "apps that ask for admin rights", bins: &["polkit-kde-authentication-agent-1", "lxqt-policykit-agent", "polkit-gnome-authentication-agent-1", "hyprpolkitagent"], pkg: ("policykit-1-gnome", "polkit-gnome", "polkit-gnome"), required: false },
];

/// `oxide-ctl doctor`: what works, what is missing and how to install it.
pub fn doctor() -> ! {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let id_like = os.lines().filter(|l| l.starts_with("ID=") || l.starts_with("ID_LIKE=")).collect::<Vec<_>>().join(" ").to_lowercase();
    let family = if id_like.contains("debian") || id_like.contains("ubuntu") {
        "apt"
    } else if id_like.contains("fedora") || id_like.contains("rhel") || id_like.contains("suse") {
        "dnf"
    } else if id_like.contains("arch") {
        "pacman"
    } else {
        "other"
    };
    println!("Oxide doctor ({} family)\n", family);
    let mut missing_required = false;
    for c in CHECKS {
        let found: Vec<&str> = c.bins.iter().copied().filter(|b| which(b).is_some()).collect();
        // the "grim + slurp" style entries need all binaries, the "or" style any one
        let ok = if c.what.contains('+') { found.len() == c.bins.len() } else { !found.is_empty() };
        if ok {
            println!("  ok       {:<42} {}", c.what, found.join(", "));
        } else {
            let hint = match family {
                "apt" => format!("sudo apt install {}", c.pkg.0),
                "dnf" => format!("sudo dnf install {}", c.pkg.1),
                "pacman" => format!("sudo pacman -S {}", c.pkg.2),
                _ => format!("install: {}", c.pkg.1),
            };
            println!("  {}  {:<42} needed for {}\n           {hint}", if c.required { "MISSING" } else { "missing" }, c.what, c.needed_for);
            missing_required |= c.required;
        }
    }
    portal_checks(family);
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    println!("\n  session   {}", if session.is_empty() { "(not in a graphical session)" } else { &session });
    println!("  config    {}", oxide_config::Config::path().display());
    println!("  shell     {}", oxide_config::active_shell_link().display());
    let ok = oxide_ipc::call(&oxide_ipc::Request::GetState).is_ok();
    println!("  running   {}", if ok { "yes, Oxide answers" } else { "no (start Oxide to check the rest)" });
    println!("\nMissing optional tools only switch off the feature named next to them.");
    std::process::exit(if missing_required { 1 } else { 0 })
}

/// The portals live in libexec, not on PATH: checked by their files. Screen sharing needs all three.
fn portal_checks(family: &str) {
    let hint = |apt: &str, dnf: &str, pacman: &str| match family {
        "apt" => format!("sudo apt install {apt}"),
        "dnf" => format!("sudo dnf install {dnf}"),
        "pacman" => format!("sudo pacman -S {pacman}"),
        _ => format!("install: {dnf}"),
    };
    let line = |ok: bool, what: &str, detail: &str, install: String| {
        if ok {
            println!("  ok       {what:<42} {detail}");
        } else {
            println!("  missing  {what:<42} needed for {detail}\n           {install}");
        }
    };
    let general = ["gtk", "kde", "gnome"].into_iter().find(|b| oxide_config::portals::backend_installed(b));
    line(oxide_config::portals::portal_installed(), "xdg-desktop-portal", "screen sharing, file pickers, dark mode in apps", hint("xdg-desktop-portal", "xdg-desktop-portal", "xdg-desktop-portal"));
    line(general.is_some(), "A portal backend (gtk, kde or gnome)", general.unwrap_or("file pickers and app settings (Flatpak, Electron)"), hint("xdg-desktop-portal-gtk", "xdg-desktop-portal-gtk", "xdg-desktop-portal-gtk"));
    let wlr = oxide_config::portals::backend_installed("wlr");
    line(wlr, "xdg-desktop-portal-wlr", if wlr { "wlr" } else { "screen sharing (browsers, Discord, OBS, Zoom show no screens without it)" }, hint("xdg-desktop-portal-wlr", "xdg-desktop-portal-wlr", "xdg-desktop-portal-wlr"));
    let pw_socket = std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|d| std::path::Path::new(&d).join("pipewire-0").exists());
    let pw = pw_socket || Command::new("pgrep").args(["-x", "pipewire"]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    line(pw, "PipeWire running", if pw { "yes" } else { "screen sharing (the picture goes through PipeWire) and sound" }, format!("{}; then: systemctl --user enable --now pipewire wireplumber", hint("pipewire wireplumber", "pipewire wireplumber", "pipewire wireplumber")));
    if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d != "oxide") {
        println!("  note     XDG_CURRENT_DESKTOP is not \"oxide\": the portals do not read oxide-portals.conf");
    }
}

/// `oxide-ctl session save|show|clear`: the session restored at login (`desktop.restore_session`).
pub fn session(cmd: &str) -> ! {
    use oxide_config::session;
    match cmd {
        "save" => {
            let windows = match oxide_ipc::call(&oxide_ipc::Request::GetState) {
                Ok(oxide_ipc::Response::State { state }) => state.windows,
                _ => {
                    eprintln!("Oxide is not answering");
                    std::process::exit(1)
                }
            };
            let cfg = oxide_config::Config::load().unwrap_or_default();
            let scratch: Vec<String> = cfg.scratchpads.iter().flat_map(|s| s.apps.iter().map(|a| a.app_id.clone())).collect();
            let mut cache = std::collections::HashMap::<String, String>::new();
            let windows = windows
                .into_iter()
                .filter(|w| !w.app_id.is_empty() && w.workspace > 0 && w.workspace < oxide_config::SPECIAL_WS)
                .filter(|w| !["org.quickshell", "quickshell", "oxide-wallpaper"].contains(&w.app_id.as_str()) && !scratch.iter().any(|s| s.eq_ignore_ascii_case(&w.app_id)))
                .map(|w| {
                    let command = cache.entry(w.app_id.clone()).or_insert_with(|| session::relaunch_command(&w.app_id, None)).clone();
                    session::SessionWindow { geometry: w.floating.then_some(w.target), app_id: w.app_id, title: w.title, workspace: w.workspace, floating: w.floating, fullscreen: w.fullscreen, command }
                })
                .collect();
            let s = session::Session { saved_at: session::now(), windows, ..Default::default() };
            match session::save(&s) {
                Ok(()) => println!("saved {} windows to {}", s.windows.len(), session::path().display()),
                Err(e) => {
                    eprintln!("cannot save: {e}");
                    std::process::exit(1)
                }
            }
            if !cfg.desktop.restore_session {
                println!("note: desktop.restore_session is off, nothing is reopened at login (Settings > Desktop > Reopen programs at login)");
            }
        }
        "show" => match session::load() {
            Some(s) => {
                println!("{} ({} windows)", session::path().display(), s.windows.len());
                for w in &s.windows {
                    let place = match (w.floating, w.geometry) {
                        (true, Some(g)) => format!("floating {}x{} at {},{}", g[2], g[3], g[0], g[1]),
                        _ => "tiled".into(),
                    };
                    println!("  ws {:<3} {:<28} {}{}  -> {}", w.workspace, w.app_id, place, if w.fullscreen { ", fullscreen" } else { "" }, if w.command.is_empty() { "(no command: not reopened)" } else { &w.command });
                }
            }
            None => println!("no saved session ({})", session::path().display()),
        },
        _ => {
            if let Err(e) = session::clear() {
                eprintln!("cannot remove {}: {e}", session::path().display());
                std::process::exit(1)
            }
            println!("cleared");
        }
    }
    std::process::exit(0)
}

/// Print the name of the focused screen (xdg-desktop-portal-wlr's chooser when nothing better is installed).
pub fn focused_output() -> ! {
    if let Ok(oxide_ipc::Response::State { state }) = oxide_ipc::call(&oxide_ipc::Request::GetState) {
        if let Some(o) = state.outputs.iter().find(|o| o.focused).or(state.outputs.first()) {
            println!("{}", o.name);
            std::process::exit(0)
        }
    }
    std::process::exit(1)
}

/// `oxide-ctl edit-config [line]`: open oxide.toml in your editor ($VISUAL / $EDITOR; terminal editors in a terminal),
/// at the line when given.
pub fn edit_config(args: &[String]) -> ! {
    let path = oxide_config::Config::path();
    let file = path.display().to_string();
    let line = args.first().and_then(|l| l.parse::<usize>().ok());
    let editor = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_default();
    let ed = editor.split_whitespace().next().unwrap_or("").to_string();
    let name = std::path::Path::new(&ed).file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let gui = ["code", "codium", "code-oss", "zed", "subl", "gedit", "gnome-text-editor", "kate", "kwrite", "mousepad", "pluma", "xed"];
    if !ed.is_empty() && which(&ed).is_some() {
        if gui.contains(&name.as_str()) {
            let mut c = Command::new(&ed);
            match (name.as_str(), line) {
                ("code" | "codium" | "code-oss", Some(l)) => { c.args(["--goto", &format!("{file}:{l}")]); }
                ("zed" | "subl", Some(l)) => { c.arg(format!("{file}:{l}")); }
                (_, Some(l)) if matches!(name.as_str(), "gedit" | "gnome-text-editor" | "kate" | "kwrite" | "pluma" | "xed") => { c.arg(format!("+{l}")).arg(&file); }
                _ => { c.arg(&file); }
            }
            let ok = c.stdin(Stdio::null()).spawn().is_ok();
            std::process::exit(if ok { 0 } else { 1 })
        }
        // vim, nano, helix, micro, kakoune, emacs -nw ... all understand +LINE
        let mut cmd = vec![ed.clone()];
        if let Some(l) = line { cmd.push(format!("+{l}")); }
        cmd.push(file.clone());
        terminal(&cmd);
    }
    // no editor set: the first terminal editor that exists, else the desktop's text editor
    for e in ["nvim", "vim", "hx", "micro", "nano"] {
        if which(e).is_some() {
            let mut cmd = vec![e.to_string()];
            if let Some(l) = line { cmd.push(format!("+{l}")); }
            cmd.push(file.clone());
            terminal(&cmd);
        }
    }
    std::process::exit(if spawn("xdg-open", &[&file]) { 0 } else { 1 })
}
