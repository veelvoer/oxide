//! Phone: lets the Oxide Remote app on your phone see this PC's screen, its numbers and control it.
//! Talks to oxide-remoted over its local control socket (via the `oxide-remoted` command).
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Ui};

use crate::{theme::*, widgets::*, App};

#[derive(Default)]
pub struct PhoneState {
    /// `oxide-remoted status`, fetched off the UI thread every few seconds
    status: crate::system::Bg<Option<serde_json::Value>>,
    last: Option<Instant>,
    /// pair / cancel / rename / forget / permissions: run off the UI thread, their answers come back here
    jobs: crate::system::Jobs,
    name: String,
    message: Option<(String, bool)>,
    /// pairing the phone's wireless debugging: the QR code's text, and the `oxide-ctl phone pair` run with its result
    wifi_pair: Option<WifiPair>,
    close_pair: bool,
}

struct WifiPair {
    qr: String,
    status: std::sync::Arc<std::sync::Mutex<String>>,
    started: Instant,
}

/// Start pairing: a random name and password go into the QR code; `oxide-ctl phone pair` waits for the phone.
fn start_wifi_pair(ctx: &egui::Context) -> WifiPair {
    let rnd = |n: usize| -> String {
        let mut b = [0u8; 16];
        let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b));
        b.iter().take(n).map(|x| (b'a' + x % 26) as char).collect()
    };
    let (name, pw) = (format!("oxide-{}", rnd(6)), rnd(10));
    let status = std::sync::Arc::new(std::sync::Mutex::new("waiting".to_string()));
    let (st, ctx) = (status.clone(), ctx.clone());
    let (n2, p2) = (name.clone(), pw.clone());
    std::thread::spawn(move || {
        if let Ok(mut c) = std::process::Command::new("oxide-ctl").args(["phone", "pair", &n2, &p2]).stdout(std::process::Stdio::piped()).spawn() {
            if let Some(out) = c.stdout.take() {
                for line in std::io::BufRead::lines(std::io::BufReader::new(out)).map_while(Result::ok) {
                    *st.lock().unwrap() = line;
                    ctx.request_repaint();
                }
            }
            let _ = c.wait();
        }
    });
    WifiPair { qr: format!("WIFI:T:ADB;S:{name};P:{pw};;"), status, started: Instant::now() }
}

/// A QR code drawn as squares, dark on white (phones read it best that way).
fn qr(ui: &mut Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else { return };
    let n = code.width();
    let quiet = 2;
    let cell = (size / (n + quiet * 2) as f32).floor().max(1.0);
    let total = cell * (n + quiet * 2) as f32;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total, total), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, egui::Color32::WHITE);
    let colors = code.to_colors();
    for y in 0..n {
        for x in 0..n {
            if colors[y * n + x] == qrcode::Color::Dark {
                let r = egui::Rect::from_min_size(rect.min + egui::vec2((x + quiet) as f32 * cell, (y + quiet) as f32 * cell), egui::vec2(cell, cell));
                p.rect_filled(r, 0.0, egui::Color32::BLACK);
            }
        }
    }
}

/// Ask the daemon (blocks: only call it on a worker thread, through `Bg` or `Jobs`).
fn remoted(args: &[&str]) -> Option<serde_json::Value> {
    let out = std::process::Command::new("oxide-remoted").args(args).output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// Run an `oxide-remoted` command on a worker thread; the status is fetched again when it is done.
fn act(st: &mut PhoneState, ctx: &egui::Context, label: &str, args: Vec<String>) {
    st.jobs.spawn(ctx, label, move || {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        match remoted(&a) {
            Some(v) if v.get("error").is_none() => Ok(v.to_string()),
            Some(v) => Err(v["error"].as_str().unwrap_or("failed").to_string()),
            None => Err("oxide-remoted did not answer".into()),
        }
    });
}

/// The one-line state at the top of the pairing card: (text, color).
fn state_line(status: &serde_json::Value) -> (String, egui::Color32) {
    let pair = &status["pair"];
    let phones = status["phones"].as_array().cloned().unwrap_or_default();
    let connected: Vec<String> = phones.iter().filter(|p| p["connected"].as_bool() == Some(true)).filter_map(|p| p["name"].as_str().map(String::from)).collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let note = &pair["note"];
    let recent = note["at"].as_u64().is_some_and(|at| now.saturating_sub(at) < 600);
    if pair["waiting"].as_bool() == Some(true) {
        let extra = if recent && note["kind"] == "wrong_code" { format!(" {}", note["text"].as_str().unwrap_or("")) } else { String::new() };
        return (format!("Waiting for the phone.{extra}"), if extra.is_empty() { TEXT() } else { WARN() });
    }
    if recent {
        if let Some(k) = note["kind"].as_str() {
            if matches!(k, "wrong_code" | "locked_out" | "expired" | "legacy_refused") {
                return (format!("Pairing failed: {}", note["text"].as_str().unwrap_or("")), BAD());
            }
        }
    }
    if !connected.is_empty() {
        return (format!("Connected: {}", connected.join(", ")), GOOD());
    }
    if phones.is_empty() {
        return ("Not paired.".into(), MUTED());
    }
    ("Paired, no phone connected now (a phone reconnects by itself when it is near).".into(), MUTED())
}

pub fn page(app: &mut App, ui: &mut Ui) {
    page_header(ui, "cellphone", "Phone", "See and control this PC from your phone, at home or away.");
    let st = &mut app.phone;
    let ctx = ui.ctx().clone();
    // finished commands: show what they said, and look again
    for (label, r) in st.jobs.finished() {
        match (label.as_str(), r) {
            ("pair", Ok(_)) => st.message = None,
            (_, Ok(_)) => {}
            (l, Err(e)) => st.message = Some((format!("{l}: {e}"), false)),
        }
        st.last = None;
    }
    // refresh the status every few seconds while the page is open (on a worker thread: the daemon can be slow)
    st.status.poll();
    if app.cfg.remote.enabled && !st.status.busy() && st.last.is_none_or(|l| l.elapsed() > Duration::from_secs(3)) {
        st.last = Some(Instant::now());
        st.status.fetch(&ctx, || remoted(&["status"]));
    }
    let status: Option<serde_json::Value> = st.status.value.clone().flatten();
    if let Some(n) = status.as_ref().and_then(|s| s["name"].as_str()) {
        if st.name.is_empty() {
            st.name = n.to_string();
        }
    }
    ui.ctx().request_repaint_after(Duration::from_secs(1));

    card(ui, "", |ui| {
        let mut on = app.cfg.remote.enabled;
        toggle_row(ui, "Let my phone connect", "Runs oxide-remoted. Only phones you pair can connect; everything is encrypted.", true, &mut on);
        if on != app.cfg.remote.enabled {
            app.cfg.remote.enabled = on;
            st.last = None;
        }
        if app.cfg.remote.enabled {
            toggle_row(ui, "Share the clipboard", "Text you copy here also lands on the clipboard of your connected phones and PCs, and the other way round. Off by default: it can carry passwords.", true, &mut app.cfg.remote.clipboard_sync);
            toggle_row(ui, "Let my phone unlock this PC", "A button in the app. The phone asks for your fingerprint, face, PIN or pattern first.", true, &mut app.cfg.remote.phone_unlock);
        }
    });
    card(ui, "Other PCs", |ui| {
        row_full(ui, None, "Connect to another PC", "See its screen, control it and share the clipboard. On that PC switch on \"Let my phone connect\" and press \"Show code\" here, then pair in Oxide Remote like a phone.", "", true, |ui| {
            if primary_button(ui, "Open Oxide Remote").clicked() {
                let _ = std::process::Command::new("oxide-remote-desktop").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            }
        });
    });
    if !app.cfg.remote.enabled {
        crate::pages::note(ui, "Get the Oxide Remote app on your phone (phone/ in the Oxide source, see docs/PHONE.md), then switch this on.");
        return;
    }

    card(ui, "This PC", |ui| {
        row_full(ui, None, "Name", "What your phone shows for this PC.", "", false, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut st.name).desired_width(220.0));
            if r.lost_focus() && !st.name.trim().is_empty() {
                let name = st.name.trim().to_string();
                act(st, &ctx, "rename", vec!["rename".into(), name]);
            }
        });
        let macs: Vec<String> = status.as_ref().and_then(|s| s["macs"].as_array().cloned()).unwrap_or_default().iter().filter_map(|m| m.as_str().map(String::from)).collect();
        let sub = if macs.is_empty() { "No wired or Wi-Fi card found.".to_string() } else { format!("{}  ·  must also be on in the BIOS", macs.join("  ")) };
        row_full(ui, None, "Wake-on-LAN", &sub, "", true, |_| {});
    });

    card(ui, "Phone screen", |ui| {
        let ready = ["scrcpy", "adb"].iter().all(|b| std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(b).is_file())));
        let sub = if ready {
            "Your phone's screen in a window, with almost no delay. It works while the phone is locked in your pocket: its own screen stays dark."
        } else {
            "Needs scrcpy and adb (packages scrcpy and android-tools)."
        };
        row_sub(ui, "cellphone", "Show my phone", sub, false, |ui| {
            if ready && primary_button(ui, "Show  (Super+P)").clicked() {
                let _ = std::process::Command::new("oxide-ctl").arg("phone").spawn();
            }
        });
        row_sub(ui, "lock-outline", "Unlock the phone", "Android hides its PIN pad from screen mirrors, so type the PIN here. It is never stored.", false, |ui| {
            if ready && ghost_button(ui, "Unlock  (Super+Shift+P)").clicked() {
                let _ = std::process::Command::new("oxide-ctl").args(["phone", "unlock"]).spawn();
            }
        });
        row_sub(ui, "lan-connect", "Set up phone screen", "Once, with the phone on USB (USB debugging on): the Oxide Remote app may then switch wireless debugging.", false, |ui| {
            if ready && ghost_button(ui, "Set up").clicked() {
                let _ = std::process::Command::new("oxide-ctl").args(["phone", "setup"]).spawn();
            }
        });
        let pairing = st.wifi_pair.is_some();
        row_sub(ui, "wifi-strength-4", "Pair over Wi-Fi", "Once, for Wi-Fi without a cable: scan the code on the phone.", !pairing, |ui| {
            if ready && !pairing && ghost_button(ui, "Show code").clicked() {
                st.wifi_pair = Some(start_wifi_pair(ui.ctx()));
            }
        });
        if let Some(wp) = &st.wifi_pair {
            let status = wp.status.lock().unwrap().clone();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                qr(ui, &wp.qr, 180.0);
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    let (text, color) = match status.as_str() {
                        "paired" => ("Paired. Super+P shows your phone over Wi-Fi now.".to_string(), GOOD()),
                        s if s.starts_with("pairing") => ("Pairing…".to_string(), TEXT()),
                        "timeout" => ("No phone scanned the code in time.".to_string(), WARN()),
                        s if s.starts_with("failed") => (format!("Pairing failed: {}", s.trim_start_matches("failed ")), BAD()),
                        _ => ("On the phone: Settings > System > Developer options > Wireless debugging > Pair device with QR code, then scan this.".to_string(), TEXT()),
                    };
                    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
                    ui.add_space(8.0);
                    if ghost_button(ui, if status == "paired" { "Done" } else { "Cancel" }).clicked() {
                        st.close_pair = true;
                    }
                });
            });
            ui.add_space(10.0);
            if wp.started.elapsed() < Duration::from_secs(125) {
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
    });

    if st.close_pair {
        st.close_pair = false;
        st.wifi_pair = None;
    }

    card(ui, "Other networks", |ui| {
        row_sub(
            ui,
            "lan-connect",
            "Find this PC on any network",
            "Paired phones find it at school or work too. Its current address goes into a note only they can read.",
            true,
            |ui| {
                switch(ui, &mut app.cfg.remote.notes);
            },
        );
    });

    card(ui, "Away from home", |ui| {
        let r = &app.cfg.remote;
        let mut on = r.anywhere;
        row_sub(
            ui,
            "web",
            "Reach this PC from anywhere",
            "Your router forwards one port to this PC (UPnP); paired phones find it through an encrypted note.",
            !on,
            |ui| {
                switch(ui, &mut on);
            },
        );
        if on != r.anywhere {
            app.cfg.remote.anywhere = on;
            st.last = None;
        }
        if on {
            let reach = status.as_ref().map(|s| s["reach"].clone()).unwrap_or_default();
            let (icon, text, color) = if let (Some(ip), Some(port)) = (reach["public_ip"].as_str(), reach["upnp_port"].as_u64()) {
                ("check", format!("Reachable at {ip}:{port}. Open the PC once on the same network, so the phone learns the way."), GOOD())
            } else if let Some(p) = reach["problem"].as_str() {
                let others = reach["addrs"].as_array().map_or(0, |a| a.len());
                let extra = if others > 0 { format!(" Still tried: {others} IPv6/VPN address(es).") } else { String::new() };
                ("alert-circle-outline", format!("{p}{extra}"), WARN())
            } else if reach["on"].as_bool() == Some(true) {
                ("information-outline", "Asking the router…".to_string(), MUTED())
            } else {
                ("information-outline", "Starting…".to_string(), MUTED())
            };
            row_full(ui, Some(icon), "Status", &text, "", true, |ui| {
                dot(ui, color);
            });
        }
    });

    card(ui, "Pairing", |ui| {
        let Some(status) = status.as_ref() else {
            ui.add_space(10.0);
            ui.label(RichText::new("Starting oxide-remoted…").color(MUTED()));
            ui.add_space(10.0);
            return;
        };
        let (line, color) = state_line(status);
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(line).color(color)).wrap());
        ui.add_space(8.0);
        let pair = &status["pair"];
        match (pair["waiting"].as_bool() == Some(true), pair["code"].as_str()) {
            (true, Some(code)) if code.len() == 6 => {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    // scanning is quicker and needs no typing; the 6 digits work too
                    if let Some(link) = pair["qr"].as_str() {
                        qr(ui, link, 170.0);
                        ui.add_space(16.0);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new("On your phone: Add PC, then scan this code, or pick this PC and type").color(MUTED()));
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("{}  {}", &code[..3], &code[3..])).monospace().size(44.0).color(ACCENT()));
                        let left = pair["left"].as_u64().unwrap_or(0);
                        ui.label(RichText::new(format!("valid for {left} s, for one phone; three wrong codes void it")).color(MUTED()).small());
                        ui.add_space(6.0);
                        if ghost_button(ui, "Cancel").clicked() {
                            act(st, &ctx, "cancel", vec!["cancel".into()]);
                        }
                    });
                });
                ui.add_space(12.0);
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            _ => {
                row_full(ui, None, "Pair a phone", "Shows a QR code and a 6-digit code for two minutes. Phone and PC must be on the same network.", "", false, |ui| {
                    if !st.jobs.busy() && primary_button(ui, "Pair a phone").clicked() {
                        act(st, &ctx, "pair", vec!["pair".into()]);
                    }
                });
                let mut legacy = status["allow_legacy_pairing"].as_bool() == Some(true);
                let was = legacy;
                toggle_row(
                    ui,
                    "Allow pairing from old phone apps",
                    "Only for an Oxide Remote app older than pairing v2. Its pairing can be cracked by someone on your network who intercepts it. Off by default.",
                    true,
                    &mut legacy,
                );
                if legacy != was {
                    act(st, &ctx, "legacy", vec!["legacy".into(), if legacy { "on" } else { "off" }.into()]);
                }
            }
        }
        if let Some((m, ok)) = &st.message {
            ui.label(RichText::new(m).color(if *ok { GOOD() } else { BAD() }));
        }
    });

    let phones: Vec<serde_json::Value> = status.as_ref().and_then(|s| s["phones"].as_array().cloned()).unwrap_or_default();
    card(ui, "Paired phones", |ui| {
        if phones.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new("None yet.").color(MUTED()));
            ui.add_space(10.0);
        }
        let n = phones.len();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        for (i, p) in phones.iter().enumerate() {
            let name = p["name"].as_str().unwrap_or("Phone").to_string();
            let id = p["id"].as_str().unwrap_or("").to_string();
            let ago = now.saturating_sub(p["last_seen"].as_u64().unwrap_or(0));
            // from the daemon's live sessions, not from when it was last seen
            let sub = if p["connected"].as_bool() == Some(true) {
                "connected now".to_string()
            } else if ago < 3600 {
                format!("last seen {} min ago", ago / 60)
            } else if ago < 86400 {
                format!("last seen {} h ago", ago / 3600)
            } else {
                format!("last seen {} days ago", ago / 86400)
            };
            row_full(ui, Some("cellphone"), &name, &sub, "", false, |ui| {
                if ghost_button(ui, "Forget").clicked() {
                    // its key is deleted and its open sessions end at once
                    act(st, &ctx, "forget", vec!["forget".into(), id.clone()]);
                }
            });
            // what this phone may do
            let perms = &p["perms"];
            ui.horizontal_wrapped(|ui| {
                ui.add_space(40.0);
                for (key, label) in [("input", "Control"), ("media", "Media"), ("power", "Power"), ("clipboard", "Clipboard"), ("files", "Send files"), ("unlock", "Unlock"), ("run", "Run commands")] {
                    let mut on = perms[key].as_bool().unwrap_or(false);
                    if ui.checkbox(&mut on, label).changed() {
                        act(st, &ctx, "permission", vec!["perm".into(), id.clone(), key.into(), if on { "on" } else { "off" }.into()]);
                    }
                }
            });
            if perms["run"].as_bool() == Some(true) {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(40.0);
                    ui.add(egui::Label::new(RichText::new("Run commands: this phone can start any program on this PC, as you. Only for a phone you fully trust.").color(WARN()).small()).wrap());
                });
            }
            if perms["unlock"].as_bool() == Some(true) && !app.cfg.remote.phone_unlock {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(40.0);
                    ui.label(RichText::new("Unlock also needs \"Let my phone unlock this PC\" above.").color(MUTED()).small());
                });
            }
            if i + 1 < n {
                ui.add_space(6.0);
            }
        }
    });
    crate::pages::note(
        ui,
        "If the phone cannot find this PC, your firewall may block it: allow TCP port 47820 and UDP port 47821 (for example `sudo firewall-cmd --permanent --add-port=47820/tcp --add-port=47821/udp && sudo firewall-cmd --reload`).",
    );
}
