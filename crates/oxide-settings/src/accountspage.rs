//! Settings > Accounts: accounts for friends (with chosen permissions) and temporary guest accounts. The work is done by
//! `oxide-accounts`, a small root helper run through pkexec; it lives in /usr/local/libexec where only root can change it.
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Ui};

use crate::{widgets::*, App};

const HELPER: &str = "/usr/local/libexec/oxide-accounts";

#[derive(Default)]
struct State {
    accounts: Vec<Account>,
    loaded: bool,
    busy: bool,
    msg: String,
    // the form
    name: String,
    full: String,
    pass: String,
    preset: String,
    sound: bool,
    graphics: bool,
    printer: bool,
    storage: bool,
    admin: bool,
    guest_hours: String,
    confirm_remove: Option<String>,
}

#[derive(Clone)]
struct Account {
    name: String,
    full: String,
    ours: bool,
    groups: String,
    expires: String,
}

fn helper_ready() -> bool {
    std::path::Path::new(HELPER).is_file() && std::path::Path::new("/usr/share/polkit-1/actions/dev.oxide.accounts.policy").is_file()
}

/// pkexec asks for the password through an authentication agent that the session has to provide; Oxide does not start one by
/// itself, so one is started when there is none (the first of the usual ones that is installed).
fn ensure_agent() {
    let running = std::fs::read_dir("/proc").into_iter().flatten().flatten().any(|e| {
        let c = std::fs::read(e.path().join("cmdline")).unwrap_or_default();
        let c = String::from_utf8_lossy(&c).replace('\0', " ").to_lowercase();
        c.contains("polkit") && (c.contains("agent") || c.contains("policykit")) && !c.contains("agent-helper") && !c.contains("polkitd")
    });
    if running {
        return;
    }
    for p in [
        "/usr/libexec/kf6/polkit-kde-authentication-agent-1",
        "/usr/lib/kf6/polkit-kde-authentication-agent-1",
        "/usr/libexec/polkit-kde-authentication-agent-1",
        "/usr/lib/polkit-kde-authentication-agent-1",
        "/usr/libexec/polkit-gnome-authentication-agent-1",
        "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1",
        "/usr/lib/mate-polkit/polkit-mate-authentication-agent-1",
        "/usr/bin/lxqt-policykit-agent",
        "/usr/bin/hyprpolkitagent",
        "/usr/libexec/hyprpolkitagent",
    ] {
        if std::path::Path::new(p).exists() {
            let _ = Command::new(p).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            std::thread::sleep(std::time::Duration::from_millis(1200));
            return;
        }
    }
}

/// Run the helper as root (pkexec asks for the administrator's password); `stdin` is the new password, if any.
fn run(args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    ensure_agent();
    let mut c = Command::new("pkexec").arg(HELPER).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| "pkexec is not installed".to_string())?;
    if let Some(mut si) = c.stdin.take() {
        let _ = si.write_all(stdin.unwrap_or("").as_bytes());
        let _ = si.write_all(b"\n");
    }
    // nobody answers the password dialog: give up after three minutes instead of waiting for ever
    let pid = c.id();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d2 = done.clone();
    std::thread::spawn(move || {
        for _ in 0..180 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if d2.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
        }
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let o = c.wait_with_output().map_err(|e| e.to_string());
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let o = o?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else if o.status.code() == Some(126) || o.status.code() == Some(127) {
        Err("The administrator's password was not given.".into())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
}

/// The accounts on this computer, read without any rights (the list needs no password).
fn local_list() -> String {
    let out = Command::new("getent").arg("passwd").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let mut lines = vec![];
    for l in out.lines() {
        let f: Vec<&str> = l.split(':').collect();
        if f.len() < 7 {
            continue;
        }
        let uid: u32 = f[2].parse().unwrap_or(0);
        if !(1000..60000).contains(&uid) || f[6].contains("nologin") || f[6].contains("false") {
            continue;
        }
        let ours = if f[4].contains("oxide-account") { "ours" } else { "" };
        let groups = Command::new("id").args(["-nG", f[0]]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().replace(' ', ",")).unwrap_or_default();
        lines.push(format!("{}\t{}\t{}\t{}\tnever", f[0], f[4].split(',').next().unwrap_or(""), ours, groups));
    }
    lines.join("\n")
}

fn parse(list: &str) -> Vec<Account> {
    list.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 5).then(|| Account { name: f[0].into(), full: f[1].into(), ours: f[2] == "ours", groups: f[3].into(), expires: f[4].into() })
        })
        .collect()
}

fn job(ctx: &egui::Context, st: &Arc<Mutex<State>>, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
    // (the caller holds the lock and has set `busy` already: taking it here would wait for itself, forever)
    let (ctx, st) = (ctx.clone(), st.clone());
    std::thread::spawn(move || {
        let r = f();
        let list = Some(local_list());
        let mut s = st.lock().unwrap();
        s.busy = false;
        s.msg = match r {
            Ok(m) => m,
            Err(e) => e,
        };
        if let Some(l) = list {
            s.accounts = parse(&l);
            s.loaded = true;
        }
        ctx.request_repaint();
    });
}

pub fn page(_app: &mut App, ui: &mut Ui) {
    page_header(ui, "account-circle-outline", "Accounts", "Let friends use this computer, safely.");
    let id = egui::Id::new("accounts-state");
    let st: Arc<Mutex<State>> = ui.data_mut(|d| d.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(State { preset: "friend".into(), guest_hours: "24".into(), ..Default::default() }))).clone());
    let ctx = ui.ctx().clone();
    if !helper_ready() {
        card(ui, "Set up once", |ui| {
            crate::pages::note(ui, "Making accounts needs administrator rights. The helper must live where only the administrator can change it, so it is installed once by hand:");
            ui.add_space(6.0);
            let cmd = "sudo install -Dm755 ~/.local/share/oxide/accounts/oxide-accounts /usr/local/libexec/oxide-accounts && sudo install -Dm644 ~/.local/share/oxide/accounts/dev.oxide.accounts.policy /usr/share/polkit-1/actions/dev.oxide.accounts.policy";
            ui.add(egui::Label::new(egui::RichText::new(cmd).monospace()).wrap());
            if ghost_button(ui, "Copy the command").clicked() {
                ctx.copy_text(cmd.to_string());
            }
        });
        return;
    }
    {
        let mut s = st.lock().unwrap();
        if !s.loaded && !s.busy {
            s.busy = true;
            drop(s);
            let (c2, st2) = (ctx.clone(), st.clone());
            std::thread::spawn(move || {
                let l = local_list();
                let mut s = st2.lock().unwrap();
                s.busy = false;
                s.loaded = true;
                s.accounts = parse(&l);
                c2.request_repaint();
            });
        }
    }
    let mut s = st.lock().unwrap();
    let busy = s.busy;

    card(ui, "Guest", |ui| {
        text_row(ui, "Stays for (hours)", "A guest gets a random password that you read out to them, can only play sound and use the screen, and the account and its files are removed when the time is up.", false, &mut s.guest_hours, "24");
        row(ui, "Make a guest account", "", true, |ui| {
            if ui.add_enabled(!busy, egui::Button::new("Make a guest")).clicked() {
                let h = s.guest_hours.trim().to_string();
                let st2 = st.clone();
                s.busy = true;
                job(&ctx, &st2, move || run(&["guest", &h], None));
            }
        });
    });

    card(ui, "A friend", |ui| {
        text_row(ui, "Name", "Lowercase letters and digits, what they type to log in.", false, &mut s.name, "sam");
        text_row(ui, "Full name", "", false, &mut s.full, "Sam");
        text_row(ui, "Password", "At least 6 characters; they can change it themselves.", false, &mut s.pass, "");
        let mut p = s.preset.clone();
        choice_row(ui, "Account", "A basic account has no extras; a friend can also use sound and the graphics.", false, &mut p, &[("basic".to_string(), "Basic"), ("friend".to_string(), "Friend")]);
        s.preset = p;
        toggle_row(ui, "Sound", "", false, &mut s.sound);
        toggle_row(ui, "Graphics and video", "", false, &mut s.graphics);
        toggle_row(ui, "Printers", "", false, &mut s.printer);
        toggle_row(ui, "USB sticks and drives", "", false, &mut s.storage);
        toggle_row(ui, "Administrator", "Can change anything on this computer. Do not give this to a friend.", false, &mut s.admin);
        row(ui, "", "Their files stay private: nobody else can read their folder, and they cannot read yours.", true, |ui| {
            if ui.add_enabled(!busy, egui::Button::new("Make the account")).clicked() {
                let mut extra = vec![];
                for (on, n) in [(s.sound, "sound"), (s.graphics, "graphics"), (s.printer, "printer"), (s.storage, "storage"), (s.admin, "admin")] {
                    if on {
                        extra.push(n);
                    }
                }
                let (n, f, pw, pr, ex) = (s.name.trim().to_string(), s.full.trim().to_string(), s.pass.clone(), s.preset.clone(), extra.join(","));
                s.pass.clear();
                let st2 = st.clone();
                s.busy = true;
                job(&ctx, &st2, move || run(&["add", &n, &f, &pr, &ex], Some(&pw)));
            }
        });
    });

    let accounts = s.accounts.clone();
    card(ui, "Accounts on this computer", |ui| {
        if accounts.is_empty() {
            crate::pages::note(ui, "None yet.");
        }
        let last = accounts.len().saturating_sub(1);
        for (i, a) in accounts.iter().enumerate() {
            let sub = format!("{}{}", if a.groups.is_empty() { String::new() } else { format!("Can use: {}. ", a.groups.replace(',', ", ")) }, if a.expires != "never" { format!("Expires {}.", a.expires) } else { String::new() });
            row(ui, &format!("{}{}", a.name, if a.full.is_empty() || a.full == a.name { String::new() } else { format!(" ({})", a.full) }), &sub, i == last, |ui| {
                if a.ours {
                    if s.confirm_remove.as_deref() == Some(a.name.as_str()) {
                        if ui.add_enabled(!busy, egui::Button::new("Remove it and its files")).clicked() {
                            let n = a.name.clone();
                            s.confirm_remove = None;
                            let st2 = st.clone();
                            s.busy = true;
                            job(&ctx, &st2, move || run(&["remove", &n, "wipe"], None));
                        }
                        if ghost_button(ui, "Keep").clicked() {
                            s.confirm_remove = None;
                        }
                    } else if ghost_button(ui, "Remove").clicked() {
                        s.confirm_remove = Some(a.name.clone());
                    }
                } else {
                    tag(ui, "yours", crate::theme::MUTED());
                }
            });
        }
    });
    if busy {
        crate::pages::note(ui, "Waiting for the administrator's password: a dialog asks for it (it can take a second to appear).");
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    } else if !s.msg.is_empty() {
        crate::pages::note(ui, &s.msg);
    }
}
