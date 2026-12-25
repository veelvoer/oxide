//! Things on the desktop itself: hot corners, night light, remembered places for programs.
use std::time::{Duration, Instant};

use oxide_config::Action;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::state::Oxide;

/// Minutes since midnight of "HH:MM".
fn minutes(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    Some(h.parse::<u32>().ok()?.min(23) * 60 + m.parse::<u32>().ok()?.min(59))
}

/// Is `now` in the span from `from` to `to` (which may run over midnight)?
pub fn in_span(now: u32, from: u32, to: u32) -> bool {
    if from == to {
        false
    } else if from < to {
        now >= from && now < to
    } else {
        now >= from || now < to
    }
}

/// The local time of day in minutes (the `date` tool knows the time zone; once in a while is enough).
fn local_minutes() -> Option<u32> {
    let o = std::process::Command::new("date").arg("+%H:%M").output().ok()?;
    minutes(String::from_utf8_lossy(&o.stdout).trim())
}

impl Oxide {
    pub fn desktop_start(&mut self) {
        // every 50 ms (500 when there is nothing to watch): the corner under the pointer, and the fade of the night light
        let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_millis(50)), |_, _, state| {
            state.hot_corner_tick();
            state.night_tick();
            // nothing of this is in use: let the processor sleep
            let busy = state.config.desktop.hot_corners.enabled || state.night_moving() || state.console_mode || state.console_launch.is_some() || state.overlay_until.is_some();
            TimeoutAction::ToDuration(Duration::from_millis(if busy { 50 } else { 500 }))
        });
        // the controller (console mode): 16 ms while one is connected, every 3 s otherwise
        let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_secs(3)), |_, _, state| TimeoutAction::ToDuration(state.pad_tick()));
        // every 20 s: is it evening?
        let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_secs(1)), |_, _, state| {
            state.night_target = state.night_wanted();
            TimeoutAction::ToDuration(Duration::from_secs(20))
        });
    }

    fn night_wanted(&self) -> f32 {
        let n = &self.config.desktop.night;
        if !n.enabled {
            return 0.0;
        }
        let on = match n.mode.as_str() {
            "always" => true,
            _ => match (local_minutes(), minutes(&n.from), minutes(&n.to)) {
                (Some(now), Some(f), Some(t)) => in_span(now, f, t),
                _ => false,
            },
        };
        if on {
            n.strength.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The tint fades in and out over a few seconds instead of switching (it switches when "Animate things" is off).
    fn night_moving(&self) -> bool {
        let target = if self.config.desktop.night.enabled { self.night_target } else { 0.0 };
        self.night_level != target
    }

    fn night_tick(&mut self) {
        if !self.config.desktop.night.enabled && self.night_level == 0.0 {
            return;
        }
        let target = if self.config.desktop.night.enabled { self.night_target } else { 0.0 };
        if (self.night_level - target).abs() > 0.002 && self.config.animations.enabled {
            self.night_level += (target - self.night_level) * 0.04;
            self.dirty = true;
        } else if self.night_level != target {
            self.night_level = target;
            self.dirty = true;
        }
    }

    fn corner_action(name: &str) -> Option<Action> {
        Some(match name {
            "overview" => Action::ToggleOverview,
            "lock" => Action::Lock,
            "scratchpad" => Action::ToggleSpecial,
            "pin" => Action::TogglePin,
            "above" => Action::ToggleAbove,
            "launcher" => Action::Exec("oxide-ctl ipc shell toggleLauncher".into()),
            "control" => Action::Exec("oxide-ctl ipc shell toggleControl".into()),
            "notifications" => Action::Exec("oxide-ctl ipc shell toggleNotifications".into()),
            _ => return None,
        })
    }

    /// The console comes back when nothing is open any more (console session) or when the last program it started has closed,
    /// whatever else is open on the desktop.
    fn console_return_tick(&mut self) {
        let now = Instant::now();
        let started = self.wins.iter().any(|w| w.from_console);
        if started {
            self.console_mode = true;
        }
        if self.console_open {
            // it is back already
            self.console_mode = started;
            self.empty_since = None;
            return;
        }
        let gone = if self.console_session { self.wins.iter().all(|w| w.ws >= oxide_config::SPECIAL_WS) } else { self.console_mode && !started };
        // the next program is on its way
        let launch = self.console_launch.filter(|l| now < l.until);
        if !gone || launch.is_some_and(|l| !l.opened) {
            self.empty_since = None;
            return;
        }
        // between a launcher and its game there can be a few seconds without a window
        let wait = if launch.is_some_and(|l| l.game) { 4000 } else { 1200 };
        if self.empty_since.get_or_insert(now).elapsed() > Duration::from_millis(wait) {
            self.empty_since = None;
            self.console_mode = false;
            self.console_launch = None;
            self.set_console(true);
        }
    }

    fn hot_corner_tick(&mut self) {
        self.console_return_tick();
        if self.overlay_until.is_some_and(|t| t <= std::time::Instant::now()) {
            self.overlay_until = None;
            self.broadcast_state();
        }
        let hc = self.config.desktop.hot_corners.clone();
        if !hc.enabled || self.locked() || self.drag.is_some() {
            self.corner_since = None;
            return;
        }
        let pos = self.pointer.current_location();
        let corner = self.monitors.iter().find_map(|m| {
            let g = self.space.output_geometry(&m.output)?;
            if !g.to_f64().contains(pos) {
                return None;
            }
            let (x, y) = (pos.x - g.loc.x as f64, pos.y - g.loc.y as f64);
            let (w, h) = (g.size.w as f64, g.size.h as f64);
            let (l, r, t, b) = (x <= 2.0, x >= w - 3.0, y <= 2.0, y >= h - 3.0);
            match (l, r, t, b) {
                (true, _, true, _) => Some(0u8),
                (_, true, true, _) => Some(1),
                (true, _, _, true) => Some(2),
                (_, true, _, true) => Some(3),
                _ => None,
            }
        });
        // a program that has the screen to itself (a game, a video) is not disturbed
        if self.fullscreen_focused() {
            self.corner_since = None;
            return;
        }
        match (corner, self.corner_since) {
            (None, _) => {
                self.corner_since = None;
                self.corner_fired = false;
            }
            (Some(c), Some((c0, since))) if c == c0 => {
                if !self.corner_fired && since.elapsed() >= Duration::from_millis(hc.delay_ms.clamp(100, 3000) as u64) {
                    self.corner_fired = true;
                    let name = [&hc.top_left, &hc.top_right, &hc.bottom_left, &hc.bottom_right][c as usize].clone();
                    if let Some(a) = Self::corner_action(&name) {
                        self.dispatch_action(&a);
                    }
                }
            }
            (Some(c), _) => {
                self.corner_since = Some((c, Instant::now()));
                self.corner_fired = false;
            }
        }
    }

    fn fullscreen_focused(&self) -> bool {
        self.focus.as_ref().and_then(|w| self.win_idx(w)).is_some_and(|i| self.wins[i].fullscreen)
    }
}

/// Where programs were the last time (`desktop.restore_places`): app id -> workspace, and for floating windows their place.
fn places_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    base.join("oxide/places.json")
}

impl Oxide {
    fn places(&mut self) -> &mut serde_json::Map<String, serde_json::Value> {
        if self.places.is_none() {
            let v: serde_json::Value = std::fs::read_to_string(places_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
            self.places = Some(v.as_object().cloned().unwrap_or_default());
        }
        self.places.as_mut().unwrap()
    }

    /// Remember where a window was as it closes.
    pub fn remember_place(&mut self, app_id: &str, ws: u32, floating: bool, geo: Option<[i32; 4]>) {
        if !self.config.desktop.restore_places || app_id.is_empty() || ws == 0 || ws >= oxide_config::SPECIAL_WS {
            return;
        }
        let entry = serde_json::json!({ "ws": ws, "geo": if floating { geo } else { None } });
        let places = self.places();
        places.insert(app_id.to_string(), entry);
        // never more than a few hundred programs
        if places.len() > 400 {
            if let Some(k) = places.keys().next().cloned() {
                places.remove(&k);
            }
        }
        let text = serde_json::to_string(&*places).unwrap_or_default();
        let path = places_path();
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(std::path::Path::new(".")));
        let _ = std::fs::write(path, text);
    }

    /// The remembered workspace and place of a program, if any, and whether it was fullscreen (session restore only).
    pub fn recall_place(&mut self, app_id: &str) -> Option<(u32, Option<[i32; 4]>, bool)> {
        // a program started again by session restore: its windows go back where they were
        if let Some(p) = self.session_recall(app_id) {
            return Some(p);
        }
        if !self.config.desktop.restore_places {
            return None;
        }
        let e = self.places().get(app_id)?.clone();
        let ws = e["ws"].as_u64()? as u32;
        let geo = e["geo"].as_array().filter(|a| a.len() == 4).map(|a| [0, 1, 2, 3].map(|i| a[i].as_i64().unwrap_or(0) as i32));
        Some((ws, geo, false))
    }
}

/// Windows that are never part of a saved session: the shell's own and the wallpaper.
const SESSION_SKIP: &[&str] = &["org.quickshell", "quickshell", "oxide-wallpaper"];

impl Oxide {
    /// The open windows as the session file lists them (the commands still to be found), with their process ids.
    fn session_snapshot(&self) -> Vec<(oxide_config::session::SessionWindow, Option<u32>)> {
        let scratch: Vec<&str> = self.config.scratchpads.iter().flat_map(|s| s.apps.iter().map(|a| a.app_id.as_str())).collect();
        let mut out = vec![];
        for (i, w) in self.wins.iter().enumerate() {
            let (app_id, title) = crate::wm::window_info(&w.window);
            // the scratchpads (special and macro workspaces) and the shell are not programs you opened
            if app_id.is_empty() || w.ws == 0 || w.ws >= oxide_config::SPECIAL_WS || SESSION_SKIP.contains(&app_id.as_str()) || scratch.iter().any(|s| s.eq_ignore_ascii_case(&app_id)) {
                continue;
            }
            let geometry = if w.floating { w.float_geo.map(|g| [g.loc.x, g.loc.y, g.size.w, g.size.h]) } else { None };
            out.push((
                oxide_config::session::SessionWindow { app_id, title, workspace: w.ws, floating: w.floating, geometry, fullscreen: w.fullscreen, command: String::new() },
                self.window_pid(i),
            ));
        }
        out
    }

    /// Save the session (`desktop.restore_session`) to session.json. The commands are looked up (.desktop files,
    /// /proc) on a thread; `wait` (at quit) waits for it.
    pub fn session_save(&self, wait: bool) {
        if !self.config.desktop.restore_session {
            return;
        }
        let snap = self.session_snapshot();
        let t = std::thread::spawn(move || {
            let mut cache: std::collections::HashMap<String, String> = Default::default();
            let windows = snap
                .into_iter()
                .map(|(mut w, pid)| {
                    w.command = match cache.get(&w.app_id) {
                        Some(c) => c.clone(),
                        None => {
                            let c = oxide_config::session::relaunch_command(&w.app_id, pid);
                            cache.insert(w.app_id.clone(), c.clone());
                            c
                        }
                    };
                    w
                })
                .collect();
            let s = oxide_config::session::Session { saved_at: oxide_config::session::now(), windows, ..Default::default() };
            if let Err(e) = oxide_config::session::save(&s) {
                tracing::warn!("cannot save the session: {e}");
            }
        });
        if wait {
            let _ = t.join();
        }
    }

    /// Every minute: save the session (not while the last one is still coming back, it would be saved half).
    pub fn session_timer_start(&mut self) {
        let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_secs(60)), |_, _, state| {
            let restoring = state.session_pending_until.is_some_and(|t| Instant::now() < t) && state.session_pending.values().any(|q| !q.is_empty());
            if !restoring {
                state.session_save(false);
            }
            TimeoutAction::ToDuration(Duration::from_secs(60))
        });
    }

    /// At login: start the programs of the last session again (each once; not the autostart ones, nor ones already
    /// open) and remember where their windows go.
    pub fn session_restore(&mut self) {
        if !self.config.desktop.restore_session || std::env::var_os("OXIDE_TEST").is_some() {
            return;
        }
        let Some(saved) = oxide_config::session::load() else { return };
        let mut skip: Vec<String> = SESSION_SKIP.iter().map(|s| s.to_string()).collect();
        skip.extend(self.config.scratchpads.iter().flat_map(|s| s.apps.iter().map(|a| a.app_id.clone())));
        for r in oxide_config::session::relaunch_plan(&saved, &self.config.exec_once, &skip) {
            let open = self.wins.iter().filter(|w| crate::wm::window_info(&w.window).0 == r.app_id).count();
            if open >= r.windows.len() {
                continue;
            }
            tracing::info!("session restore: {} ({})", r.app_id, r.command);
            self.spawn(&r.command);
            let q = self.session_pending.entry(r.app_id.clone()).or_default();
            q.extend(r.windows.iter().skip(open).map(|w| (w.workspace, w.geometry.filter(|_| w.floating), w.fullscreen)));
        }
        if !self.session_pending.is_empty() {
            // slow programs get two minutes to open their windows; after that they open where the layout puts them
            self.session_pending_until = Some(Instant::now() + Duration::from_secs(120));
        }
    }

    /// The saved place of the next window of `app_id` that session restore started.
    fn session_recall(&mut self, app_id: &str) -> Option<(u32, Option<[i32; 4]>, bool)> {
        if self.session_pending_until.is_none_or(|t| Instant::now() >= t) {
            self.session_pending.clear();
            self.session_pending_until = None;
            return None;
        }
        let q = self.session_pending.get_mut(app_id)?;
        let p = q.pop_front();
        if q.is_empty() {
            self.session_pending.remove(app_id);
        }
        let (ws, geo, full) = p?;
        (ws > 0 && ws < oxide_config::SPECIAL_WS).then_some((ws, geo, full))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_evening_runs_over_midnight() {
        let (f, t) = (minutes("21:00").unwrap(), minutes("07:00").unwrap());
        assert!(in_span(minutes("23:30").unwrap(), f, t));
        assert!(in_span(minutes("06:59").unwrap(), f, t));
        assert!(!in_span(minutes("12:00").unwrap(), f, t));
        assert!(!in_span(5, 100, 100));
        assert_eq!(minutes("bad"), None);
    }
}
