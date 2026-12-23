//! The Displays page, and trying new display settings with "Keep these settings?".
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Rect, RichText, Sense, Stroke, Ui};
use oxide_config::{
    displays::{needs_confirm, pick_mode, roles, turns_off_last, DisplayMode, Role},
    Monitor,
};
use oxide_ipc::{call, DisplayInfo, OutputInfo, Request, Response, DISPLAY_TEST_SECONDS};

use crate::{system as sys, theme::*, widgets::*, App};

/// New display settings are being tried: they go back unless they are kept in time.
pub struct DisplayTest {
    before: Vec<Monitor>,
    until: Instant,
}

/// Every connected screen; an Oxide from before the `displays` request only tells which ones are in use.
pub fn fetch(outputs: &[OutputInfo]) -> Vec<DisplayInfo> {
    if let Ok(Response::Displays { displays }) = call(&Request::Displays) {
        return displays;
    }
    outputs
        .iter()
        .map(|o| {
            let px = |v: i32| (v as f64 * o.scale).round() as i32;
            let current = DisplayMode { width: px(o.width), height: px(o.height), refresh: o.refresh, preferred: true };
            DisplayInfo { name: o.name.clone(), current: Some(current), enabled: true, x: o.x, y: o.y, scale: o.scale, ..Default::default() }
        })
        .collect()
}

impl App {
    /// Would the display settings change a mode, or turn a screen on, off or into a mirror?
    pub fn display_change_is_risky(&self) -> bool {
        let screens: Vec<_> = self.displays.iter().map(|d| (d.name.clone(), d.modes.clone())).collect();
        self.connected && self.sent.monitors != self.cfg.monitors && needs_confirm(&screens, &self.sent.monitors, &self.cfg.monitors)
    }

    /// Try the new display settings. The compositor goes back by itself when they are not kept, also when this window
    /// is on a screen that went dark or has died. False: this Oxide cannot do that, apply them as anything else.
    pub fn start_display_test(&mut self) -> bool {
        let before = self.sent.monitors.clone();
        let until = Instant::now() + Duration::from_secs(DISPLAY_TEST_SECONDS as u64);
        match call(&Request::TestDisplays { monitors: self.cfg.monitors.clone(), seconds: DISPLAY_TEST_SECONDS }) {
            // an Oxide from before this request (updated, but not logged in again)
            Ok(Response::Error { message }) if message.starts_with("bad request") => return false,
            Ok(Response::Error { message }) => {
                self.cfg.monitors = before;
                self.say(format!("Not changed: {message}"));
            }
            Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                self.connected = false;
            }
            // (a slow mode change can outlast the reply's time limit: the test runs all the same)
            _ => {
                self.sent.monitors = self.cfg.monitors.clone();
                self.display_test = Some(DisplayTest { before, until });
            }
        }
        true
    }

    /// End the test: keep the settings and save them, or go back.
    pub fn end_display_test(&mut self, keep: bool) {
        let Some(t) = self.display_test.take() else { return };
        if keep && matches!(call(&Request::KeepDisplays), Ok(Response::Ok)) {
            self.save();
        } else {
            let _ = call(&Request::RevertDisplays);
            self.sent.monitors = t.before.clone();
            self.cfg.monitors = t.before;
            self.say("Back to the previous display settings");
        }
        self.poll();
    }

    /// The question over the page while a test runs.
    pub fn display_test_dialog(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.display_test else { return };
        let left = t.until.saturating_duration_since(Instant::now());
        let mut answer = left.is_zero().then_some(false);
        egui::Modal::new(egui::Id::new("display-test")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new("Keep these display settings?").family(medium()).size(17.0));
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Going back to the previous ones in {} s.", left.as_secs_f32().ceil())).color(MUTED()));
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, "Keep").clicked() {
                    answer = Some(true);
                }
                if ghost_button(ui, "Go back").clicked() {
                    answer = Some(false);
                }
            });
        });
        ctx.request_repaint_after(Duration::from_millis(200));
        if let Some(keep) = answer {
            self.end_display_test(keep);
        }
    }

    /// Store what was changed about a screen (a screen without an entry gets one).
    fn set_monitor(&mut self, m: Monitor) {
        match self.cfg.monitors.iter_mut().find(|x| x.name == m.name) {
            Some(x) => *x = m,
            None => self.cfg.monitors.push(m),
        }
    }

    fn monitor_of(&self, name: &str) -> Monitor {
        self.cfg.monitors.iter().find(|m| m.name == name).cloned().unwrap_or_else(|| Monitor { name: name.into(), ..Default::default() })
    }
}

/// "Dell U2720Q", or the connector when the screen does not say what it is.
fn title(d: &DisplayInfo) -> String {
    let model = d.model.trim();
    // many models repeat the maker ("DELL U2720Q")
    let t = if model.to_lowercase().starts_with(&d.make.to_lowercase()) { model.to_string() } else { format!("{} {model}", d.make).trim().to_string() };
    if t.is_empty() { d.name.clone() } else { t }
}

fn hz(r: f64) -> String {
    let t = format!("{r:.2}");
    format!("{} Hz", t.trim_end_matches('0').trim_end_matches('.'))
}

fn facts(d: &DisplayInfo) -> String {
    let mut f = vec![d.name.clone()];
    if d.width_mm > 0 && d.height_mm > 0 {
        f.push(format!("{:.1} inch", (d.width_mm as f64).hypot(d.height_mm as f64) / 25.4));
    }
    match (&d.current, &d.mirror_of) {
        (None, _) => f.push("off".into()),
        (Some(m), of) => {
            f.push(format!("{} x {}", m.width, m.height));
            f.push(hz(m.refresh));
            if let Some(of) = of {
                f.push(format!("mirrors {of}"));
            }
        }
    }
    f.join("  -  ")
}

/// Resolution, then refresh rate, from what the screen offers.
fn mode_rows(ui: &mut Ui, d: &DisplayInfo, m: &mut Monitor) {
    let Some(now) = pick_mode(&d.modes, Some(m)).map(|i| d.modes[i]) else { return };
    let mut sizes: Vec<(i32, i32)> = d.modes.iter().map(|x| (x.width, x.height)).collect();
    sizes.sort_by_key(|&(w, h)| std::cmp::Reverse((w as i64 * h as i64, w)));
    sizes.dedup();
    let recommended = d.modes.iter().find(|x| x.preferred).map(|x| (x.width, x.height));
    let label = |s: (i32, i32)| format!("{} x {}{}", s.0, s.1, if Some(s) == recommended { "  (recommended)" } else { "" });
    let mut size = (now.width, now.height);
    row(ui, "Resolution", "", false, |ui| {
        egui::ComboBox::from_id_salt(("size", &d.name)).selected_text(label(size)).width(230.0).show_ui(ui, |ui| {
            for s in sizes {
                ui.selectable_value(&mut size, s, label(s));
            }
        });
    });
    if size != (now.width, now.height) {
        (m.width, m.height, m.refresh) = (size.0, size.1, None);
        m.refresh = pick_mode(&d.modes, Some(m)).map(|i| d.modes[i].refresh);
        return;
    }
    let mut rates: Vec<f64> = d.modes.iter().filter(|x| (x.width, x.height) == size).map(|x| x.refresh).collect();
    rates.sort_by(|a, b| b.total_cmp(a));
    rates.dedup();
    let mut rate = now.refresh;
    row(ui, "Refresh rate", "Higher is smoother and uses more power.", false, |ui| {
        egui::ComboBox::from_id_salt(("rate", &d.name)).selected_text(hz(rate)).width(230.0).show_ui(ui, |ui| {
            for r in rates {
                ui.selectable_value(&mut rate, r, hz(r));
            }
        });
    });
    if rate != now.refresh {
        (m.width, m.height, m.refresh) = (size.0, size.1, Some(rate));
    }
}

/// Size and rate by hand, for a screen that is not here to say what it offers.
fn typed_mode_rows(ui: &mut Ui, m: &mut Monitor) {
    row(ui, "Resolution", "0 x 0 uses what the screen recommends.", false, |ui| {
        ui.add(egui::DragValue::new(&mut m.height).range(0..=16384));
        ui.label("x");
        ui.add(egui::DragValue::new(&mut m.width).range(0..=16384));
    });
    row(ui, "Refresh rate", "0 uses the screen's preferred rate.", false, |ui| {
        let mut r = m.refresh.unwrap_or(0.0);
        ui.add(egui::DragValue::new(&mut r).range(0.0..=1000.0).suffix(" Hz"));
        m.refresh = (r > 0.0).then_some(r);
    });
}

fn position_row(ui: &mut Ui, m: &mut Monitor) {
    row(ui, "Position", "Where the top-left corner sits. Automatic places it to the right of the others.", false, |ui| {
        let mut auto = m.x.is_none() && m.y.is_none();
        if switch(ui, &mut auto).changed() {
            (m.x, m.y) = if auto { (None, None) } else { (Some(0), Some(0)) };
        }
        ui.label("automatic");
        if !auto {
            let (mut x, mut y) = (m.x.unwrap_or(0), m.y.unwrap_or(0));
            ui.add(egui::DragValue::new(&mut y).prefix("y "));
            ui.add(egui::DragValue::new(&mut x).prefix("x "));
            (m.x, m.y) = (Some(x), Some(y));
        }
    });
}

pub fn page(app: &mut App, ui: &mut Ui) {
    page_header(ui, "monitor", "Displays", "Brightness and screens");
    let adv = app.advanced;
    let ctx = app.ctx.clone();

    if let Some(b) = app.power.value.as_ref().and_then(|p| p.brightness) {
        card(ui, "Brightness", |ui| {
            let mut pct = b * 100.0;
            if let Some(v) = commit_slider_row(ui, "Built-in screen", "", true, &mut pct, 1.0..=100.0, "%") {
                app.jobs.spawn(&ctx, "Brightness", move || sys::run("brightnessctl", &["set", &format!("{}%", v.round())]).map(|_| String::new()));
                if let Some(p) = app.power.value.as_mut() {
                    p.brightness = Some(v / 100.0);
                }
            }
        });
    }

    let displays = app.displays.clone();
    if displays.is_empty() {
        card(ui, "Connected screens", |ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("Oxide is not running, so screens cannot be detected.").color(MUTED()));
            ui.add_space(14.0);
        });
    }
    let names: Vec<String> = displays.iter().map(|d| d.name.clone()).collect();
    let mut forget = None;
    for (i, d) in displays.iter().enumerate() {
        let role = roles(&names, &app.cfg.monitors)[i].clone();
        let configured = app.cfg.monitors.iter().any(|m| m.name == d.name);
        let old = app.monitor_of(&d.name);
        let mut m = old.clone();
        card(ui, &title(d), |ui| {
            row_sub(ui, "monitor", &title(d), &facts(d), false, |ui| {
                if configured && ghost_button(ui, "Reset").on_hover_text("Use this screen as it comes").clicked() {
                    forget = Some(d.name.clone());
                }
            });
            let mut on = role != Role::Off;
            let only = m.disabled && on;
            toggle_row(ui, "Use this screen", if only { "Turned off in your settings, but it is the only screen now." } else { "" }, !on, &mut on);
            if on != (role != Role::Off) {
                let mut new = app.cfg.monitors.clone();
                new.retain(|x| x.name != d.name);
                new.push(Monitor { disabled: true, ..m.clone() });
                if !on && (only || turns_off_last(&names, &app.cfg.monitors, &new)) {
                    app.say("At least one screen stays on");
                } else {
                    m.disabled = !on;
                }
            }
            if role == Role::Off {
                return;
            }
            if displays.len() > 1 {
                let source = if let Role::Mirror(s) = &role { Some(s.clone()) } else { None };
                let mut pick = source.clone();
                let text = |s: &Option<String>| match s {
                    None => "Its own part of the desktop".to_string(),
                    Some(s) => format!("The same as {}", displays.iter().find(|d| d.name == *s).map_or(s.clone(), title)),
                };
                row(ui, "Shows", "", false, |ui| {
                    egui::ComboBox::from_id_salt(("mirror", &d.name)).selected_text(text(&pick)).width(230.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut pick, None, text(&None));
                        // only what is on the desktop itself can be mirrored
                        for (o, r) in displays.iter().zip(roles(&names, &app.cfg.monitors)) {
                            if o.name != d.name && r == Role::On {
                                let s = Some(o.name.clone());
                                let label = text(&s);
                                ui.selectable_value(&mut pick, s, label);
                            }
                        }
                    });
                });
                if pick != source {
                    m.mirror = pick;
                }
            }
            if d.modes.is_empty() {
                if adv {
                    typed_mode_rows(ui, &mut m);
                }
            } else {
                mode_rows(ui, d, &mut m);
            }
            if matches!(role, Role::Mirror(_)) {
                return;
            }
            slider_row(ui, "Scale", "Make everything bigger on high resolution screens.", !adv, &mut m.scale, 0.5..=4.0, "x");
            if adv {
                position_row(ui, &mut m);
            }
        });
        if m != old {
            app.set_monitor(m);
        }
    }
    if let Some(n) = forget {
        app.cfg.monitors.retain(|m| m.name != n);
    }

    // settings of screens that are not plugged in
    let mut remove = None;
    for (idx, m) in app.cfg.monitors.iter_mut().enumerate().filter(|(_, m)| !names.contains(&m.name)) {
        card(ui, &format!("Screen {}", m.name), |ui| {
            row_sub(ui, "monitor", "Not connected right now", "Settings are kept for when it is plugged in.", false, |_| {});
            if adv {
                text_row(ui, "Name", "The connector, e.g. eDP-1 or HDMI-A-1.", false, &mut m.name, "eDP-1");
                typed_mode_rows(ui, m);
                position_row(ui, m);
            }
            slider_row(ui, "Scale", "Make everything bigger on high resolution screens.", false, &mut m.scale, 0.5..=4.0, "x");
            row(ui, "", "", true, |ui| {
                if ghost_button(ui, "Forget this screen").clicked() {
                    remove = Some(idx);
                }
            });
        });
    }
    if let Some(i) = remove {
        app.cfg.monitors.remove(i);
    }
    if adv {
        ui.add_space(10.0);
        if ghost_button(ui, "Add a screen by hand").clicked() {
            app.cfg.monitors.push(Monitor { name: "HDMI-A-1".into(), ..Default::default() });
        }
        arrangement(app, ui);
    }
}

fn arrangement(app: &mut App, ui: &mut Ui) {
    // the screens that are part of the desktop, where Oxide has them now or where the settings put them
    let boxes: Vec<(String, i32, i32, i32, i32)> = app
        .displays
        .iter()
        .filter(|d| d.enabled && d.mirror_of.is_none())
        .filter_map(|d| {
            let (m, c) = (app.monitor_of(&d.name), d.current?);
            let size = |v: i32| ((v as f64 / m.scale.max(0.1)) as i32).max(1);
            Some((d.name.clone(), m.x.unwrap_or(d.x), m.y.unwrap_or(d.y), size(c.width), size(c.height)))
        })
        .collect();
    if boxes.len() < 2 {
        return;
    }
    card(ui, "Arrangement (drag the screens)", |ui| {
        ui.add_space(10.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, radius(10), DEEP());
        let (mut minx, mut miny, mut maxx, mut maxy) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for b in &boxes {
            minx = minx.min(b.1);
            miny = miny.min(b.2);
            maxx = maxx.max(b.1 + b.3);
            maxy = maxy.max(b.2 + b.4);
        }
        let (w, h) = ((maxx - minx).max(1) as f32 + 800.0, (maxy - miny).max(1) as f32 + 800.0);
        let s = (rect.width() / w).min(rect.height() / h);
        let origin = rect.min + vec2(400.0 * s, 400.0 * s);
        for (name, x, y, bw, bh) in boxes {
            let r = Rect::from_min_size(origin + vec2((x - minx) as f32 * s, (y - miny) as f32 * s), vec2(bw as f32 * s, bh as f32 * s));
            let resp = ui.interact(r, ui.make_persistent_id(("mon_drag", &name)), Sense::drag());
            if resp.dragged() || resp.drag_stopped() {
                let mut m = app.monitor_of(&name);
                let d = if resp.dragged() { resp.drag_delta() / s } else { vec2(0.0, 0.0) };
                let grid = |v: f32| if resp.drag_stopped() { (v / 10.0).round() as i32 * 10 } else { v.round() as i32 };
                (m.x, m.y) = (Some(grid(x as f32 + d.x)), Some(grid(y as f32 + d.y)));
                app.set_monitor(m);
            }
            let hot = tween(ui.ctx(), resp.id, if resp.hovered() || resp.dragged() { 1.0 } else { 0.0 }, 0.12);
            p.rect(r, radius(6), lerp_color(BORDER(), ACCENT().linear_multiply(0.3), hot), Stroke::new(1.5, lerp_color(ACCENT().linear_multiply(0.6), ACCENT(), hot)), egui::StrokeKind::Inside);
            p.text(r.center(), egui::Align2::CENTER_CENTER, &name, egui::FontId::proportional(14.0), TEXT());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_facts() {
        let mode = DisplayMode { width: 2560, height: 1440, refresh: 59.95, preferred: true };
        let mut d = DisplayInfo { name: "DP-1".into(), make: "Dell".into(), model: "DELL U2720Q".into(), width_mm: 597, height_mm: 336, current: Some(mode), enabled: true, ..Default::default() };
        assert_eq!(title(&d), "DELL U2720Q");
        assert_eq!(facts(&d), "DP-1  -  27.0 inch  -  2560 x 1440  -  59.95 Hz");
        d.make = "LG".into();
        d.model = "HDR 4K".into();
        assert_eq!(title(&d), "LG HDR 4K");
        d = DisplayInfo { name: "DP-1".into(), ..Default::default() };
        assert_eq!((title(&d).as_str(), facts(&d).as_str()), ("DP-1", "DP-1  -  off"));
        assert_eq!((hz(60.0), hz(143.856), hz(100.0)), ("60 Hz".to_string(), "143.86 Hz".to_string(), "100 Hz".to_string()));
    }
}
