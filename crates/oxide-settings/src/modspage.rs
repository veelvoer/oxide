//! Mods: the small QML add-ons the assistant makes for things Settings cannot do. Switch them on and off, or delete them.
//! The shell loads and unloads them live (no reload).
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, RichText, Ui};
use oxide_config::mods::{self, Mod};

use crate::{pages::note, theme::*, widgets::*, App};

#[derive(Clone)]
struct Cache {
    at: Instant,
    list: Vec<Mod>,
    confirm: Option<String>,
}

pub fn page(_app: &mut App, ui: &mut Ui) {
    let key = egui::Id::new("mods-cache");
    let mut c: Cache = ui.data(|d| d.get_temp(key)).filter(|c: &Cache| c.at.elapsed() < Duration::from_millis(900)).unwrap_or_else(|| {
        let confirm = ui.data(|d| d.get_temp::<Cache>(key)).and_then(|c| c.confirm);
        Cache { at: Instant::now(), list: mods::list(), confirm }
    });
    ui.ctx().request_repaint_after(Duration::from_millis(1000));
    page_header(ui, "puzzle-outline", "Mods", "Small add-ons the assistant makes for you");
    note(ui, "When you ask the assistant for something Settings cannot do (a new bar widget, a panel, a tweak), it makes a mod. It runs inside the shell, appears at once and nothing reloads. Switch it off here any time.");
    if c.list.is_empty() {
        card(ui, "", |ui| {
            row_full(ui, None, "No mods yet", "Ask the assistant (Super+A): \"add a clock with seconds to the bar\", \"show my CPU temperature in a little panel\".", "", true, |_| {});
        });
        ui.data_mut(|d| d.insert_temp(key, c));
        return;
    }
    let mut changed = false;
    let n = c.list.len();
    card(ui, "", |ui| {
        for (i, m) in c.list.clone().into_iter().enumerate() {
            let mut on = m.enabled;
            row_full(ui, Some("puzzle-outline"), &m.name, &m.description, "", i + 1 == n, |ui| {
                if c.confirm.as_deref() == Some(m.id.as_str()) {
                    if ghost_button(ui, "Cancel").clicked() {
                        c.confirm = None;
                    }
                    ui.add_space(6.0);
                    if primary_button(ui, "Delete").clicked() {
                        let _ = mods::remove(&m.id);
                        c.confirm = None;
                        changed = true;
                    }
                } else {
                    switch(ui, &mut on);
                    ui.add_space(8.0);
                    if ghost_button(ui, "Delete").clicked() {
                        c.confirm = Some(m.id.clone());
                    }
                }
            });
            if on != m.enabled {
                mods::set_enabled(&m.id, on);
                changed = true;
            }
        }
    });
    let _ = vec2(0.0, 0.0);
    if changed {
        c.at = Instant::now() - Duration::from_secs(5);
    }
    ui.data_mut(|d| d.insert_temp(key, c));
}
