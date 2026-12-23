//! Tabbed window groups: several windows share one tile, only the active one is shown (the others are unmapped, like
//! the windows of a hidden workspace) and a strip of tabs above the tile shows the members, the active one in the
//! accent color. The bookkeeping (who is in which group, which tab is shown, what a close does) is
//! `oxide_layout::tabs::TabGroups`, tested there; this file connects it to the windows, the keys and the drawing.
//!
//! The compositor has no text rendering, so the tabs are plain rounded segments; the groups are in the IPC state
//! (`groups`, with the strip's place) so a shell overlay can write the titles on them.
use oxide_config::{parse_color, Dir};
use oxide_layout::tabs::{tab_rects, TAB_BAR_H};
use oxide_layout::Rect;
use smithay::backend::renderer::{element::Kind, gles::element::PixelShaderElement};
use smithay::utils::{Logical, Point, Rectangle, Scale};

use crate::render::OxideElement;
use crate::shaders::{uniform_4f, uniform_f};
use crate::state::Oxide;

/// Space between two tabs of a strip (logical px).
const TAB_GAP: i32 = 4;

fn premul(c: [f32; 4], a: f32) -> [f32; 4] {
    let a = c[3] * a;
    [c[0] * a, c[1] * a, c[2] * a, a]
}

impl Oxide {
    /// A group member that is not the shown one: it takes no tile and is not mapped.
    pub fn tab_hidden(&self, i: usize) -> bool {
        self.tabs.hidden(self.wins[i].uid)
    }

    fn idx_of_uid(&self, uid: u64) -> Option<usize> {
        self.wins.iter().position(|w| w.uid == uid)
    }

    /// Bring the groups in line with the windows (closed ones out, members moved to another workspace out), and keep
    /// the members of a group next to each other in the window order, at the shown member's place, so the group's
    /// tile does not jump when another tab is shown (a window dragged or moved past a group can split it).
    pub fn sync_tabs(&mut self) {
        let wins = &self.wins;
        self.tabs.sync(|u| wins.iter().find(|w| w.uid == u).map(|w| w.ws));
        for g in self.tabs.groups.clone() {
            let Some(at) = self.idx_of_uid(g.active_uid()) else { continue };
            let pos: Vec<usize> = g.members.iter().filter_map(|&u| self.idx_of_uid(u)).collect();
            if pos.windows(2).all(|p| p[1] == p[0] + 1) {
                continue;
            }
            // take the members out and put them back, in tab order, where the shown one was
            let before = self.wins[..at].iter().filter(|w| g.members.contains(&w.uid)).count();
            let mut taken = vec![];
            for &u in &g.members {
                if let Some(i) = self.idx_of_uid(u) {
                    taken.push(self.wins.remove(i));
                }
            }
            let at = at - before;
            for (k, w) in taken.into_iter().enumerate() {
                self.wins.insert(at + k, w);
            }
        }
    }

    /// Super+G: the focused window becomes a group of tabs; on a grouped window the group is dissolved.
    pub fn toggle_group(&mut self) {
        let Some(i) = self.focused_idx() else { return };
        let (uid, ws) = (self.wins[i].uid, self.wins[i].ws);
        self.tabs.toggle(uid, ws);
        self.arrange();
        self.broadcast_state();
    }

    /// The window in direction `d` joins the focused window's group (the focused one becomes a group first). It joins
    /// hidden, behind the shown tab; when it was the shown member of another group it leaves that one.
    pub fn move_into_group(&mut self, d: Dir) {
        let Some((a, b)) = self.neighbor_of_focus(d) else { return };
        let (into, joiner, ws) = (self.wins[a].uid, self.wins[b].uid, self.wins[a].ws);
        if !self.tabs.join(into, joiner, ws) {
            return;
        }
        // it takes the group's tile when shown: tiled or floating like the group, never fullscreen
        self.wins[b].floating = self.wins[a].floating;
        self.wins[b].fullscreen = false;
        self.arrange();
        self.broadcast_state();
    }

    /// Show the next (`d` > 0) or previous tab of the focused group; the shown window takes the focus.
    pub fn group_cycle(&mut self, d: i32) {
        let Some(i) = self.focused_idx() else { return };
        let Some(next) = self.tabs.cycle(self.wins[i].uid, d) else { return };
        self.show_tab(next);
    }

    /// Super+Shift+G: the focused window leaves its group and gets a tile of its own (it keeps the focus).
    pub fn leave_group(&mut self) {
        let Some(i) = self.focused_idx() else { return };
        let uid = self.wins[i].uid;
        if self.tabs.group_of(uid).is_none() {
            return;
        }
        self.tabs.remove(uid);
        self.arrange();
        self.broadcast_state();
    }

    /// Map the window `uid` (now the group's shown member) and give it the focus.
    pub fn show_tab(&mut self, uid: u64) {
        self.arrange();
        if let Some(j) = self.idx_of_uid(uid) {
            let w = self.wins[j].window.clone();
            self.focus_window(Some(w));
        }
        self.broadcast_state();
    }

    /// The tab strip's tabs (global logical rects) for window `i` when it is the shown member of a group.
    pub fn tab_strip(&self, i: usize) -> Option<Vec<Rect>> {
        let w = &self.wins[i];
        let g = self.tabs.group_of(w.uid)?;
        if g.active_uid() != w.uid || w.fullscreen || !w.visible {
            return None;
        }
        let r = w.rect;
        Some(tab_rects(Rect::new(r.loc.x, r.loc.y, r.size.w, r.size.h), g.members.len(), TAB_GAP))
    }

    /// The tab at `pos`: (the group's shown window, the tab's window). None where a panel or another window is on top.
    pub fn tab_under(&self, pos: Point<f64, Logical>) -> Option<(u64, u64)> {
        if self.tabs.groups.is_empty() || self.overview.is_some() || self.panel_under(pos) {
            return None;
        }
        // topmost window first: one that covers the strip takes the click
        for w in self.space.elements().rev() {
            let Some(i) = self.win_idx(w) else { continue };
            if !self.wins[i].visible {
                continue;
            }
            if self.wins[i].rect.to_f64().contains(pos) {
                return None;
            }
            let (Some(strip), Some(g)) = (self.tab_strip(i), self.tabs.group_of(self.wins[i].uid)) else { continue };
            let hit = strip.iter().position(|r| Rectangle::<i32, Logical>::new((r.x, r.y).into(), (r.w, r.h).into()).to_f64().contains(pos));
            if let Some(uid) = hit.and_then(|k| g.members.get(k)) {
                return Some((self.wins[i].uid, *uid));
            }
        }
        None
    }

    /// A click on a tab: left shows it, middle closes its window (as in a browser). True when a tab was hit.
    pub fn tab_click(&mut self, pos: Point<f64, Logical>, button: u32) -> bool {
        let Some((_, uid)) = self.tab_under(pos) else { return false };
        match button {
            0x110 => {
                self.tabs.activate(uid);
                self.show_tab(uid);
            }
            0x112 => {
                if let Some(i) = self.idx_of_uid(uid) {
                    let w = self.wins[i].window.clone();
                    if let Some(t) = w.toplevel() {
                        t.send_close();
                    } else if let Some(x) = w.x11_surface() {
                        let _ = x.close();
                    }
                }
            }
            _ => {}
        }
        true
    }

    /// The wheel over a tab strip goes through its tabs, one per notch. True when the pointer is on a strip.
    pub fn tab_wheel(&mut self, v: f64) -> bool {
        let Some((uid, _)) = self.tab_under(self.pointer.current_location()) else { return false };
        self.scroll_accum += v;
        while self.scroll_accum.abs() >= 15.0 {
            let step = if self.scroll_accum > 0.0 { 1 } else { -1 };
            self.scroll_accum -= 15.0 * step as f64;
            if let Some(next) = self.tabs.cycle(uid, step) {
                self.show_tab(next);
            }
        }
        true
    }

    /// The tab strip above window `wi` (when it is a group's shown member), topmost first, into `out`. Rounded per the
    /// theme's rounding; the shown tab in the accent color (dimmer while the group has not the focus), the others in
    /// the inactive border color, a member that wants attention in the theme's warning red.
    pub fn tab_bar_elements(&mut self, wi: usize, dx: i32, ogeo: Rectangle<i32, Logical>, scale: Scale<f64>, out: &mut Vec<OxideElement>) {
        let uid = self.wins[wi].uid;
        let Some(g) = self.tabs.group_of(uid) else {
            self.wins[wi].tab_els.clear();
            return;
        };
        if g.active_uid() != uid || self.wins[wi].fullscreen {
            return;
        }
        let Some(sh) = self.shaders.as_ref().map(|s| s.fill.clone()) else { return };
        let (n, active) = (g.members.len(), g.active);
        let urgent: Vec<bool> = g.members.iter().map(|&u| self.wins.iter().any(|w| w.uid == u && w.urgent)).collect();
        let pal = oxide_config::theme::palette(&self.config.theme);
        let accent = parse_color(&pal.accent).unwrap_or([0.5, 0.6, 1.0, 1.0]);
        let bad = parse_color(&pal.bad).unwrap_or([0.9, 0.3, 0.3, 1.0]);
        // hidden tabs: an opaque raised surface, so they read as tabs over any wallpaper (the inactive border colour is
        // translucent and all but vanished in the nested test)
        let idle = parse_color(&pal.surface_high).or_else(|| parse_color(&pal.raised)).unwrap_or([0.3, 0.3, 0.4, 1.0]);
        let focused = self.focus.as_ref() == Some(&self.wins[wi].window);
        // the strip follows the window while it moves (drawn where the window is drawn, not where it is going)
        let cur = self.wins[wi].cur.rounded();
        let win = Rect::new(cur.loc.x + dx - ogeo.loc.x, cur.loc.y - ogeo.loc.y, cur.size.w, cur.size.h);
        let radius = self.config.decoration.rounding.clamp(0, TAB_BAR_H / 2) as f32 * scale.x as f32;
        let fade = self.wins[wi].fade;
        let mut els = std::mem::take(&mut self.wins[wi].tab_els);
        els.truncate(n);
        for (k, r) in tab_rects(win, n, TAB_GAP).into_iter().enumerate() {
            let col = if k == active {
                premul(accent, fade * if focused { 1.0 } else { 0.6 })
            } else if urgent[k] {
                premul(bad, fade * 0.85)
            } else {
                premul(idle, fade)
            };
            let uniforms = vec![uniform_f("radius", radius), uniform_f("border", 0.0), uniform_4f("color", col)];
            let area: Rectangle<i32, Logical> = Rectangle::new((r.x, r.y).into(), (r.w, r.h).into());
            let key = (area, uniforms.iter().map(|u| format!("{:?}", u.value)).collect::<Vec<_>>());
            match els.get_mut(k) {
                Some((el, kk)) => {
                    el.resize(area, None);
                    if *kk != key {
                        el.update_uniforms(uniforms);
                        *kk = key;
                    }
                }
                None => els.push((PixelShaderElement::new(sh.clone(), area, None, 1.0, uniforms, Kind::Unspecified), key)),
            }
        }
        out.extend(els.iter().map(|(el, _)| OxideElement::from(el.clone())));
        self.wins[wi].tab_els = els;
    }

    /// The groups for the IPC state: members, the shown one, and where the tabs are (so a shell can label them).
    pub fn groups_info(&self) -> Vec<oxide_ipc::GroupInfo> {
        self.tabs
            .groups
            .iter()
            .map(|g| {
                let tabs = self
                    .idx_of_uid(g.active_uid())
                    .and_then(|i| self.tab_strip(i))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| [r.x, r.y, r.w, r.h])
                    .collect();
                oxide_ipc::GroupInfo { id: g.id, members: g.members.clone(), active: g.active_uid(), workspace: g.ws, tabs }
            })
            .collect()
    }
}
