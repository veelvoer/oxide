//! Console mode: the Guide (Xbox / PS) button opens the Oxide console, a full-screen interface made for a controller (the shell's
//! Console.qml). The controller does NOT drive the desktop: no pointer, no clicks, no shortcuts. While the console is open the
//! controller is turned into arrow keys, Enter and Escape for that one interface (and grabbed, so a game behind it does not
//! also receive the presses). Controllers are read from /dev/input/event* (logind gives game controllers to the active seat).
//!
//! In an app that was started from the console (settings, a browser, not a game) the controller is keyboard and pointer: left
//! stick moves the pointer, right stick scrolls, D-pad arrows, A clicks (Return after the D-pad), X right click, B Escape,
//! Y Tab, LB / RB Page Up / Page Down. The Guide button goes back to the console.
//!
//! In a game (fullscreen, Steam / Proton, gamescope, captured pointer) the controller belongs to the game: a short press of the
//! Guide button stays with Steam, a long press (0.6 s) opens the console over the game.
use std::{fs::File, io::Read, os::fd::AsRawFd, os::unix::fs::OpenOptionsExt, time::Instant};

use oxide_config::Action;

use crate::state::Oxide;

const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const ABS_RX: u16 = 3;
const ABS_RY: u16 = 4;
const ABS_HAT0X: u16 = 16;
const ABS_HAT0Y: u16 = 17;
const BTN_SOUTH: u16 = 0x130;
const BTN_EAST: u16 = 0x131;
const BTN_NORTH: u16 = 0x133;
const BTN_WEST: u16 = 0x134;
const BTN_TL: u16 = 0x136;
const BTN_TR: u16 = 0x137;
const BTN_SELECT: u16 = 0x13a;
const BTN_START: u16 = 0x13b;
const BTN_MODE: u16 = 0x13c;

extern "C" {
    fn ioctl(fd: i32, request: u64, ...) -> i32;
}

/// The key the console interface gets for a controller button (pure, so it can be tested without a controller).
/// A: Return, B: Escape, X: F1, Y: F2, LB / RB: Page Up / Page Down (previous / next page), Start: F10 (Settings), Select: F9 (Home); Guide: F12 (quick menu).
pub fn button_key(code: u16) -> Option<&'static str> {
    Some(match code {
        BTN_SOUTH => "Return",
        BTN_EAST => "Escape",
        BTN_WEST => "F1",
        BTN_NORTH => "F2",
        BTN_TL => "Prior",
        BTN_TR => "Next",
        BTN_START => "F10",
        BTN_SELECT => "F9",
        _ => return None,
    })
}

/// The key an app gets for a controller button; A and X are the mouse there (see `pad_tick`).
pub fn app_key(code: u16) -> Option<&'static str> {
    Some(match code {
        BTN_EAST => "Escape",
        BTN_NORTH => "Tab",
        BTN_TL => "Prior",
        BTN_TR => "Next",
        _ => return None,
    })
}

/// Pointer speed (or scrolling) for a stick axis: still inside the dead zone, slow near it, fast at the edge.
pub fn stick_speed(v: f32, max: f64) -> f64 {
    const DEAD: f32 = 0.18;
    let m = ((v.abs() - DEAD) / (1.0 - DEAD)).clamp(0.0, 1.0) as f64;
    m * m * max * v.signum() as f64
}

/// The direction a stick (-1..1 on both axes) or the D-pad points in; the stronger axis wins, a dead zone keeps it still.
pub fn direction(x: f32, y: f32) -> Option<&'static str> {
    const T: f32 = 0.55;
    if x.abs().max(y.abs()) < T {
        return None;
    }
    Some(if x.abs() >= y.abs() {
        if x < 0.0 { "Left" } else { "Right" }
    } else if y < 0.0 {
        "Up"
    } else {
        "Down"
    })
}

/// Where a controller reports its X and Y buttons. The kernel names them twice: BTN_X is BTN_NORTH and BTN_Y is BTN_WEST.
/// Sony and Nintendo drivers go by place (left button = WEST), all others by letter (X = BTN_X), also when X is on the left.
/// Everything here goes by place, so for the others the two are swapped.
fn by_place(code: u16, driver: &str) -> u16 {
    let place = ["playstation", "sony", "nintendo"].iter().any(|d| driver.contains(d));
    match code {
        BTN_NORTH if !place => BTN_WEST,
        BTN_WEST if !place => BTN_NORTH,
        c => c,
    }
}

/// The name of the kernel driver behind /sys/class/input/<event>: the first one going up from the input device.
fn driver_of(event: &str) -> String {
    let Ok(mut dir) = std::fs::canonicalize(format!("/sys/class/input/{event}/device")) else { return String::new() };
    while dir.starts_with("/sys/devices") {
        if let Ok(d) = std::fs::read_link(dir.join("driver")) {
            return d.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        }
        if !dir.pop() {
            break;
        }
    }
    String::new()
}

/// The controller Steam makes for games out of the real one: the same presses a second time.
fn is_steam_copy(event: &str) -> bool {
    let id = |f: &str| std::fs::read_to_string(format!("/sys/class/input/{event}/device/id/{f}")).unwrap_or_default().trim().to_lowercase();
    id("vendor") == "28de" && id("product") == "11ff"
}

struct Dev {
    file: File,
    driver: String,
    steam_copy: bool,
    path: String,
    /// (min, max) of the left stick X, Y and the right stick X, Y
    range: [(i32, i32); 4],
    grabbed: bool,
}

#[derive(Default)]
pub struct PadState {
    devs: Vec<Dev>,
    /// left stick, -1..1
    stick: [f32; 2],
    /// right stick
    right: [f32; 2],
    /// D-pad
    hat: [i32; 2],
    last_scan: Option<Instant>,
    /// /dev/input when it was last looked through: it changes when a device comes or goes
    dev_input: Option<std::time::SystemTime>,
    /// the direction being held and when it repeats next
    held_dir: Option<(&'static str, Instant)>,
    /// the Guide button went down while a game had the focus: only a long press is ours (a short one belongs to Steam / the game)
    guide_down: Option<Instant>,
    /// an app: the D-pad was used last, so A is Return (else it is a click where the pointer is)
    keys_last: bool,
    /// the mouse button a controller button holds down now
    mouse_down: Option<(u16, u32)>,
}

fn is_gamepad(event: &str) -> bool {
    let caps = std::fs::read_to_string(format!("/sys/class/input/{event}/device/capabilities/key")).unwrap_or_default();
    let words: Vec<u64> = caps.split_whitespace().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
    let bit = |n: usize| words.len().checked_sub(1 + n / 64).and_then(|i| words.get(i)).is_some_and(|w| w >> (n % 64) & 1 == 1);
    bit(BTN_SOUTH as usize) && bit(BTN_START as usize)
}

fn abs_range(file: &File, axis: u16) -> (i32, i32) {
    let mut info = [0i32; 6];
    // EVIOCGABS(axis): read, 24 bytes, type 'E', number 0x40 + axis
    let req = (2u64 << 30) | (24u64 << 16) | ((b'E' as u64) << 8) | (0x40 + axis as u64);
    let ok = unsafe { ioctl(file.as_raw_fd(), req, info.as_mut_ptr()) } == 0;
    if ok && info[2] > info[1] { (info[1], info[2]) } else { (-32768, 32767) }
}

/// EVIOCGRAB: while grabbed nobody else (a game behind the console) gets this controller's events.
fn grab(file: &File, on: bool) -> bool {
    let req = (1u64 << 30) | (4u64 << 16) | ((b'E' as u64) << 8) | 0x90;
    unsafe { ioctl(file.as_raw_fd(), req, on as i32) == 0 }
}

impl PadState {
    pub fn release(&mut self) {
        self.held_dir = None;
    }

    fn scan(&mut self) {
        // tests on a PC with a live session: leave the real controller alone
        if std::env::var_os("OXIDE_NO_PAD").is_some() {
            return;
        }
        let changed = std::fs::metadata("/dev/input").and_then(|m| m.modified()).ok();
        if changed.is_some() && changed == self.dev_input {
            return;
        }
        self.devs.retain(|d| std::path::Path::new(&d.path).exists());
        let mut denied = false;
        let Ok(rd) = std::fs::read_dir("/sys/class/input") else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let path = format!("/dev/input/{name}");
            if !name.starts_with("event") || self.devs.iter().any(|d| d.path == path) || !is_gamepad(&name) {
                continue;
            }
            let file = std::fs::OpenOptions::new().read(true).custom_flags(0o4000).open(&path);
            denied |= file.is_err();
            if let Ok(file) = file {
                let range = [abs_range(&file, ABS_X), abs_range(&file, ABS_Y), abs_range(&file, ABS_RX), abs_range(&file, ABS_RY)];
                tracing::info!("console mode: controller {path}");
                self.devs.push(Dev { file, driver: driver_of(&name), steam_copy: is_steam_copy(&name), path, range, grabbed: false });
            }
        }
        // (right after plugging in, logind has not given access yet: look again)
        self.dev_input = if denied { None } else { changed };
    }

    fn set_grab(&mut self, on: bool) {
        for d in &mut self.devs {
            // per controller: one that came back while the console is open is not grabbed yet
            if d.grabbed != on {
                d.grabbed = grab(&d.file, on) && on;
            }
        }
    }
}

impl Oxide {
    /// A game (or anything that wants every input for itself) has the focus: a fullscreen window, a Steam / Proton game or
    /// gamescope, or a program that has captured the pointer. The pointer jump of "cursor follows focus" and the controller keep
    /// out of its way.
    /// The focused window was started from the console: the Guide button comes back to the console at once.
    pub fn focused_from_console(&self) -> bool {
        self.focus.as_ref().and_then(|w| self.win_idx(w)).is_some_and(|i| self.wins[i].from_console)
    }

    pub fn gaming(&self) -> bool {
        if self.constraint_surface.is_some() {
            return true;
        }
        let Some(i) = self.focus.as_ref().and_then(|w| self.win_idx(w)) else { return false };
        let w = &self.wins[i];
        if w.fullscreen {
            return true;
        }
        let (app, _) = crate::wm::window_info(&w.window);
        let app = app.to_lowercase();
        app.starts_with("steam_app_") || app.starts_with("gamescope") || app.ends_with(".exe")
    }

    /// The controller is used: no idle lock, no sleep.
    fn pad_activity(&mut self) {
        self.last_input = Instant::now();
        self.idle_notifier_state.notify_activity(&self.seat);
    }

    /// The controller is keyboard and pointer for the focused app (it was started from the console and is not a game).
    fn pad_drives_app(&self) -> bool {
        !self.console_open && !self.locked() && self.focus.as_ref().and_then(|w| self.win_idx(w)).is_some_and(|i| self.wins[i].pad_drives)
    }

    fn pad_click(&mut self, button: u32, down: bool) {
        let button = if button == 0x111 { "right" } else { "left" }.to_string();
        let _ = self.inject(oxide_ipc::InputCmd::Button { button, pressed: down });
    }

    fn pad_release_mouse(&mut self) {
        if let Some((_, b)) = self.pad.mouse_down.take() {
            self.pad_click(b, false);
        }
    }

    /// Open or close the console interface (the shell shows it; the controller then drives it).
    pub fn set_console(&mut self, on: bool) {
        if self.console_open == on {
            return;
        }
        self.console_open = on;
        self.console_closed_at = (!on).then(Instant::now);
        self.pad.held_dir = None;
        let f = if on { "openConsole" } else { "closeConsole" };
        self.dispatch_action(&Action::Exec(format!("oxide-ctl ipc shell {f}")));
    }

    /// Called every 16 ms while the console is open and every 50 ms otherwise (every 3 s while no controller is connected).
    pub fn pad_tick(&mut self) -> std::time::Duration {
        use std::time::Duration;
        if !self.config.desktop.console {
            if !self.pad.devs.is_empty() {
                self.pad.set_grab(false);
                self.pad = PadState::default();
            }
            if self.console_open {
                self.set_console(false);
            }
            return Duration::from_secs(3);
        }
        let now = Instant::now();
        if self.pad.last_scan.is_none_or(|t| now.duration_since(t) > Duration::from_secs(3)) {
            self.pad.last_scan = Some(now);
            self.pad.scan();
        }
        if self.pad.devs.is_empty() {
            return Duration::from_secs(3);
        }
        // read what the controllers sent
        let mut events = vec![];
        let mut gone = vec![];
        for (n, d) in self.pad.devs.iter_mut().enumerate() {
            let mut buf = [0u8; 24 * 64];
            loop {
                match d.file.read(&mut buf) {
                    Ok(0) => break,
                    Ok(len) => {
                        for ev in buf[..len].chunks_exact(24) {
                            let ty = u16::from_ne_bytes([ev[16], ev[17]]);
                            let code = u16::from_ne_bytes([ev[18], ev[19]]);
                            let val = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
                            events.push((n, ty, code, val));
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        gone.push(n);
                        break;
                    }
                }
            }
        }
        // Steam's copy counts only when it is the only one that can be read
        let real = self.pad.devs.iter().any(|d| !d.steam_copy);
        for (n, ty, code, val) in events {
            if real && self.pad.devs[n].steam_copy {
                continue;
            }
            let code = if ty == EV_KEY { by_place(code, &self.pad.devs[n].driver) } else { code };
            // the controller is in use (a button, the d-pad, a stick pushed well over): the pointer goes away until the mouse moves
            let used = match (ty, code) {
                (EV_KEY, _) => val == 1,
                (EV_ABS, ABS_HAT0X | ABS_HAT0Y) => val != 0,
                (EV_ABS, ABS_X | ABS_Y | ABS_RX | ABS_RY) => {
                    let i = match code {
                        ABS_X => 0,
                        ABS_Y => 1,
                        ABS_RX => 2,
                        _ => 3,
                    };
                    let (lo, hi) = self.pad.devs[n].range[i];
                    (((val - lo) as f32 / (hi - lo).max(1) as f32) * 2.0 - 1.0).abs() > 0.5
                }
                _ => false,
            };
            if used && !self.pad_cursor_hidden && !self.pad_drives_app() {
                self.pad_cursor_hidden = true;
                self.dirty = true;
            }
            match ty {
                EV_ABS => match code {
                    ABS_X | ABS_Y => {
                        let i = (code == ABS_Y) as usize;
                        let (lo, hi) = self.pad.devs[n].range[i];
                        self.pad.stick[i] = ((val - lo) as f32 / (hi - lo).max(1) as f32) * 2.0 - 1.0;
                    }
                    ABS_RX | ABS_RY => {
                        let i = (code == ABS_RY) as usize;
                        let (lo, hi) = self.pad.devs[n].range[2 + i];
                        self.pad.right[i] = ((val - lo) as f32 / (hi - lo).max(1) as f32) * 2.0 - 1.0;
                    }
                    ABS_HAT0X => self.pad.hat[0] = val,
                    ABS_HAT0Y => self.pad.hat[1] = val,
                    _ => {}
                },
                EV_KEY if code == BTN_MODE && val == 1 && self.locked() => self.pad_activity(),
                EV_KEY if code == BTN_MODE && val == 1 => {
                    self.pad_activity();
                    if self.console_open {
                        // inside the console the Guide button is its quick menu (B on the home page leaves)
                        let _ = self.tap_key("F12", &[]);
                    } else if self.gaming() && !self.console_session && !self.focused_from_console() {
                        self.pad.guide_down = Some(Instant::now());
                    } else {
                        self.set_console(true);
                    }
                }
                EV_KEY if code == BTN_MODE && val == 0 => self.pad.guide_down = None,
                // (on the lock screen the same keys move over its on-screen keyboard)
                EV_KEY if val == 1 && (self.console_open || self.locked()) => {
                    self.pad_activity();
                    if let Some(k) = button_key(code) {
                        let _ = self.tap_key(k, &[]);
                    }
                }
                EV_KEY if val == 1 && self.pad_drives_app() => {
                    self.pad_activity();
                    match code {
                        BTN_SOUTH if self.pad.keys_last => {
                            let _ = self.tap_key("Return", &[]);
                        }
                        BTN_SOUTH | BTN_WEST if self.pad.mouse_down.is_none() => {
                            let b = if code == BTN_SOUTH { 0x110 } else { 0x111 };
                            self.pad.mouse_down = Some((code, b));
                            self.pad_click(b, true);
                        }
                        _ => {
                            if let Some(k) = app_key(code) {
                                let _ = self.tap_key(k, &[]);
                            }
                        }
                    }
                }
                // let go wherever the focus is by now: a mouse button must not stay down
                EV_KEY if val == 0 && self.pad.mouse_down.is_some_and(|(c, _)| c == code) => self.pad_release_mouse(),
                _ => {}
            }
        }
        for n in gone.into_iter().rev() {
            self.pad.devs.remove(n);
            self.pad.stick = [0.0; 2];
            self.pad.right = [0.0; 2];
            self.pad_release_mouse();
            self.pad.hat = [0; 2];
        }
        // the console just closed: what is seen (the game) gets the focus, whatever the order in which things closed
        if let Some(t) = self.console_closed_at {
            if self.console_open || now.duration_since(t) > Duration::from_secs(4) {
                self.console_closed_at = None;
            } else {
                self.focus_visible_game();
            }
        }
        // a long press of the Guide button in a game
        if self.pad.guide_down.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(600)) {
            self.pad.guide_down = None;
            self.set_console(true);
        }
        // the console is open: the controller is the console's alone, and the arrows repeat while held
        let open = self.console_open || self.locked();
        let app = !open && self.pad_drives_app();
        if !app {
            self.pad_release_mouse();
        }
        // in an app too: Steam's desktop layout would move the pointer a second time
        self.pad.set_grab(open || app);
        if open || app {
            let hat = direction(self.pad.hat[0] as f32, self.pad.hat[1] as f32);
            let dir = if app { hat } else { hat.or_else(|| direction(self.pad.stick[0], self.pad.stick[1])) };
            if app {
                self.pad.keys_last |= hat.is_some();
                let (dx, dy) = (stick_speed(self.pad.stick[0], 24.0), stick_speed(self.pad.stick[1], 24.0));
                if dx != 0.0 || dy != 0.0 {
                    self.pad.keys_last = false;
                    self.pad_activity();
                    let _ = self.inject(oxide_ipc::InputCmd::MoveBy { dx, dy });
                }
                let (sx, sy) = (stick_speed(self.pad.right[0], 14.0), stick_speed(self.pad.right[1], 14.0));
                if sx != 0.0 || sy != 0.0 {
                    self.pad_activity();
                    let _ = self.inject(oxide_ipc::InputCmd::Scroll { dx: sx, dy: sy });
                }
            }
            match (dir, self.pad.held_dir) {
                (Some(d), Some((h, next))) if d == h => {
                    if now >= next {
                        self.pad.held_dir = Some((d, now + Duration::from_millis(90)));
                        let _ = self.tap_key(d, &[]);
                    }
                }
                (Some(d), _) => {
                    self.pad.held_dir = Some((d, now + Duration::from_millis(380)));
                    self.pad_activity();
                    let _ = self.tap_key(d, &[]);
                }
                (None, _) => self.pad.held_dir = None,
            }
            return Duration::from_millis(16);
        }
        Duration::from_millis(50)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_become_keys_for_the_console() {
        assert_eq!(button_key(BTN_SOUTH), Some("Return"));
        assert_eq!(button_key(BTN_EAST), Some("Escape"));
        assert_eq!(button_key(BTN_TL), Some("Prior"));
        assert_eq!(button_key(BTN_MODE), None);
        assert_eq!(button_key(0x999), None);
    }

    #[test]
    fn x_and_y_go_by_place() {
        // xpad: the button marked X (left) is BTN_X = BTN_NORTH
        assert_eq!(by_place(BTN_NORTH, "xpad"), BTN_WEST);
        assert_eq!(by_place(BTN_WEST, "xpadneo"), BTN_NORTH);
        // a DualSense: square (left) is BTN_WEST
        assert_eq!(by_place(BTN_WEST, "playstation"), BTN_WEST);
        assert_eq!(by_place(BTN_SOUTH, "xpad"), BTN_SOUTH);
    }

    #[test]
    fn sticks_move_the_pointer() {
        assert_eq!(stick_speed(0.1, 24.0), 0.0);
        assert_eq!(stick_speed(1.0, 24.0), 24.0);
        assert_eq!(stick_speed(-1.0, 24.0), -24.0);
        assert!(stick_speed(0.5, 24.0) < 6.0);
        assert_eq!(app_key(BTN_EAST), Some("Escape"));
        assert_eq!(app_key(BTN_SOUTH), None);
    }

    #[test]
    fn directions() {
        assert_eq!(direction(0.2, -0.3), None);
        assert_eq!(direction(-0.9, 0.2), Some("Left"));
        assert_eq!(direction(0.1, -0.9), Some("Up"));
        assert_eq!(direction(0.1, 0.9), Some("Down"));
        assert_eq!(direction(1.0, 0.0), Some("Right"));
        // the D-pad reports -1, 0, 1
        assert_eq!(direction(0.0, 1.0), Some("Down"));
    }
}
