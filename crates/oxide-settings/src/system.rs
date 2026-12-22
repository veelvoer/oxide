//! Thin wrappers around the system tools used by the settings pages:
//! NetworkManager (`nmcli`), BlueZ (`bluetoothctl`), PipeWire (`wpctl`, `pactl`), `brightnessctl`.
//! Everything blocking runs on a worker thread through `Bg` or `Jobs`.
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};

use eframe::egui::Context;

/// Run a command; stdout on success, stderr (or a generic message) on failure.
pub fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    match Command::new(cmd).args(args).output() {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            Err(if !err.is_empty() { err } else if !out.is_empty() { out } else { format!("{cmd} failed") })
        }
        Err(_) => Err(format!("{cmd} is not installed")),
    }
}

/// Run a command with optional data on stdin and a time limit; the child is killed when it runs over.
/// Secrets go through `input`, never through `args`: the command line of every process is visible in `ps`.
/// Messages are asked for in English (so errors can be recognised); the character set stays as it was.
pub fn run_input(cmd: &str, args: &[&str], input: Option<&[u8]>, timeout: Duration) -> Result<String, String> {
    let mut c = Command::new(cmd);
    c.args(args).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(all) = std::env::var_os("LC_ALL") {
        c.env_remove("LC_ALL").env("LANG", all);
    }
    c.env_remove("LANGUAGE").env("LC_MESSAGES", "C");
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(format!("{cmd} is not installed")),
        Err(e) => return Err(format!("{cmd} could not be started: {e}")),
    };
    if let (Some(mut stdin), Some(data)) = (child.stdin.take(), input) {
        // on its own thread: a child that never reads stdin must not block us
        let data = data.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
    }
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match other {
                    Err(e) => format!("{cmd}: {e}"),
                    _ => format!("{cmd} did not answer within {} s", timeout.as_secs()),
                });
            }
        }
    };
    // a grandchild could keep the pipes open: wait a moment, not forever
    let grab = |rx: Receiver<Vec<u8>>| String::from_utf8_lossy(&rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default()).into_owned();
    let (stdout, stderr) = (grab(out), grab(err));
    if status.success() {
        return Ok(stdout);
    }
    let (err, out) = (stderr.trim(), stdout.trim());
    Err(if !err.is_empty() { err.to_string() } else if !out.is_empty() { out.to_string() } else { format!("{cmd} failed") })
}

/// Read a pipe to the end on a thread.
fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> Receiver<Vec<u8>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_end(&mut buf);
        }
        let _ = tx.send(buf);
    });
    rx
}

pub fn have(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Background value: fetch on a thread, poll every frame.
pub struct Bg<T> {
    rx: Option<Receiver<T>>,
    pub value: Option<T>,
}

impl<T> Default for Bg<T> {
    fn default() -> Self {
        Self { rx: None, value: None }
    }
}

impl<T: Send + 'static> Bg<T> {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn fetch(&mut self, ctx: &Context, f: impl FnOnce() -> T + Send + 'static) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            if let Ok(v) = rx.try_recv() {
                self.value = Some(v);
                self.rx = None;
            }
        }
    }
}

/// Fire-and-forget actions whose result is shown as a message.
#[derive(Default)]
pub struct Jobs {
    pending: Vec<Receiver<(String, Result<String, String>)>>,
}

impl Jobs {
    pub fn spawn(&mut self, ctx: &Context, label: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
        let (tx, rx) = channel();
        self.pending.push(rx);
        let (ctx, label) = (ctx.clone(), label.to_string());
        std::thread::spawn(move || {
            let _ = tx.send((label, f()));
            ctx.request_repaint();
        });
    }

    /// Finished jobs since the last call.
    pub fn finished(&mut self) -> Vec<(String, Result<String, String>)> {
        let mut done = vec![];
        self.pending.retain(|rx| match rx.try_recv() {
            Ok(r) => {
                done.push(r);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        done
    }

    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }
}

// ---------------------------------------------------------------- Wi-Fi

#[derive(Clone, Debug, Default)]
pub struct WifiNet {
    pub ssid: String,
    /// as nmcli shows it: "WPA2", "WPA1 WPA2", "WPA3", "WEP", "WPA2 802.1X", or empty when open
    pub security: String,
    pub signal: u8,
    pub secured: bool,
    pub active: bool,
    pub saved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WifiDetails {
    pub ip: String,
    pub gateway: String,
    pub dns: String,
    pub mac: String,
}

#[derive(Clone, Debug, Default)]
pub struct WifiState {
    pub available: bool,
    pub enabled: bool,
    pub device: String,
    pub nets: Vec<WifiNet>,
    /// Saved wifi profiles: (name, autoconnect)
    pub saved: Vec<(String, bool)>,
    pub details: Option<WifiDetails>,
}

/// Split one line of `nmcli -t` output (fields separated by ':', escaped as '\:').
pub fn split_terse(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    out.last_mut().unwrap().push(n);
                }
            }
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

pub fn wifi_state() -> WifiState {
    let Ok(radio) = run("nmcli", &["radio", "wifi"]) else { return WifiState::default() };
    let mut st = WifiState { available: true, enabled: radio.trim() == "enabled", ..Default::default() };

    if let Ok(devs) = run("nmcli", &["-t", "-f", "DEVICE,TYPE", "dev"]) {
        st.device = devs.lines().map(split_terse).find(|f| f.get(1).is_some_and(|t| t == "wifi")).map(|f| f[0].clone()).unwrap_or_default();
    }
    if let Ok(conns) = run("nmcli", &["-t", "-f", "NAME,TYPE,AUTOCONNECT", "connection", "show"]) {
        for f in conns.lines().map(split_terse) {
            if f.len() >= 3 && f[1] == "802-11-wireless" {
                st.saved.push((f[0].clone(), f[2] == "yes"));
            }
        }
    }
    if st.enabled {
        if let Ok(list) = run("nmcli", &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "dev", "wifi", "list"]) {
            for f in list.lines().map(split_terse) {
                if f.len() < 4 || f[1].is_empty() {
                    continue;
                }
                let net = WifiNet {
                    saved: st.saved.iter().any(|(n, _)| *n == f[1]),
                    ssid: f[1].clone(),
                    signal: f[2].parse().unwrap_or(0),
                    secured: !f[3].is_empty() && f[3] != "--",
                    security: if f[3] == "--" { String::new() } else { f[3].clone() },
                    active: f[0] == "*",
                };
                // the same network often shows up once per access point: keep the strongest
                match st.nets.iter_mut().find(|n| n.ssid == net.ssid) {
                    Some(old) => {
                        old.active |= net.active;
                        if net.signal > old.signal {
                            old.signal = net.signal;
                        }
                    }
                    None => st.nets.push(net),
                }
            }
            st.nets.sort_by(|a, b| b.active.cmp(&a.active).then(b.signal.cmp(&a.signal)));
        }
        if !st.device.is_empty() && st.nets.iter().any(|n| n.active) {
            if let Ok(d) = run("nmcli", &["-t", "-f", "IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,GENERAL.HWADDR", "dev", "show", &st.device]) {
                let mut det = WifiDetails::default();
                for f in d.lines().map(split_terse) {
                    let val = f.get(1).cloned().unwrap_or_default();
                    match f[0].split('[').next().unwrap_or("") {
                        "IP4.ADDRESS" if det.ip.is_empty() => det.ip = val,
                        "IP4.GATEWAY" => det.gateway = val,
                        "IP4.DNS" => {
                            if !det.dns.is_empty() {
                                det.dns.push_str(", ");
                            }
                            det.dns.push_str(&val)
                        }
                        "GENERAL.HWADDR" => det.mac = f[1..].join(":"),
                        _ => {}
                    }
                }
                st.details = Some(det);
            }
        }
    }
    st
}

/// The first UUID in a text (nmcli prints "Connection 'x' (uuid) successfully added.").
fn find_uuid(s: &str) -> Option<String> {
    s.split(|c: char| !(c.is_ascii_hexdigit() || c == '-')).find(|t| t.len() == 36 && t.matches('-').count() == 4).map(str::to_string)
}

/// Key management and the secret's name for a network's security, as nmcli shows it.
fn wifi_key_kind(security: &str) -> Result<(&'static str, &'static str), String> {
    if security.contains("802.1X") {
        return Err("This network uses a company sign-in (802.1X). Set it up with nmtui or nm-connection-editor.".into());
    }
    if security.contains("WEP") {
        return Ok(("none", "802-11-wireless-security.wep-key0"));
    }
    let wpa3_only = security.contains("WPA3") && !security.contains("WPA1") && !security.contains("WPA2");
    Ok((if wpa3_only { "sae" } else { "wpa-psk" }, "802-11-wireless-security.psk"))
}

/// Join a network with a password. The password reaches nmcli on stdin (`passwd-file /dev/stdin`), never on
/// the command line. Without a saved profile one is made first (no secret in it) and removed again when joining
/// fails, as `nmcli dev wifi connect` does; NetworkManager stores the password once the network accepts it.
pub fn wifi_join_secret(ssid: &str, security: &str, password: &str, hidden: bool, profile: Option<&str>) -> Result<String, String> {
    let (uuid, made, secret) = match profile.filter(|p| !p.is_empty()) {
        Some(uuid) => {
            let mgmt = run("nmcli", &["-g", "802-11-wireless-security.key-mgmt", "connection", "show", "uuid", uuid]).unwrap_or_default();
            let secret = if mgmt.trim() == "none" { "802-11-wireless-security.wep-key0" } else { "802-11-wireless-security.psk" };
            (uuid.to_string(), false, secret)
        }
        None => {
            let (mgmt, secret) = wifi_key_kind(security)?;
            let mut args = vec!["connection", "add", "type", "wifi", "con-name", ssid, "ssid", ssid, "wifi-sec.key-mgmt", mgmt];
            if hidden {
                args.extend(["802-11-wireless.hidden", "yes"]);
            }
            let out = run("nmcli", &args)?;
            let uuid = find_uuid(&out).ok_or_else(|| format!("nmcli made no profile for {ssid}"))?;
            (uuid, true, secret)
        }
    };
    let file = format!("{secret}:{password}\n");
    let r = run_input("nmcli", &["--wait", "30", "connection", "up", "uuid", &uuid, "passwd-file", "/dev/stdin"], Some(file.as_bytes()), Duration::from_secs(40));
    if r.is_err() && made {
        let _ = run("nmcli", &["connection", "delete", "uuid", &uuid]);
    }
    r.map(|_| format!("Connected to {ssid}"))
}

// ---------------------------------------------------------------- Bluetooth

#[derive(Clone, Debug, Default)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub trusted: bool,
    pub icon: String,
}

#[derive(Clone, Debug, Default)]
pub struct BtState {
    pub available: bool,
    pub powered: bool,
    pub discoverable: bool,
    pub pairable: bool,
    pub alias: String,
    pub devices: Vec<BtDevice>,
}

pub fn bt_state() -> BtState {
    let Ok(show) = run("bluetoothctl", &["show"]) else { return BtState::default() };
    let field = |name: &str| show.lines().find_map(|l| l.trim().strip_prefix(&format!("{name}:")).map(|v| v.trim().to_string()));
    let mut st = BtState {
        available: show.contains("Controller"),
        powered: field("Powered").as_deref() == Some("yes"),
        discoverable: field("Discoverable").as_deref() == Some("yes"),
        pairable: field("Pairable").as_deref() == Some("yes"),
        alias: field("Alias").unwrap_or_default(),
        devices: vec![],
    };
    if let Ok(list) = run("bluetoothctl", &["devices"]) {
        for l in list.lines() {
            let mut p = l.splitn(3, ' ');
            if p.next() != Some("Device") {
                continue;
            }
            let (Some(mac), name) = (p.next(), p.next().unwrap_or("")) else { continue };
            let info = run("bluetoothctl", &["info", mac]).unwrap_or_default();
            let yes = |k: &str| info.lines().any(|l| l.trim().strip_prefix(&format!("{k}:")).is_some_and(|v| v.trim() == "yes"));
            st.devices.push(BtDevice {
                mac: mac.to_string(),
                name: name.to_string(),
                paired: yes("Paired"),
                connected: yes("Connected"),
                trusted: yes("Trusted"),
                icon: info.lines().find_map(|l| l.trim().strip_prefix("Icon:").map(|v| v.trim().to_string())).unwrap_or_default(),
            });
        }
        st.devices.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.paired.cmp(&a.paired)).then(a.name.cmp(&b.name)));
    }
    st
}

// ---------------------------------------------------------------- Sound

#[derive(Clone, Debug, Default)]
pub struct AudioDev {
    pub id: u32,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub default: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AudioStream {
    pub index: u32,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AudioCard {
    pub name: String,
    pub description: String,
    pub active: String,
    pub profiles: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct AudioState {
    pub available: bool,
    pub sinks: Vec<AudioDev>,
    pub sources: Vec<AudioDev>,
    pub streams: Vec<AudioStream>,
    pub cards: Vec<AudioCard>,
}

fn parse_wpctl(status: &str, section: &str) -> Vec<AudioDev> {
    let mut out = vec![];
    let mut inside = false;
    for line in status.lines() {
        let t = line.trim_start_matches(|c: char| c == '│' || c == ' ' || c == '├' || c == '└' || c == '─');
        if t.starts_with(section) {
            inside = true;
            continue;
        }
        if inside {
            // a new heading ends the section
            if t.trim().is_empty() || (t.ends_with(':') && !t.contains('[')) {
                if out.is_empty() && t.trim().is_empty() {
                    continue;
                }
                break;
            }
            let default = t.starts_with('*');
            let t = t.trim_start_matches('*').trim();
            let Some((id, rest)) = t.split_once('.') else { continue };
            let Ok(id) = id.trim().parse::<u32>() else { continue };
            let (name, vol) = match rest.rsplit_once('[') {
                Some((n, v)) => (n.trim().to_string(), v.trim_end_matches(']').to_string()),
                None => (rest.trim().to_string(), String::new()),
            };
            let volume = vol.split_whitespace().skip_while(|w| *w != "vol:").nth(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
            out.push(AudioDev { id, name, volume, muted: vol.split_whitespace().any(|w| w.starts_with("MUTED")), default });
        }
    }
    out
}

pub fn audio_state() -> AudioState {
    let Ok(status) = run("wpctl", &["status"]) else { return AudioState::default() };
    let mut st = AudioState { available: true, ..Default::default() };
    st.sinks = parse_wpctl(&status, "Sinks:");
    st.sources = parse_wpctl(&status, "Sources:");

    if let Ok(j) = run("pactl", &["-f", "json", "list", "sink-inputs"]) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&j) {
            for s in v.as_array().into_iter().flatten() {
                let pct = s["volume"].as_object().and_then(|m| m.values().next()).and_then(|c| c["value_percent"].as_str()).and_then(|p| p.trim_end_matches('%').parse::<f32>().ok()).unwrap_or(100.0);
                st.streams.push(AudioStream {
                    index: s["index"].as_u64().unwrap_or(0) as u32,
                    name: s["properties"]["application.name"].as_str().or(s["properties"]["media.name"].as_str()).unwrap_or("Unknown app").to_string(),
                    volume: pct / 100.0,
                    muted: s["mute"].as_bool().unwrap_or(false),
                });
            }
        }
    }
    if let Ok(j) = run("pactl", &["-f", "json", "list", "cards"]) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&j) {
            for c in v.as_array().into_iter().flatten() {
                let mut profiles: Vec<(String, String)> = c["profiles"]
                    .as_object()
                    .map(|m| {
                        m.iter()
                            .filter(|(_, p)| p["available"].as_bool().unwrap_or(true))
                            .map(|(k, p)| (k.clone(), p["description"].as_str().unwrap_or(k).to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                profiles.sort();
                st.cards.push(AudioCard {
                    name: c["name"].as_str().unwrap_or("").to_string(),
                    description: c["properties"]["device.description"].as_str().unwrap_or("Sound card").to_string(),
                    active: c["active_profile"].as_str().unwrap_or("").to_string(),
                    profiles,
                });
            }
        }
    }
    st
}

// ---------------------------------------------------------------- Brightness and power

#[derive(Clone, Debug, Default)]
pub struct PowerState {
    pub brightness: Option<f32>,
    pub battery: Option<(u32, String)>,
    pub profile: Option<(String, Vec<String>)>,
}

pub fn power_state() -> PowerState {
    let mut st = PowerState::default();
    if let Ok(b) = run("brightnessctl", &["-m"]) {
        // device,class,current,percent,max
        if let Some(p) = b.lines().next().and_then(|l| l.split(',').nth(3)) {
            st.brightness = p.trim_end_matches('%').parse::<f32>().ok().map(|v| v / 100.0);
        }
    }
    let bat = std::fs::read_dir("/sys/class/power_supply")
        .ok()
        .and_then(|d| d.flatten().find(|e| e.file_name().to_string_lossy().starts_with("BAT")).map(|e| e.path()));
    if let Some(p) = bat {
        let cap = std::fs::read_to_string(p.join("capacity")).ok().and_then(|c| c.trim().parse().ok());
        let status = std::fs::read_to_string(p.join("status")).unwrap_or_default().trim().to_string();
        if let Some(c) = cap {
            st.battery = Some((c, status));
        }
    }
    if have("powerprofilesctl") {
        if let (Ok(cur), Ok(list)) = (run("powerprofilesctl", &["get"]), run("powerprofilesctl", &["list"])) {
            let names: Vec<String> = list
                .lines()
                .filter_map(|l| {
                    let t = l.trim().trim_start_matches('*').trim();
                    t.strip_suffix(':').map(str::to_string)
                })
                .collect();
            st.profile = Some((cur.trim().to_string(), names));
        }
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_split_handles_escapes() {
        assert_eq!(split_terse("*:My\\:Net:77:WPA2"), vec!["*", "My:Net", "77", "WPA2"]);
        assert_eq!(split_terse(":Open::"), vec!["", "Open", "", ""]);
    }

    #[test]
    fn uuid_from_nmcli_add() {
        let out = "Connection 'Cafe (2)' (0b6e2a51-7d4c-4c8e-9a5e-2f3c1d9b8a70) successfully added.\n";
        assert_eq!(find_uuid(out).as_deref(), Some("0b6e2a51-7d4c-4c8e-9a5e-2f3c1d9b8a70"));
        assert_eq!(find_uuid("Error: failed"), None);
    }

    #[test]
    fn wifi_key_kinds() {
        assert_eq!(wifi_key_kind("WPA1 WPA2").unwrap().0, "wpa-psk");
        assert_eq!(wifi_key_kind("WPA2 WPA3").unwrap().0, "wpa-psk");
        assert_eq!(wifi_key_kind("WPA3").unwrap().0, "sae");
        assert_eq!(wifi_key_kind("WEP").unwrap().1, "802-11-wireless-security.wep-key0");
        assert!(wifi_key_kind("WPA2 802.1X").is_err());
    }

    #[test]
    fn run_input_passes_stdin_and_times_out() {
        assert_eq!(run_input("cat", &[], Some(b"secret-on-stdin"), Duration::from_secs(5)).unwrap(), "secret-on-stdin");
        let t = Instant::now();
        assert!(run_input("sleep", &["5"], None, Duration::from_millis(200)).unwrap_err().contains("did not answer"));
        assert!(t.elapsed() < Duration::from_secs(2));
        assert!(run_input("oxide-no-such-tool", &[], None, Duration::from_secs(1)).unwrap_err().contains("not installed"));
    }

    #[test]
    fn wpctl_sections() {
        // as `wpctl status` prints it (PipeWire 1.x): "[vol: 0.55 MUTED]"
        let s = "Audio\n ├─ Devices:\n │     110. Foo [alsa]\n │  \n ├─ Sinks:\n │      76. HDMI [vol: 1.00]\n │  *   97. Speaker [vol: 0.55 MUTED]\n │  \n ├─ Sources:\n │  *   73. Mic [vol: 0.94]\n │  \n ├─ Filters:\n";
        let sinks = parse_wpctl(s, "Sinks:");
        assert_eq!(sinks.len(), 2);
        assert!(!sinks[0].muted && !sinks[0].default);
        assert!(sinks[1].default && sinks[1].muted);
        assert!((sinks[1].volume - 0.55).abs() < 1e-6);
        let sources = parse_wpctl(s, "Sources:");
        assert_eq!(sources.len(), 1);
        assert!(sources[0].default && !sources[0].muted);
    }

    #[test]
    fn wpctl_mute_older_format() {
        // the format the parser was first written against; keep reading it
        let s = " ├─ Sinks:\n │  *   97. Speaker [vol: 0.40 MUTED()]\n │  \n";
        let sinks = parse_wpctl(s, "Sinks:");
        assert!(sinks[0].muted);
        assert!((sinks[0].volume - 0.40).abs() < 1e-6);
    }
}
