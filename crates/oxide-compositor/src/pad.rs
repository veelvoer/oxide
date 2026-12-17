//! Console mode: the whole desktop with a game controller. Gamepads are read straight from /dev/input/event* (the session
//! user may open them: logind gives game controllers to the active seat). Only while `desktop.console` is on.
//!
//! Left stick: pointer. Right stick: scroll. A: click. B: Escape. X: right click. Y: launcher. D-pad: focus left/right/up/down.
//! LB / RB: previous / next workspace. Select: overview. Start: quick settings. L3: fullscreen. Guide (Xbox / PS) button: the
//! Super overlay. While a game has the focus (fullscreen, Steam / Proton, gamescope, or a captured pointer) the controller
//! belongs to the game: nothing moves, and only a long press (0.6 s) of the Guide button is ours, a short one is Steam's.
use std::{fs::File, io::Read, os::fd::AsRawFd, os::unix::fs::OpenOptionsExt, time::Instant};

use oxide_config::Action;
use oxide_ipc::InputCmd;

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
const BTN_THUMBL: u16 = 0x13d;

extern "C" {
    fn ioctl(fd: i32, request: u64, ...) -> i32;
}

/// What a button does.
#[derive(Debug, PartialEq)]
pub enum PadAct {
    Act(Action),
    Click(&'static str),
    Key(&'static str),
    Overlay,
}

/// The button map (pure, so it can be tested without a controller). `fullscreen`: a program is fullscreen and keeps the buttons.
pub fn button_act(code: u16, fullscreen: bool) -> Option<PadAct> {
    use oxide_config::Dir;
    if code == BTN_MODE {
        return Some(PadAct::Overlay);
    }
    if fullscreen {
        return None;
    }
    Some(match code {
        BTN_SOUTH => PadAct::Click("left"),
        BTN_EAST => PadAct::Key("Escape"),
        BTN_NORTH => PadAct::Click("right"),
        BTN_WEST => PadAct::Act(Action::Exec("oxide-ctl ipc shell toggleLauncher".into())),
        BTN_TL => PadAct::Act(Action::WorkspaceRel(-1)),
        BTN_TR => PadAct::Act(Action::WorkspaceRel(1)),
        BTN_SELECT => PadAct::Act(Action::ToggleOverview),
        BTN_START => PadAct::Act(Action::Exec("oxide-ctl ipc shell toggleControlCenter".into())),
        BTN_THUMBL => PadAct::Act(Action::ToggleFullscreen),
        0x220 => PadAct::Act(Action::FocusDir(Dir::Up)),
        0x221 => PadAct::Act(Action::FocusDir(Dir::Down)),
        0x222 => PadAct::Act(Action::FocusDir(Dir::Left)),
        0x223 => PadAct::Act(Action::FocusDir(Dir::Right)),
        _ => return None,
    })
}

/// Stick deflection (-1..1) to pointer speed in pixels per second: a dead zone and a curve, slow for precision, fast at the edge.
pub fn stick_speed(v: f32) -> f32 {
    const DEAD: f32 = 0.18;
    if v.abs() < DEAD {
        return 0.0;
    }
    let n = (v.abs() - DEAD) / (1.0 - DEAD);
    v.signum() * n * n * 1600.0
}

struct Dev {
    file: File,
    path: String,
    /// (min, max) of the sticks: X, Y, RX, RY
    range: [(i32, i32); 4],
}

#[derive(Default)]
pub struct PadState {
    devs: Vec<Dev>,
    axes: [f32; 4],
    last_scan: Option<Instant>,
    last_tick: Option<Instant>,
    scroll_acc: f32,
    /// the Guide button went down while a game had the focus: only a long press is ours (a short one belongs to Steam / the game)
    guide_down: Option<Instant>,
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

impl PadState {
    fn scan(&mut self) {
        self.devs.retain(|d| std::path::Path::new(&d.path).exists());
        let Ok(rd) = std::fs::read_dir("/sys/class/input") else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let path = format!("/dev/input/{name}");
            if !name.starts_with("event") || self.devs.iter().any(|d| d.path == path) || !is_gamepad(&name) {
                continue;
            }
            if let Ok(file) = std::fs::OpenOptions::new().read(true).custom_flags(0o4000).open(&path) {
                let range = [abs_range(&file, ABS_X), abs_range(&file, ABS_Y), abs_range(&file, ABS_RX), abs_range(&file, ABS_RY)];
                tracing::info!("console mode: controller {path}");
                self.devs.push(Dev { file, path, range });
            }
        }
    }
}

impl Oxide {
    /// A game (or anything that wants every input for itself) has the focus: a fullscreen window, a Steam / Proton game or
    /// gamescope, or a program that has captured the pointer. Console mode, the pointer warp and the like keep out of its way.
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

    /// Called every 16 ms while console mode is on (slower while there is no controller).
    pub fn pad_tick(&mut self) -> std::time::Duration {
        use std::time::Duration;
        if !self.config.desktop.console {
            if !self.pad.devs.is_empty() {
                self.pad = PadState::default();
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
        // events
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
                EV_ABS => {
                    let ax = |s: &mut PadState, i: usize| {
                        let (lo, hi) = s.devs[n].range[i];
                        s.axes[i] = ((val - lo) as f32 / (hi - lo).max(1) as f32) * 2.0 - 1.0;
                    };
                    match code {
                        ABS_X => ax(&mut self.pad, 0),
                        ABS_Y => ax(&mut self.pad, 1),
                        ABS_RX => ax(&mut self.pad, 2),
                        ABS_RY => ax(&mut self.pad, 3),
                        ABS_HAT0X | ABS_HAT0Y if val != 0 => {
                            let c = match (code, val) {
                                (ABS_HAT0Y, v) if v < 0 => 0x220,
                                (ABS_HAT0Y, _) => 0x221,
                                (_, v) if v < 0 => 0x222,
                                _ => 0x223,
                            };
                            self.pad_button(c);
                        }
                        _ => {}
                    }
                }
                EV_KEY if code == BTN_MODE && val == 1 => {
                    if self.gaming() {
                        self.pad.guide_down = Some(Instant::now());
                    } else {
                        self.pad_button(code);
                    }
                }
                EV_KEY if code == BTN_MODE && val == 0 => self.pad.guide_down = None,
                EV_KEY if val == 1 => self.pad_button(code),
                EV_KEY if val == 0 && code == BTN_SOUTH => {
                    let _ = self.inject(InputCmd::Button { button: "left".into(), pressed: false });
                }
                _ => {}
            }
        }
        for n in gone.into_iter().rev() {
            self.pad.devs.remove(n);
            self.pad.axes = [0.0; 4];
        }
        if self.pad.guide_down.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(600)) {
            self.pad.guide_down = None;
            self.pad_button(BTN_MODE);
        }
        // sticks
        let dt = self.pad.last_tick.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.016).min(0.1);
        self.pad.last_tick = Some(now);
        let fullscreen = self.gaming();
        if !fullscreen {
            let [lx, ly, rx, ry] = self.pad.axes;
            let (dx, dy) = (stick_speed(lx) * dt, stick_speed(ly) * dt);
            if dx != 0.0 || dy != 0.0 {
                let _ = self.inject(InputCmd::MoveBy { dx: dx as f64, dy: dy as f64 });
            }
            let _ = rx;
            // the right stick scrolls (wheel steps: 15 per notch)
            self.pad.scroll_acc += stick_speed(ry) / 1600.0 * 12.0 * dt;
            if self.pad.scroll_acc.abs() >= 1.0 {
                let s = self.pad.scroll_acc.trunc();
                self.pad.scroll_acc -= s;
                let _ = self.inject(InputCmd::Scroll { dx: 0.0, dy: s as f64 * 15.0 });
            }
        }
        Duration::from_millis(16)
    }

    fn pad_button(&mut self, code: u16) {
        self.idle_notifier_state.notify_activity(&self.seat);
        let fullscreen = self.gaming();
        match button_act(code, fullscreen) {
            Some(PadAct::Act(a)) => self.dispatch_action(&a),
            Some(PadAct::Click(b)) => {
                let _ = self.inject(InputCmd::Button { button: b.into(), pressed: true });
                if b != "left" {
                    let _ = self.inject(InputCmd::Button { button: b.into(), pressed: false });
                }
            }
            Some(PadAct::Key(k)) => {
                let _ = self.inject(InputCmd::Key { name: k.into(), mods: vec![] });
            }
            Some(PadAct::Overlay) => self.dispatch_action(&Action::ShowOverlay),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons() {
        assert_eq!(button_act(BTN_SOUTH, false), Some(PadAct::Click("left")));
        assert_eq!(button_act(BTN_MODE, false), Some(PadAct::Overlay));
        // a fullscreen program keeps every button but the Guide button
        assert_eq!(button_act(BTN_SOUTH, true), None);
        assert_eq!(button_act(BTN_MODE, true), Some(PadAct::Overlay));
        assert_eq!(button_act(0x999, false), None);
    }

    #[test]
    fn stick_has_a_dead_zone_and_a_curve() {
        assert_eq!(stick_speed(0.1), 0.0);
        assert_eq!(stick_speed(-0.17), 0.0);
        assert!(stick_speed(0.5) > 0.0 && stick_speed(0.5) < stick_speed(1.0));
        assert!(stick_speed(-1.0) < 0.0);
        assert!((stick_speed(1.0) - 1600.0).abs() < 0.1);
    }
}
