//! oxide-remoted: lets the Oxide Remote phone app see this PC's screen, read its numbers and control it.
//!
//!   oxide-remoted              run (Oxide starts it when Settings > Phone is on)
//!   oxide-remoted pair         show a code for pairing a phone (valid two minutes)
//!   oxide-remoted status       paired phones, as JSON
//!   oxide-remoted forget ID    unpair a phone
//!   oxide-remoted rename NAME  the name phones see
//!   oxide-remoted perm ID NAME on|off  a permission of one phone (input, media, power, run, unlock, clipboard, files)
//!   oxide-remoted legacy on|off  accept v1 pairing from old phone apps (off: it can be cracked by an attacker in the middle)
mod actions;
mod apps;
mod assistant;
mod capture;
mod clipsync;
mod files;
mod music;
mod reach;
mod server;
mod stats;
mod store;

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::{Arc, Mutex},
};

fn control_path() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("oxide-remote.sock")
}

/// Commands from the settings app and the CLI, over a local socket only you can reach.
fn control(shared: server::Shared) {
    let p = control_path();
    let _ = std::fs::remove_file(&p);
    let Ok(l) = UnixListener::bind(&p) else { return };
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let mut r = BufReader::new(match c.try_clone() {
                Ok(c) => c,
                Err(_) => continue,
            });
            let mut line = String::new();
            if r.read_line(&mut line).is_err() {
                continue;
            }
            let mut w = c;
            // files for a phone ("send {json}", see files.rs): takes a while, so on its own thread; one JSON line for each step
            if let Some(request) = line.trim().strip_prefix("send ") {
                let (peers, request) = (shared.peers.clone(), request.to_string());
                std::thread::spawn(move || peers.send(&request, &mut |v| writeln!(w, "{v}").is_ok()));
                continue;
            }
            let mut parts = line.trim().splitn(2, ' ');
            let answer = match (parts.next().unwrap_or(""), parts.next()) {
                ("pair", _) => {
                    let code = shared.pairing.lock().unwrap().start();
                    let link = qr_addr().map(|a| oxide_remote_proto::handshake::pair_link(&a, &shared.store.lock().unwrap().pc_id, &code.secret));
                    serde_json::json!({ "code": code.code, "qr": link, "valid": oxide_remote_proto::handshake::PAIR_VALID.as_secs() }).to_string()
                }
                ("status", _) => {
                    let s = shared.store.lock().unwrap().clone();
                    let pairing = shared.pairing.lock().unwrap().status(&s.pc_id, qr_addr());
                    let waiting = pairing["code"].clone();
                    let reach = shared.reach.lock().map(|r| r.clone()).unwrap_or_default();
                    let connected = shared.live.connected();
                    serde_json::json!({
                        "name": s.pc_name, "id": s.pc_id, "macs": store::macs(), "pairing": waiting, "pair": pairing, "reach": reach,
                        "allow_legacy_pairing": s.allow_legacy_pairing,
                        "phones": s.phones.iter().map(|p| serde_json::json!({"id": p.id, "name": p.name, "paired": p.paired, "last_seen": p.last_seen, "perms": p.perms, "connected": connected.contains(&p.id)})).collect::<Vec<_>>(),
                    })
                    .to_string()
                }
                ("forget", Some(id)) => {
                    let mut s = shared.store.lock().unwrap();
                    s.phones.retain(|p| p.id != id.trim());
                    s.save();
                    drop(s);
                    // its open sessions end now, not at the next connection
                    shared.live.close(id.trim());
                    "{\"ok\":true}".into()
                }
                // a permission of one paired phone: "perm ID NAME on|off"
                ("perm", Some(rest)) => {
                    let w: Vec<&str> = rest.split_whitespace().collect();
                    let mut s = shared.store.lock().unwrap();
                    let ok = match w.as_slice() {
                        [id, name, v @ ("on" | "off")] => s.phones.iter_mut().find(|p| p.id == *id).is_some_and(|p| p.perms.set(name, *v == "on")),
                        _ => false,
                    };
                    if ok {
                        s.save();
                        "{\"ok\":true}".into()
                    } else {
                        "{\"error\":\"usage: perm ID NAME on|off (input, media, power, run, unlock, clipboard, files)\"}".into()
                    }
                }
                ("rename", Some(name)) => {
                    let mut s = shared.store.lock().unwrap();
                    s.pc_name = name.trim().to_string();
                    s.save();
                    "{\"ok\":true}".into()
                }
                // stop cleanly: the router forgets the forwarded port
                ("quit", _) => {
                    reach::stop(&shared.reach);
                    let _ = writeln!(w, "{{\"ok\":true}}");
                    std::process::exit(0)
                }
                ("cancel", _) => {
                    shared.pairing.lock().unwrap().cancel();
                    "{\"ok\":true}".into()
                }
                // v1 pairing for old phone apps (an attacker in the middle could crack its code offline): off by default
                ("legacy", Some(v)) if matches!(v.trim(), "on" | "off") => {
                    let mut s = shared.store.lock().unwrap();
                    s.allow_legacy_pairing = v.trim() == "on";
                    s.save();
                    "{\"ok\":true}".into()
                }
                _ => "{\"error\":\"unknown command\"}".into(),
            };
            let _ = writeln!(w, "{answer}");
        }
    });
}

/// Where phones on this network reach the daemon, for the QR code ("ip:port").
fn qr_addr() -> Option<String> {
    oxide_remote_proto::handshake::local_ip().map(|ip| std::net::SocketAddr::new(ip, oxide_remote_proto::TCP_PORT).to_string())
}

fn ask(cmd: &str) -> ! {
    match UnixStream::connect(control_path()) {
        Ok(mut s) => {
            let _ = writeln!(s, "{cmd}");
            let mut line = String::new();
            let _ = BufReader::new(s).read_line(&mut line);
            print!("{line}");
            std::process::exit(0)
        }
        Err(_) => {
            eprintln!("oxide-remoted is not running (turn it on in Settings > Phone, or run oxide-remoted)");
            std::process::exit(1)
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("pair") => ask("pair"),
        Some("status") => ask("status"),
        Some("cancel") => ask("cancel"),
        Some("forget") if args.len() > 1 => ask(&format!("forget {}", args[1])),
        Some("perm") if args.len() > 3 => ask(&format!("perm {} {} {}", args[1], args[2], args[3])),
        Some("legacy") if args.len() > 1 => ask(&format!("legacy {}", args[1])),
        Some("rename") if args.len() > 1 => ask(&format!("rename {}", args[1..].join(" "))),
        Some("-h" | "--help" | "help") | Some(_) => {
            eprintln!("usage: oxide-remoted [pair|status|cancel|forget ID|rename NAME|perm ID NAME on|off|legacy on|off]");
            std::process::exit(if args.is_empty() { 0 } else { 2 })
        }
        None => {}
    }
    // one daemon per user
    if UnixStream::connect(control_path()).is_ok() {
        eprintln!("oxide-remoted is already running");
        return;
    }
    let shared = server::Shared {
        store: Arc::new(Mutex::new(store::Store::load())),
        pairing: Arc::new(Mutex::new(server::Pairing::default())),
        sampler: stats::Sampler::default(),
        reach: Default::default(),
        local_handshakes: Default::default(),
        live: Default::default(),
        peers: Default::default(),
        remote_handshakes: Default::default(),
    };
    reach::start(shared.reach.clone(), shared.store.clone());
    shared.sampler.start();
    control(shared.clone());
    server::discovery(shared.clone());
    if let Err(e) = server::listen(shared) {
        eprintln!("oxide-remoted: cannot listen on port {}: {e}", oxide_remote_proto::TCP_PORT);
        std::process::exit(1);
    }
}
