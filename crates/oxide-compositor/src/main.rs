mod anim;
mod autotheme;
mod confwatch;
mod power;
mod protocols;
mod updates;
mod wallpaper;
mod groups;
mod overview;
mod telemetry;
mod blur;
mod cursor;
mod desktop;
mod pad;
mod drm;
mod displays;
mod handlers;
mod inject;
mod input;
mod lock;
mod ipc;
mod render;
mod screencopy;
mod toplevel_mgmt;
mod ext_workspace;
mod shell;
mod shaders;
mod state;
mod tabs;
mod winit;
mod wm;
mod xwayland;
mod zoom;

use tracing::{error, warn};

fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let to_file = !std::env::args().any(|a| a == "--winit")
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
        && std::env::var_os("DISPLAY").is_none();
    // on a TTY the terminal is not useful for logs: write to a file instead
    let log_file = to_file
        .then(|| {
            let dir = std::env::var_os("XDG_CACHE_HOME")
                .map(std::path::PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?
                .join("oxide");
            std::fs::create_dir_all(&dir).ok()?;
            std::fs::File::create(dir.join("oxide.log")).ok()
        })
        .flatten();
    match log_file {
        Some(f) => tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(std::sync::Mutex::new(f)).init(),
        None => tracing_subscriber::fmt().with_env_filter(filter).init(),
    }
    std::panic::set_hook(Box::new(|info| tracing::error!("panic: {info}")));

    // `oxide --safe-mode` (oxide-session starts it after repeated crashes): the default settings, no autostart, nothing saved
    if std::env::args().any(|a| a == "--safe-mode") {
        std::env::set_var("OXIDE_SAFE", "1");
        warn!("safe mode: default settings, nothing is saved");
    }
    // `oxide --console` (the "Oxide Console" login session): the console is the desktop, programs open fullscreen
    if std::env::args().any(|a| a == "--console") {
        std::env::set_var("OXIDE_CONSOLE", "1");
    }
    let mut config = oxide_config::Config::load().unwrap_or_else(|e| {
        warn!("cannot load config ({e}); using defaults");
        oxide_config::Config::default()
    });

    if std::env::var_os("OXIDE_CONSOLE").is_some() {
        config.desktop.console = true;
    }
    let nested = std::env::args().any(|a| a == "--winit")
        || (!std::env::args().any(|a| a == "--drm")
            && (std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()));
    let res = if nested { winit::run(config) } else { drm::run(config) };
    if let Err(e) = res {
        error!("fatal: {e}");
        eprintln!("oxide: fatal: {e}");
        std::process::exit(1);
    }
}
