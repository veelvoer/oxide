//! Console mode: the Guide (Xbox / PS) button opens the Oxide console, a full-screen interface made for a controller (the shell's
//! Console.qml). The controller does NOT drive the desktop: no pointer, no clicks, no shortcuts. While the console is open the
//! controller is turned into arrow keys, Enter and Escape for that one interface (and grabbed, so a game behind it does not
//! also receive the presses). Controllers are read from /dev/input/event* (logind gives game controllers to the active seat).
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

struct Dev {
    file: File,
    path: String,
    /// (min, max) of the left stick: X, Y
    range: [(i32, i32); 2],
    grabbed: bool,
}

#[derive(Default)]
pub struct PadState {
    devs: Vec<Dev>,
    /// left stick, -1..1
    stick: [f32; 2],
    /// D-pad
    hat: [i32; 2],
    last_scan: Option<Instant>,
    /// the direction being held and when it repeats next
    held_dir: Option<(&'static str, Instant)>,
    /// the Guide button went down while a game had the focus: only a long press is ours (a short one belongs to Steam / the game)
    guide_down: Option<Instant>,
    grabbing: bool,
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
        self.devs.retain(|d| std::path::Path::new(&d.path).exists());
        let Ok(rd) = std::fs::read_dir("/sys/class/input") else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let path = format!("/dev/input/{name}");
            if !name.starts_with("event") || self.devs.iter().any(|d| d.path == path) || !is_gamepad(&name) {
                continue;
            }
            if let Ok(file) = std::fs::OpenOptions::new().read(true).custom_flags(0o4000).open(&path) {
                let range = [abs_range(&file, ABS_X), abs_range(&file, ABS_Y)];
                tracing::info!("console mode: controller {path}");
                self.devs.push(Dev { file, path, range, grabbed: false });
            }
        }
    }

    fn set_grab(&mut self, on: bool) {
        if self.grabbing == on {
            return;
        }
        self.grabbing = on;
        for d in &mut self.devs {
            d.grabbed = grab(&d.file, on) && on;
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

    /// Open or close the console interface (the shell shows it; the controller then drives it).
    pub fn set_console(&mut self, on: bool) {
        if self.console_open == on {
            return;
        }
        self.console_open = on;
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
        if self.pad.devs.is_empty() && self.pad.last_scan.is_none_or(|t| now.duration_since(t) > Duration::from_secs(3)) {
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
        for (n, ty, code, val) in events {
            match ty {
                EV_ABS => match code {
                    ABS_X | ABS_Y => {
                        let i = (code == ABS_Y) as usize;
                        let (lo, hi) = self.pad.devs[n].range[i];
                        self.pad.stick[i] = ((val - lo) as f32 / (hi - lo).max(1) as f32) * 2.0 - 1.0;
                    }
                    ABS_HAT0X => self.pad.hat[0] = val,
                    ABS_HAT0Y => self.pad.hat[1] = val,
                    _ => {}
                },
                EV_KEY if code == BTN_MODE && val == 1 => {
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
                EV_KEY if val == 1 && self.console_open => {
                    if let Some(k) = button_key(code) {
                        self.idle_notifier_state.notify_activity(&self.seat);
                        let _ = self.tap_key(k, &[]);
                    }
                }
                _ => {}
            }
        }
        for n in gone.into_iter().rev() {
            self.pad.devs.remove(n);
            self.pad.stick = [0.0; 2];
            self.pad.hat = [0; 2];
        }
        // a long press of the Guide button in a game
        if self.pad.guide_down.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(600)) {
            self.pad.guide_down = None;
            self.set_console(true);
        }
        // the console is open: the controller is the console's alone, and the arrows repeat while held
        let open = self.console_open;
        self.pad.set_grab(open);
        if open {
            let dir = direction(self.pad.hat[0] as f32, self.pad.hat[1] as f32).or_else(|| direction(self.pad.stick[0], self.pad.stick[1]));
            match (dir, self.pad.held_dir) {
                (Some(d), Some((h, next))) if d == h => {
                    if now >= next {
                        self.pad.held_dir = Some((d, now + Duration::from_millis(90)));
                        let _ = self.tap_key(d, &[]);
                    }
                }
                (Some(d), _) => {
                    self.pad.held_dir = Some((d, now + Duration::from_millis(380)));
                    self.idle_notifier_state.notify_activity(&self.seat);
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
