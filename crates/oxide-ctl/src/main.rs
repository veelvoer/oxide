mod binds;
mod clip;
mod tools;
mod layouts;
mod phone;
mod update;
use oxide_config::Action;
use oxide_ipc::{call, Request, Response};

fn usage() -> ! {
    eprintln!("usage: oxide-ctl <input ...|restart-shell|subscribe|get-config|reload|unlock|lock|state|window <uid> <focus|close|...>|set <config.toml>|import <hyprland|sway|i3|niri> [file] [--write [--yes]]|dispatch <json-action>|exec <cmd>|workspace <n>|rule <app> k=v..|terminal [cmd]|files|ipc <target> <fn>|mods [list|enable|disable|remove] |preset <list|save|show|use|delete> [name] [--yes|--safe]|session <console|desktop> [--no-restart]|layout <list|save|load|delete> [name]|doctor|edit-config [line]|signal <busy|error|ok|clear> [--pid N]|default-config|binds [--json]|quit>");
    std::process::exit(2)
}

/// `oxide-ctl import <hyprland|sway|i3|niri> [file] [--write [--yes]]`: print the converted config, or write it.
/// Writing lists every command the import would run (at login, on keys) and needs --yes or a "y" on the terminal.
fn import_cmd(args: &[String]) -> ! {
    use oxide_config::import_common::{self, Source};
    let Some(source) = args.first().and_then(|s| Source::parse(s)) else {
        let found: Vec<String> = import_common::detect().iter().map(|(s, p)| format!("  {} ({})", s.name().to_lowercase(), p.display())).collect();
        eprintln!("usage: oxide-ctl import <hyprland|sway|i3|niri> [file] [--write [--yes]]");
        if !found.is_empty() {
            eprintln!("configs found on this machine:\n{}", found.join("\n"));
        }
        std::process::exit(2)
    };
    let args = &args[1..];
    let write = args.iter().any(|a| a == "--write");
    let path = args.iter().find(|a| !a.starts_with("--")).map(std::path::PathBuf::from);
    let (path, imported) = import_common::import_file(source, path.as_deref()).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    eprintln!("read {}", path.display());
    for s in &imported.skipped {
        eprintln!("skipped: {s}");
    }
    let toml = imported.config.to_toml().expect("serialize");
    if write {
        // what the import would run: commands at login, keys bound to commands, environment variables
        let current = oxide_config::Config::load().unwrap_or_default();
        let rep = import_common::risks(&current, &imported.config);
        if !rep.is_empty() {
            eprintln!("The imported configuration would run these:\n{}", rep.to_text());
            if !(args.iter().any(|a| a == "--yes") || confirm("Write it anyway?")) {
                eprintln!("nothing written (add --yes to write it)");
                std::process::exit(1)
            }
        }
        imported.config.save().expect("save config");
        eprintln!("written to {}", oxide_config::Config::path().display());
    } else {
        println!("{toml}");
    }
    std::process::exit(0)
}

/// Ask on the terminal; false when stdin is not a terminal (scripts must pass --yes).
fn confirm(question: &str) -> bool {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// `oxide-ctl preset list | save NAME | show NAME | use NAME [--yes|--safe] | delete NAME`
fn preset_cmd(a: &[String]) -> ! {
    use oxide_config::presets::{self, ApplyError, ApplyMode};
    let say = |m: String| -> ! {
        println!("{m}");
        std::process::exit(0)
    };
    let fail = |m: String| -> ! {
        eprintln!("{m}");
        std::process::exit(1)
    };
    let flag = |f: &str| a.iter().any(|x| x == f);
    // the name may hold spaces ("Before 2026-12-22 ..."): everything that is not a flag
    let name = a.iter().skip(1).filter(|x| !x.starts_with("--")).cloned().collect::<Vec<_>>().join(" ");
    let named = !name.is_empty();
    let load = |n: &str| presets::load(n).unwrap_or_else(|| fail(format!("no preset called \"{n}\"")));
    match a.first().map(String::as_str) {
        Some("list") | None => say(presets::list().iter().map(|p| p.name.clone()).collect::<Vec<_>>().join("\n")),
        Some("save") if named => match presets::save_trusted(&presets::capture(&name)) {
            Ok(()) => say(format!("saved \"{name}\"")),
            Err(e) => fail(e.to_string()),
        },
        Some("show") if named => {
            let p = load(&name);
            let (safe, rep) = presets::plan(&p);
            println!("{} ({}{})", p.name, safe.files.keys().cloned().collect::<Vec<_>>().join(", "), if p.origin == "github" { "; from GitHub, not reviewed" } else { "" });
            if presets::is_trusted(&p) {
                println!("made on this computer: applies without asking");
            }
            if rep.is_empty() {
                println!("runs nothing new and does not change the assistant's server");
            }
            print!("{}", rep.to_text());
            std::process::exit(0)
        }
        Some("use") if named => {
            let p = load(&name);
            let mode = if flag("--safe") { ApplyMode::WithoutRisky } else { ApplyMode::Everything };
            let done = |extra: &str| -> ! {
                let _ = call(&Request::Reload);
                say(format!("\"{name}\" is in use{extra}"))
            };
            match presets::apply_checked(&p, None, mode) {
                Ok(()) => done(if mode == ApplyMode::WithoutRisky { " (without commands, environment or assistant changes)" } else { "" }),
                Err(ApplyError::NeedsApproval(rep)) => {
                    eprintln!("\"{name}\" would add:\n{}", rep.to_text());
                    if flag("--yes") || confirm("Apply everything?") {
                        match presets::apply_checked(&p, Some(&rep.hash()), ApplyMode::Everything) {
                            Ok(()) => done(""),
                            Err(e) => fail(e.to_string()),
                        }
                    }
                    fail("nothing changed. Use --yes to apply everything or --safe to apply without these.".into())
                }
                Err(e) => fail(e.to_string()),
            }
        }
        Some("delete") if named => {
            presets::delete(&name);
            say(format!("deleted \"{name}\""))
        }
        _ => fail("usage: oxide-ctl preset list | save <name> | show <name> | use <name> [--yes | --safe] | delete <name>".into()),
    }
}

/// `oxide-ctl input move X Y | click X Y [button] | dclick X Y | scroll DX DY | key NAME [mods..] | type TEXT`
fn input_cmd(args: &[String]) -> Option<oxide_ipc::InputCmd> {
    use oxide_ipc::InputCmd as I;
    let f = |i: usize| args.get(i)?.parse::<f64>().ok();
    Some(match args.first()?.as_str() {
        "move" => I::Move { x: f(1)?, y: f(2)? },
        "click" => I::Click { x: f(1)?, y: f(2)?, button: args.get(3).cloned().unwrap_or_else(|| "left".into()) },
        "button" => I::Button { button: args.get(1)?.clone(), pressed: args.get(2)? == "down" },
        "dclick" => I::DoubleClick { x: f(1)?, y: f(2)? },
        "scroll" => I::Scroll { dx: f(1)?, dy: f(2)? },
        "key" => I::Key { name: args.get(1)?.clone(), mods: args[2..].to_vec() },
        "keydown" => I::KeyState { name: args.get(1)?.clone(), pressed: true },
        "keyup" => I::KeyState { name: args.get(1)?.clone(), pressed: false },
        "type" => I::Type { text: args[1..].join(" ") },
        _ => return None,
    })
}

fn subscribe() -> ! {
    use std::io::{BufRead, BufReader, Write};
    let mut s = std::os::unix::net::UnixStream::connect(oxide_ipc::socket_path()).unwrap_or_else(|e| {
        eprintln!("cannot reach compositor: {e}");
        std::process::exit(1)
    });
    s.write_all(b"{\"cmd\":\"subscribe\"}\n").ok();
    for line in BufReader::new(s).lines().map_while(Result::ok) {
        println!("{line}");
    }
    std::process::exit(0)
}

/// Lock the screen with the shell's lock screen; fall back to another locker if the shell is not running.
fn lock() -> ! {
    let link = oxide_config::active_shell_link();
    let ok = std::process::Command::new("quickshell")
        .arg("-p").arg(&link).args(["ipc", "call", "shell", "lock"])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        for (bin, args) in [("hyprlock", vec![]), ("swaylock", vec![]), ("loginctl", vec!["lock-session"])] {
            if std::process::Command::new(bin).args(&args).spawn().is_ok() {
                break;
            }
        }
    }
    std::process::exit(0)
}

/// Toggle the shell's launcher; fall back to rofi/wofi if the shell is not running.
fn launcher() -> ! {
    let link = oxide_config::active_shell_link();
    let ok = std::process::Command::new("quickshell")
        .arg("-p").arg(&link).args(["ipc", "call", "shell", "toggleLauncher"])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        for (bin, args) in [("rofi", vec!["-show", "drun"]), ("wofi", vec!["--show", "drun"])] {
            if std::process::Command::new(bin).args(&args).spawn().is_ok() {
                break;
            }
        }
    }
    std::process::exit(0)
}

/// `oxide-ctl theme list | apply <preset> [--no-kitty]`
fn theme_cmd(args: &[String]) -> ! {
    use oxide_config::{theme, Config};
    match args.first().map(String::as_str) {
        Some("list") => {
            for p in theme::presets() {
                println!("{}", p.name);
            }
        }
        Some("apply") if args.len() >= 2 => {
            // a broken file is never overwritten with defaults: it is copied aside and nothing is saved
            let mut cfg = Config::load_for_edit().unwrap_or_else(|e| {
                eprintln!("oxide.toml cannot be read ({}{}); nothing was changed. A copy is kept as oxide.toml.broken-<time>; fix it with `oxide-ctl edit-config`.", e.short(), e.line().map(|l| format!(", line {l}")).unwrap_or_default());
                std::process::exit(1)
            });
            if !theme::presets().iter().any(|p| p.name == args[1]) {
                eprintln!("unknown theme {}; try `oxide-ctl theme list`", args[1]);
                std::process::exit(1)
            }
            cfg.theme.preset = args[1].clone();
            cfg.theme.accent = None;
            cfg.save().expect("save config");
            theme::write_all(&cfg.theme).expect("write theme");
            let _ = call(&Request::Reload);
        }
        _ => usage(),
    }
    std::process::exit(0)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().map(String::as_str) == Some("subscribe") {
        subscribe();
    }
    if a.first().map(String::as_str) == Some("input") {
        let Some(input) = input_cmd(&a[1..]) else { usage() };
        match call(&Request::Input { input }) {
            Ok(Response::Error { message }) => {
                eprintln!("error: {message}");
                std::process::exit(1)
            }
            Ok(_) => std::process::exit(0),
            Err(e) => {
                eprintln!("cannot reach compositor: {e}");
                std::process::exit(1)
            }
        }
    }
    match a.first().map(String::as_str) {
        Some("import") => import_cmd(&a[1..]),
        // the older name, kept working
        Some("import-hyprland") => import_cmd(&[&["hyprland".to_string()], &a[1..]].concat()),
        _ => {}
    }
    match a.first().map(String::as_str) {
        Some("binds") => binds::cmd(&a[1..]),
        Some("launcher") => launcher(),
        Some("terminal") => tools::terminal(&a[1..]),
        Some("files") => tools::files(),
        Some("ipc") if a.len() >= 3 => tools::ipc(&a[1..]),
        Some("doctor") => tools::doctor(),
        Some("edit-config") => tools::edit_config(&a[1..]),
        // the complete default configuration (what a fresh install starts with), as TOML
        Some("default-config") => {
            print!("{}", oxide_config::Config::default().to_toml().unwrap_or_default());
            std::process::exit(0)
        }
        Some("layout") => match layouts::run(&a[1..]) {
            Ok(m) => {
                println!("{m}");
                std::process::exit(0)
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        },
        // `oxide-ctl session console|desktop`: which session this login comes back as; the session wrapper starts again at once
        // `oxide-ctl session save|show|clear`: the saved session (desktop.restore_session)
        Some("session") if matches!(a.get(1).map(String::as_str), Some("save" | "show" | "clear")) => tools::session(&a[1]),
        // the screen chooser of xdg-desktop-portal-wlr when no slurp/menu is installed: the focused screen
        Some("focused-output") => tools::focused_output(),
        Some("session") => {
            let mode = a.get(1).map(String::as_str).unwrap_or("");
            if mode != "console" && mode != "desktop" {
                eprintln!("usage: oxide-ctl session console | desktop | save | show | clear");
                std::process::exit(2)
            }
            let dir = oxide_config::Config::path().with_file_name("");
            let _ = std::fs::create_dir_all(&dir);
            if let Err(e) = std::fs::write(dir.join("session-mode"), mode) {
                eprintln!("cannot save the mode: {e}");
                std::process::exit(1)
            }
            // only a session started by oxide-session restarts; a nested one just ends
            if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
                let _ = std::fs::write(std::path::Path::new(&rt).join("oxide-restart"), "");
            }
            if std::env::args().any(|x| x == "--no-restart") {
                println!("next session: {mode}");
                std::process::exit(0)
            }
            let _ = call(&Request::Dispatch { action: Action::Quit });
            std::process::exit(0)
        }
        Some("preset") => preset_cmd(&a[1..]),
        Some("lock") => lock(),
        Some("unlock") => {
            // forget the "locked" markers too, or the shell would lock again when it restarts
            if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
                if let Ok(rd) = std::fs::read_dir(dir) {
                    for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("oxide-locked")) {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
        Some("clip") => clip::run(&a[1..]),
        Some("theme") => theme_cmd(&a[1..]),
        Some("update") => update::cmd(&a[1..]),
        Some("mods") => {
            // the shell reads this to know what to load; Settings and the assistant use the same store
            match a.get(1).map(String::as_str) {
                Some("json") | None => println!("{}", serde_json::to_string(&oxide_config::mods::list()).unwrap_or_else(|_| "[]".into())),
                Some("list") => {
                    for m in oxide_config::mods::list() {
                        println!("{} {}  {}  {}", if m.enabled { "on " } else { "off" }, m.id, m.name, m.description);
                    }
                }
                Some("enable") if a.len() > 2 => oxide_config::mods::set_enabled(&a[2], true),
                Some("disable") if a.len() > 2 => oxide_config::mods::set_enabled(&a[2], false),
                Some("remove") if a.len() > 2 => {
                    if let Err(e) = oxide_config::mods::remove(&a[2]) {
                        eprintln!("{e}");
                        std::process::exit(1)
                    }
                }
                _ => {
                    eprintln!("usage: oxide-ctl mods [json|list|enable <id>|disable <id>|remove <id>]");
                    std::process::exit(2)
                }
            }
            std::process::exit(0)
        }
        Some("phone") => phone::cmd(&a[1..]),
        _ => {}
    }
    let req = match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["get-config"] => Request::GetConfig,
        ["reload"] => Request::Reload,
        ["state"] => Request::GetState,
        ["displays"] => Request::Displays,
        // one window by its uid (see `state`): focus, close, float, tile, fullscreen, unfullscreen, maximize, minimize, restore
        ["window", uid, op] => match uid.parse() {
            Ok(uid) => Request::WindowOp { uid, op: op.to_string(), workspace: None, rect: None },
            Err(_) => {
                eprintln!("not a window uid: {uid} (see `oxide-ctl state`)");
                std::process::exit(2)
            }
        },
        ["restart-shell"] => Request::RestartShell,
        ["quit"] => Request::Dispatch { action: Action::Quit },
        ["unlock"] => Request::ForceUnlock,
        ["activity"] => Request::Activity,
        ["record", dir, n] => Request::Record { dir: dir.to_string(), frames: n.parse().unwrap_or(60) },
        ["workspace", n] => Request::Dispatch { action: Action::Workspace(n.parse().unwrap_or_else(|_| usage())) },
        ["exec", rest @ ..] if !rest.is_empty() => Request::Dispatch { action: Action::Exec(rest.join(" ")) },
        ["set", file] => {
            let text = std::fs::read_to_string(file).unwrap_or_else(|e| {
                eprintln!("cannot read {file}: {e}");
                std::process::exit(1)
            });
            let config = oxide_config::Config::from_toml(&text).unwrap_or_else(|e| {
                eprintln!("invalid config: {e}");
                std::process::exit(1)
            });
            Request::SetConfig { config: Box::new(config) }
        }
        // oxide-ctl rule APP floating=true workspace=2 opacity=0.9 blur=false   ("-" removes a setting)
        ["rule", app, fields @ ..] if !fields.is_empty() => {
            let mut rule = oxide_config::WindowRule::default();
            let mut clear = vec![];
            for f in fields {
                let (k, v) = f.split_once('=').unwrap_or_else(|| usage());
                if v == "-" {
                    clear.push(k.to_string());
                    continue;
                }
                match k {
                    "floating" => rule.floating = Some(v == "true"),
                    "blur" => rule.blur = Some(v == "true"),
                    "workspace" => rule.workspace = Some(v.parse().unwrap_or_else(|_| usage())),
                    "opacity" => rule.opacity = Some(v.parse().unwrap_or_else(|_| usage())),
                    _ => usage(),
                }
            }
            Request::SetRule { app_id: app.to_string(), rule, clear }
        }
        // oxide-ctl signal busy|error|ok|clear [--pid N]: tell Oxide how a program in a window is doing
        ["signal", st, rest @ ..] => {
            let pid = rest.iter().position(|a| *a == "--pid").and_then(|i| rest.get(i + 1)).and_then(|p| p.parse().ok());
            Request::Signal { pid, state: st.to_string() }
        }
        ["dispatch", j] => Request::Dispatch { action: serde_json::from_str(j).unwrap_or_else(|_| usage()) },
        _ => usage(),
    };
    match call(&req) {
        Ok(Response::Error { message }) => {
            eprintln!("error: {message}");
            std::process::exit(1)
        }
        Ok(r) => println!("{}", serde_json::to_string_pretty(&r).unwrap()),
        Err(e) => {
            eprintln!("cannot reach compositor: {e}");
            std::process::exit(1)
        }
    }
}
