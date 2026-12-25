//! Window management: workspaces, tiling, focus and actions.
use oxide_config::{Action, Dir, LayoutKind, WindowRule, SPECIAL_WS};
use oxide_ipc::{FocusedWindow, OutputInfo, State, WindowInfo, WorkspaceInfo};
use oxide_layout::{apply_gaps, compute, neighbor, Rect};
use smithay::{
    backend::renderer::element::solid::SolidColorBuffer,
    desktop::{layer_map_for_output, Window},
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel::State as TState,
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Point, Rectangle, Size, SERIAL_COUNTER},
    wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};
use tracing::info;

use std::time::Duration;

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use smithay::wayland::seat::WaylandFocus;

use crate::{
    anim::{popin_scale, progress, RectF, Tween},
    state::{Closing, Oxide, Win, WsAnim},
};

fn to_rect(r: Rectangle<i32, Logical>) -> Rect {
    Rect::new(r.loc.x, r.loc.y, r.size.w, r.size.h)
}
/// `frac` of `area` in size, in the middle of it.
fn centered_in(area: Rectangle<i32, Logical>, frac: f32) -> Rectangle<i32, Logical> {
    let f = frac.clamp(0.3, 1.0);
    let (w, h) = ((area.size.w as f32 * f) as i32, (area.size.h as f32 * f) as i32);
    Rectangle::new((area.loc.x + (area.size.w - w) / 2, area.loc.y + (area.size.h - h) / 2).into(), (w, h).into())
}

fn from_rect(r: Rect) -> Rectangle<i32, Logical> {
    Rectangle::new((r.x, r.y).into(), (r.w, r.h).into())
}

/// The size of a window whose minimum and maximum size are equal.
fn fixed_size(window: &Window) -> Option<(i32, i32)> {
    let t = window.toplevel()?;
    smithay::wayland::compositor::with_states(t.wl_surface(), |st| {
        let c = *st.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>().current();
        (c.min_size.w > 0 && c.min_size.h > 0 && c.min_size == c.max_size).then_some((c.min_size.w, c.min_size.h))
    })
}

/// Dialogs always float: a window that cannot be resized, an authentication prompt, a file chooser, a small utility.
fn is_dialog_like(window: &Window, app_id: &str, title: &str) -> bool {
    // fixed size (min == max): a dialog by definition
    if let Some(t) = window.toplevel() {
        let fixed = smithay::wayland::compositor::with_states(t.wl_surface(), |st| {
            let c = *st.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>().current();
            c.min_size.w > 0 && c.min_size.h > 0 && c.min_size == c.max_size
        });
        if fixed {
            return true;
        }
    }
    if let Some(x) = window.x11_surface() {
        let t = x.window_type();
        if matches!(
            t,
            Some(smithay::xwayland::xwm::WmWindowType::Dialog | smithay::xwayland::xwm::WmWindowType::Utility | smithay::xwayland::xwm::WmWindowType::Splash | smithay::xwayland::xwm::WmWindowType::Toolbar)
        ) {
            return true;
        }
    }
    let id = app_id.to_lowercase();
    let known = [
        "gcr-prompter", "polkit", "pinentry", "zenity", "kdialog", "nm-connection-editor", "pavucontrol", "blueman", "xdg-desktop-portal",
        "org.kde.kwalletd", "kwalletmanager", "seahorse", "gnome-keyring", "ksshaskpass", "lxqt-openssh-askpass", "org.freedesktop.impl.portal",
        // the phone screen (oxide-ctl phone): a phone-shaped window, never squeezed into a tile
        "scrcpy",
    ];
    if known.iter().any(|k| id.contains(k)) {
        return true;
    }
    let t = title.to_lowercase();
    ["authentication required", "authenticate", "unlock login keyring", "unlock keyring", "open file", "save file", "save as", "choose a file", "select a file", "file upload"]
        .iter()
        .any(|k| t.contains(k))
}

pub fn surface_of(w: &Window) -> Option<WlSurface> {
    w.wl_surface().map(|s| s.into_owned())
}

/// (app id / class, title) for wayland and X11 windows alike.
pub(crate) fn window_info(w: &Window) -> (String, String) {
    if let Some(x) = w.x11_surface() {
        return (x.class(), x.title());
    }
    surface_of(w).map(|s| app_id_and_title(&s)).unwrap_or_default()
}

fn app_id_and_title(surface: &WlSurface) -> (String, String) {
    with_states(surface, |s| {
        s.data_map
            .get::<XdgToplevelSurfaceData>()
            .map(|d| {
                let d = d.lock().unwrap();
                (d.app_id.clone().unwrap_or_default(), d.title.clone().unwrap_or_default())
            })
            .unwrap_or_default()
    })
}

fn rule_matches(rule: &WindowRule, app_id: &str, title: &str) -> bool {
    if rule.app_id.is_none() && rule.title.is_none() {
        return false;
    }
    rule.app_id.as_ref().map_or(true, |a| a.eq_ignore_ascii_case(app_id))
        && rule.title.as_ref().map_or(true, |t| title.to_lowercase().contains(&t.to_lowercase()))
}

impl Oxide {
    pub fn cur_ws(&self) -> u32 {
        self.monitors.get(self.focused_mon).map_or(1, |m| m.ws)
    }

    pub fn shown_on(&self, ws: u32) -> Option<usize> {
        self.monitors.iter().position(|m| m.ws == ws || m.overlay == Some(ws))
    }

    pub fn layout_of(&self, ws: u32) -> LayoutKind {
        self.ws_layout.get(&ws).copied().unwrap_or(self.config.general.layout)
    }

    pub fn win_idx(&self, window: &Window) -> Option<usize> {
        self.wins.iter().position(|w| &w.window == window)
    }

    pub fn window_for_surface(&self, surface: &WlSurface) -> Option<Window> {
        self.wins.iter().find(|w| surface_of(&w.window).as_ref() == Some(surface)).map(|w| w.window.clone())
    }

    /// Recompute opacity and blur of every open window from the rules (after they changed).
    pub fn reapply_rules(&mut self) {
        for i in 0..self.wins.len() {
            let (app_id, title) = window_info(&self.wins[i].window);
            let (mut opacity, mut blur) = (None, None);
            for rule in self.config.rules.iter().filter(|r| rule_matches(r, &app_id, &title)) {
                if rule.opacity.is_some() {
                    opacity = rule.opacity;
                }
                if rule.blur.is_some() {
                    blur = rule.blur;
                }
            }
            self.wins[i].opacity = opacity;
            self.wins[i].blur = blur;
        }
        self.dirty = true;
    }

    /// Called on the first commit of a toplevel: apply rules, place and focus it.
    pub fn map_pending(&mut self, window: Window) {
        let (app_id, title) = window_info(&window);
        let mut floating = window.toplevel().is_some_and(|t| t.parent().is_some())
            || window.x11_surface().is_some_and(|x| x.is_transient_for().is_some() || x.is_popup())
            || is_dialog_like(&window, &app_id, &title);
        let mut ws = self.cur_ws();
        let mut opacity = None;
        let mut blur = None;
        let mut sticky = false;
        for rule in self.config.rules.iter().filter(|r| rule_matches(r, &app_id, &title)) {
            if let Some(f) = rule.floating {
                floating = f;
            }
            if let Some(w) = rule.workspace {
                ws = w.clamp(1, SPECIAL_WS - 1);
            }
            if let Some(st) = rule.sticky {
                sticky = st;
                if st {
                    floating = true;
                }
            }
            if rule.opacity.is_some() {
                opacity = rule.opacity;
            }
            if rule.blur.is_some() {
                blur = rule.blur;
            }
        }
        // opens where it was last time (a rule decides first)
        let mut recalled_geo = None;
        let mut recalled_full = false;
        if !self.config.rules.iter().any(|r| rule_matches(r, &app_id, &title) && r.workspace.is_some()) {
            if let Some((w, g, full)) = self.recall_place(&app_id) {
                recalled_full = full;
                ws = w.clamp(1, SPECIAL_WS - 1);
                recalled_geo = g;
                if g.is_some() {
                    floating = true;
                }
            }
        }
        // started by a macro scratchpad: it joins its group
        if let Some(g) = self.pending_group_for(&app_id) {
            ws = g;
            floating = false;
        }
        if let Some(x) = window.x11_surface() {
            info!(app_id, title, ?floating, wtype = ?x.window_type(), geo = ?x.geometry(), popup = x.is_popup(), transient = ?x.is_transient_for(), decorated = x.is_decorated(), "x11 window");
        }
        // X11 menus and dropdown lists that are ordinary windows (Unity's popups) put themselves where they belong, at
        // their own size; centring them at the usual floating size leaves most of the window empty
        let bs = self.config.general.border_size.max(0);
        let popup_geo = window.x11_surface().filter(|x| {
            use smithay::xwayland::xwm::WmWindowType as T;
            matches!(x.window_type(), Some(T::DropdownMenu | T::Menu | T::PopupMenu | T::Tooltip | T::Notification))
                && x.geometry().size.w > 0
                && x.geometry().size.h > 0
        }).map(|x| {
            let g = x.geometry();
            Rectangle::new((g.loc.x - bs, g.loc.y - bs).into(), (g.size.w + 2 * bs, g.size.h + 2 * bs).into())
        });
        if popup_geo.is_some() {
            floating = true;
        }
        let float_pref = floating;
        let floating = floating || self.config.general.floating_mode;
        info!(app_id, title, ws, floating, "mapping window");
        self.next_uid += 1;
        let now = std::time::Instant::now();
        let early = window.toplevel().and_then(|t| {
            let i = self.early_fullscreen.iter().position(|(s, _)| s == t.wl_surface())?;
            Some(self.early_fullscreen.swap_remove(i).1)
        });
        if let Some(Some(n)) = early {
            ws = n;
        }
        // the program the console just started: its first window, and what follows shortly after (a launcher, then the game).
        // Steam's own windows are not the game.
        let launch = self.console_launch.filter(|l| now < l.until && !(l.game && app_id.eq_ignore_ascii_case("steam")));
        // (by what the window is, not by the floating mode, in which everything floats)
        let from_console = !float_pref && (self.console_session || launch.is_some());
        let pad_drives = from_console && launch.is_some_and(|l| !l.game);
        if let Some(l) = launch.filter(|_| from_console) {
            let more = std::time::Duration::from_secs(if l.game { 60 } else { 8 });
            self.console_launch = Some(crate::state::ConsoleLaunch { until: l.until.min(now + more), opened: true, ..l });
        }
        self.wins.push(Win {
            from_console,
            pad_drives,
            max_from: None,
            uid: self.next_uid,
            window: window.clone(),
            ws,
            floating,
            fullscreen: from_console || recalled_full || early.is_some(),
            float_geo: popup_geo.or(recalled_geo.map(|g| Rectangle::new((g[0], g[1]).into(), (g[2], g[3]).into()))),
            free: false,
            snap: None,
            fixed: fixed_size(&window),
            rect: Rectangle::default(),
            base: RectF::default(),
            cur: RectF::default(),
            mv: None,
            open: None,
            size_deferred: false,
            auto_float: false,
            sticky,
            urgent: false,
            above: false,
            foreign: None,
            drag_geo: None,
            held: None,
            fade: 1.0,
            fade_anim: None,
            border_mix: 0.0,
            border_anim: None,
            border: 0,
            tiled: false,
            visible: false,
            opacity,
            signal: None,
            blur,
            blur_id: smithay::backend::renderer::element::Id::new(),
            borders: std::array::from_fn(|_| SolidColorBuffer::default()),
            dim: SolidColorBuffer::default(),
            border_el: None,
            opened: std::time::Instant::now(),
            float_pref,
            shadow_el: None,
            tab_els: vec![],
        });
        self.arrange();
        if self.shown_on(ws).is_some() {
            self.focus_window(Some(window));
        }
    }

    /// Take a snapshot of a window that is being closed so it can fade out after the client is gone.
    pub fn start_close(&mut self, surface: &WlSurface) {
        let anims = &self.config.animations;
        if !(anims.enabled && anims.windows_out.enabled) {
            return;
        }
        let Some(idx) = self.wins.iter().position(|w| surface_of(&w.window).as_ref() == Some(surface)) else { return };
        self.snapshot_ghost(idx);
    }

    /// A picture of a window that fades and shrinks away where it was (closing it, or sending it to the scratchpad).
    pub fn snapshot_ghost(&mut self, idx: usize) {
        let anims = &self.config.animations;
        if !(anims.enabled && anims.windows_out.enabled) {
            return;
        }
        let w = &self.wins[idx];
        if !w.visible || w.fullscreen || w.window.x11_surface().is_some() || w.base.w <= 0.0 {
            return;
        }
        let (window, rect, ws, border, mix) = (w.window.clone(), w.cur, w.ws, w.border, w.border_mix);
        // a window of a layer (the scratchpad) leaves over the workspace that is under it
        let ws = if ws >= SPECIAL_WS { self.monitors.get(self.focused_mon).map_or(ws, |m| m.ws) } else { ws };
        let radius = self.config.decoration.rounding.max(0);
        let scale = self
            .monitors
            .iter()
            .find(|m| m.ws == ws)
            .map_or(1.0, |m| m.output.current_scale().fractional_scale());
        let start: Duration = self.clock.now().into();
        let tex = self.with_renderer(|_, r| snapshot_window(r, &window, scale)).flatten();
        if let Some(texture) = tex {
            self.closing.push(Closing {
                texture,
                id: smithay::backend::renderer::element::Id::new(),
                rect,
                border,
                radius,
                ws,
                start,
                border_mix: mix,
            });
            self.kick_animations();
        }
    }

    pub fn remove_window(&mut self, surface: &WlSurface) {
        self.pending.retain(|w| surface_of(w).as_ref() != Some(surface));
        let Some(idx) = self.wins.iter().position(|w| surface_of(&w.window).as_ref() == Some(surface)) else { return };
        self.remove_win_at(idx);
    }

    pub fn remove_win_at(&mut self, idx: usize) {
        let win = self.wins.remove(idx);
        {
            let (app_id, _) = window_info(&win.window);
            let g = win.float_geo.map(|g| [g.loc.x, g.loc.y, g.size.w, g.size.h]);
            self.remember_place(&app_id, win.ws, win.floating, g);
        }
        if let Some((h, _, _)) = &win.foreign {
            h.send_closed();
            self.foreign_toplevel_state.remove_toplevel(h);
        }
        self.space.unmap_elem(&win.window);
        self.last_focus.retain(|_, w| *w != win.window);
        // (a closed window must not stay alive in the lists that remember windows: it holds its pictures)
        self.mru.retain(|w| *w != win.window);
        if let Some((list, idx)) = self.cycle.as_mut() {
            list.retain(|w| *w != win.window);
            *idx = (*idx).min(list.len().saturating_sub(1));
        }
        let had_focus = self.focus.as_ref() == Some(&win.window);
        if had_focus {
            self.focus = None;
        }
        // a tabbed group whose shown member closed shows its neighbour, which takes the focus
        let next_tab = self.tabs.remove(win.uid).and_then(|u| self.wins.iter().find(|w| w.uid == u)).map(|w| w.window.clone());
        self.arrange();
        if had_focus {
            match next_tab {
                Some(w) => self.focus_window(Some(w)),
                None => self.refocus(),
            }
        }
    }

    /// Focus the remembered or topmost window of the current workspace.
    pub fn refocus(&mut self) {
        let ws = self.cur_ws();
        let next = self
            .last_focus
            .get(&ws)
            .cloned()
            .filter(|w| self.win_idx(w).is_some_and(|i| self.wins[i].ws == ws))
            .or_else(|| self.wins.iter().rev().find(|w| w.ws == ws && !self.tabs.hidden(w.uid)).map(|w| w.window.clone()));
        self.focus_window(next);
    }

    /// What fills the screen (a fullscreen program, a game) has the keyboard: Steam and the games decide by that focus which controller
    /// layout is on, so a game that is seen but not focused gets the desktop layout (every button a different one).
    pub fn focus_visible_game(&mut self) {
        if self.locked() || self.layer_focus.is_some() || self.exclusive_layer().is_some() {
            return;
        }
        let ws = self.cur_ws();
        let target = self
            .wins
            .iter()
            .rev()
            .find(|w| {
                if w.ws != ws || self.tabs.hidden(w.uid) {
                    return false;
                }
                let (app, _) = window_info(&w.window);
                let app = app.to_lowercase();
                w.fullscreen || app.starts_with("steam_app_") || app.starts_with("gamescope") || app.ends_with(".exe")
            })
            .map(|w| w.window.clone());
        if let Some(t) = target {
            if self.focus.as_ref() != Some(&t) {
                self.focus_window(Some(t));
            }
        }
    }

    pub fn focus_window(&mut self, window: Option<Window>) {
        if self.locked() {
            self.focus_lock();
            return;
        }
        // a hidden tab of a group that gets the focus (Alt+Tab, a task bar, an app asking) is shown
        if let Some(uid) = window.as_ref().and_then(|w| self.win_idx(w)).map(|i| self.wins[i].uid) {
            if self.tabs.activate(uid) {
                self.arrange();
                self.broadcast_state();
            }
        }
        let serial = SERIAL_COUNTER.next_serial();
        self.layer_focus = None;
        for w in &self.wins {
            let active = window.as_ref() == Some(&w.window);
            if w.window.set_activated(active) {
                if let Some(t) = w.window.toplevel() {
                    t.send_pending_configure();
                }
            }
        }
        if let Some(w) = &window {
            self.mru.retain(|x| x != w);
            self.mru.insert(0, w.clone());
            self.mru.truncate(64);
            if let Some(i) = self.win_idx(w) {
                self.wins[i].urgent = false;
                let ws = self.wins[i].ws;
                self.last_focus.insert(ws, w.clone());
                // the scrolling layout slides to the window that has the focus now (done after the event, see after_dispatch)
                self.scroll_dirty = true;
                if let Some(mi) = self.shown_on(ws) {
                    self.focused_mon = mi;
                }
                if self.wins[i].floating {
                    self.space.raise_element(w, false);
                }
            }
            self.raise_above();
        }
        // a full-screen layer that has the keyboard for itself (the console) keeps it; the window is next when that closes
        if let Some(s) = self.exclusive_layer() {
            self.focus_layer(s);
            self.dirty = true;
            return;
        }
        let kb = self.seat.get_keyboard().unwrap();
        kb.set_focus(self, window.as_ref().and_then(surface_of), serial);
        if let Some(x) = window.as_ref().and_then(|w| w.x11_surface()) {
            smithay::input::keyboard::KeyboardTarget::enter(x, &self.seat.clone(), self, vec![], serial);
        }
        self.focus = window;
        self.update_borders();
        self.dirty = true;
        self.warp_to_focus();
    }

    /// "Cursor follows focus": when the focus moves (keyboard, shortcut, a new window) and the pointer is not over the focused
    /// window, the pointer goes to its middle, so a click or a scroll lands where you are looking.
    fn warp_to_focus(&mut self) {
        if !self.config.general.cursor_follows_focus || self.gaming() || self.drag.is_some() || self.overview.is_some() || self.layer_focus.is_some() {
            return;
        }
        let Some(i) = self.focus.as_ref().and_then(|w| self.win_idx(w)) else { return };
        if self.shown_on(self.wins[i].ws).is_none() {
            return;
        }
        let r = self.wins[i].rect;
        let pos = self.pointer.current_location();
        if r.size.w <= 0 || r.to_f64().contains(pos) {
            return;
        }
        let to = (r.loc.x as f64 + r.size.w as f64 / 2.0, r.loc.y as f64 + r.size.h as f64 / 2.0).into();
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(0);
        self.no_ffm = true;
        self.pointer_motion(to, t);
        self.no_ffm = false;
    }

    /// Focus a layer-shell surface (launcher, lock screen, ...).
    /// The topmost layer surface that wants the keyboard exclusively.
    pub(crate) fn exclusive_layer(&self) -> Option<WlSurface> {
        use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, LayerSurfaceCachedState};
        self.kb_layers.iter().rev().find(|s| {
            smithay::reexports::wayland_server::Resource::is_alive(*s)
                && smithay::wayland::compositor::with_states(s, |d| d.cached_state.get::<LayerSurfaceCachedState>().current().keyboard_interactivity == KeyboardInteractivity::Exclusive)
        }).cloned()
    }

    pub fn focus_layer(&mut self, surface: WlSurface) {
        if self.locked() {
            self.focus_lock();
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        for w in &self.wins {
            if w.window.set_activated(false) {
                if let Some(t) = w.window.toplevel() {
                    t.send_pending_configure();
                }
            }
        }
        let kb = self.seat.get_keyboard().unwrap();
        kb.set_focus(self, Some(surface.clone()), serial);
        self.layer_focus = Some(surface);
        self.focus = None;
        self.update_borders();
    }

    pub fn update_borders(&mut self) {
        self.retarget_borders();
    }

    /// Recompute the layout of every visible workspace and configure windows. The stacking order is kept: placing a window
    /// re-maps it, which would put the one placed last on top whatever was raised.
    pub fn arrange(&mut self) {
        let before: Vec<Window> = self.space.elements().cloned().collect();
        self.arrange_windows();
        let after: Vec<Window> = self.space.elements().cloned().collect();
        let fresh: Vec<Window> = after.iter().filter(|w| !before.contains(w)).cloned().collect();
        for w in before.iter().filter(|w| after.contains(w)).chain(fresh.iter()) {
            self.space.raise_element(w, false);
        }
        self.raise_above();
        self.rescale_moved();
    }

    /// With monitors of different scales: when a window (or its workspace) moved to a monitor with another scale, tell its
    /// surfaces the new scale (clients only learn it on creation otherwise and draw blurry or too big).
    fn rescale_moved(&mut self) {
        use std::hash::{Hash, Hasher};
        let first = self.monitors.first().map(|m| m.output.current_scale().fractional_scale());
        if !self.monitors.iter().any(|m| Some(m.output.current_scale().fractional_scale()) != first) {
            return;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for w in &self.wins {
            let sc = self.shown_on(w.ws).and_then(|mi| self.monitors.get(mi)).map(|m| m.output.current_scale().fractional_scale());
            sc.map(f64::to_bits).hash(&mut h);
        }
        let sig = h.finish();
        if sig != self.scale_sig {
            self.scale_sig = sig;
            self.notify_scales();
        }
    }

    /// Always-on-top windows go in front again (after the stacking changed).
    pub fn raise_above(&mut self) {
        // always-on-top windows, and the dialogs an app opens (a window with a parent, or one that cannot change size): in a tiled
        // layout they would otherwise sink behind the tiles when you click one
        let up: Vec<Window> = self
            .wins
            .iter()
            .filter(|w| w.above || (w.floating && !w.fullscreen && (w.fixed.is_some() || w.window.toplevel().is_some_and(|t| t.parent().is_some()))))
            .map(|w| w.window.clone())
            .collect();
        for w in up {
            self.space.raise_element(&w, false);
        }
    }

    fn arrange_windows(&mut self) {
        // tabbed groups follow the windows (closed or moved members leave) before anything is placed
        self.sync_tabs();
        let g = self.config.general.clone();
        let bs = g.border_size.max(0);

        let mut visible = vec![false; self.wins.len()];
        let mut overlay_wins: Vec<Window> = vec![];
        for mi in 0..self.monitors.len() {
            let out = self.monitors[mi].output.clone();
            let ws = self.monitors[mi].ws;
            let Some(ogeo) = self.space.output_geometry(&out) else { continue };
            // output size/scale may have changed since the layers were last arranged
            let zone = {
                let mut map = layer_map_for_output(&out);
                map.arrange();
                map.non_exclusive_zone()
            };
            let area = Rect::new(ogeo.loc.x + zone.loc.x, ogeo.loc.y + zone.loc.y, zone.size.w, zone.size.h);

            let snap: Vec<(u32, bool, bool)> = self.wins.iter().map(|w| (w.ws, w.floating, w.fullscreen)).collect();
            // the hidden tabs of a group take no place (and are not mapped)
            let hidden: Vec<bool> = (0..self.wins.len()).map(|i| self.tab_hidden(i)).collect();
            let pick = |pred: &dyn Fn(bool, bool) -> bool| -> Vec<usize> {
                (0..snap.len()).filter(|&i| snap[i].0 == ws && !hidden[i] && pred(snap[i].1, snap[i].2)).collect()
            };
            let tiled = pick(&|fl, fs| !fl && !fs);
            let floating = pick(&|fl, fs| fl && !fs);
            let full = pick(&|_, fs| fs);
            // a window that needs you (failed build, call) gets the bigger share
            let hot = self.hot_window(&tiled);
            let rects = if self.layout_of(ws) == LayoutKind::Scrolling {
                // columns on a strip that slides to the focused window (the gaps: between columns, and at the ends of the strip)
                let f = tiled.iter().position(|&i| self.focus.as_ref() == Some(&self.wins[i].window)).or_else(|| tiled.iter().position(|&i| self.last_focus.get(&ws) == Some(&self.wins[i].window))).unwrap_or(0);
                oxide_layout::scrolling(area, tiled.len(), self.config.layout.scroll_width, f)
                    .into_iter()
                    .map(|r| {
                        let l = r.x + if r.x <= area.x { g.gaps_out } else { g.gaps_in / 2 };
                        let rr = r.x + r.w - if r.x + r.w >= area.right() { g.gaps_out } else { g.gaps_in / 2 };
                        oxide_layout::Rect::new(l, r.y + g.gaps_out, (rr - l).max(1), (r.h - 2 * g.gaps_out).max(1))
                    })
                    .collect()
            } else {
                let rects = oxide_layout::compute_weighted(
                    self.layout_of(ws),
                    area,
                    tiled.len(),
                    self.config.layout.split_ratio,
                    self.config.layout.master_factor,
                    hot,
                    self.config.layout.focus_weight,
                );
                apply_gaps(&rects, area, g.gaps_in, g.gaps_out)
            };
            for (&i, r) in tiled.iter().zip(rects) {
                visible[i] = true;
                self.wins[i].visible = true;
                // a tabbed group: the strip of tabs takes the top of the tile
                let r = if self.tabs.is_active_member(self.wins[i].uid) { oxide_layout::tabs::split_tab_bar(r).1 } else { r };
                self.place(i, from_rect(r), bs, true);
            }
            for i in floating {
                visible[i] = true;
                self.wins[i].visible = true;
                let fixed = self.wins[i].fixed;
                // floating mode, like a desktop: an ordinary window opens as big as the screen allows (like a lone tiled window) and the
                // windows lie over each other; dialogs and windows of a fixed size keep their own size, in the middle
                let fl = &self.config.floating;
                let snapped = self.config.general.floating_mode && !self.wins[i].float_pref && fixed.is_none() && !self.wins[i].free;
                let geo = if snapped {
                    // snapped: the way a window opens (the whole screen, or centered), or the half / quarter it was snapped to; it goes back
                    // there when you let go of it, a free window stays where you put it
                    let whole = if fl.keep_gaps { from_rect(apply_gaps(&[area], area, g.gaps_in, g.gaps_out)[0]) } else { from_rect(area) };
                    let opened = if fl.open == "centered" { centered_in(from_rect(area), fl.open_size) } else { whole };
                    match self.wins[i].snap.clone() {
                        Some(z) => self.snap_rect(from_rect(area), &z).unwrap_or(opened),
                        None => opened,
                    }
                } else {
                    let geo = self.wins[i].float_geo.unwrap_or_else(|| {
                        let frac = if self.config.general.floating_mode && !self.wins[i].float_pref { fl.open_size.clamp(0.3, 1.0) } else { g.float_size };
                        let (w, h) = match fixed {
                            Some((fw, fh)) => (fw + 2 * bs, fh + 2 * bs),
                            None => ((area.w as f32 * frac) as i32, (area.h as f32 * frac) as i32),
                        };
                        let x = (area.x + (area.w - w) / 2).clamp(area.x, (area.x + area.w - w).max(area.x));
                        let y = (area.y + (area.h - h) / 2).clamp(area.y, (area.y + area.h - h).max(area.y));
                        Rectangle::new((x, y).into(), (w, h).into())
                    });
                    self.wins[i].float_geo = Some(geo);
                    geo
                };
                self.place(i, geo, bs, false);
            }
            for i in full {
                visible[i] = true;
                self.wins[i].visible = true;
                self.place(i, ogeo, 0, false);
            }
            // a macro scratchpad over this workspace: its windows side by side in a centered block
            if let Some(gws) = self.monitors[mi].overlay {
                let members: Vec<usize> = (0..self.wins.len()).filter(|&i| self.wins[i].ws == gws && !self.tab_hidden(i)).collect();
                if !members.is_empty() {
                    let (fw, fh) = self
                        .config
                        .scratchpads
                        .get(gws.saturating_sub(oxide_config::GROUP_WS) as usize)
                        .filter(|_| gws >= oxide_config::GROUP_WS)
                        .map_or((0.84, 0.72), |s| (s.width.clamp(0.2, 1.0), s.height.clamp(0.2, 1.0)));
                    let (w, h) = ((area.w as f32 * fw) as i32, (area.h as f32 * fh) as i32);
                    let (x0, y0) = (area.x + (area.w - w) / 2, area.y + (area.h - h) / 2);
                    let n = members.len() as i32;
                    let gap = g.gaps_in.max(6);
                    let cw = (w - gap * (n - 1)) / n;
                    for (k, &i) in members.iter().enumerate() {
                        visible[i] = true;
                        self.wins[i].visible = true;
                        let r = Rectangle::new((x0 + k as i32 * (cw + gap), y0).into(), (cw, h).into());
                        self.place(i, r, bs, false);
                        overlay_wins.push(self.wins[i].window.clone());
                    }
                }
            }
        }
        for (i, vis) in visible.iter().enumerate() {
            self.wins[i].visible = *vis;
            if !vis {
                self.space.unmap_elem(&self.wins[i].window);
            }
        }
        // keep floating and fullscreen windows above tiled ones
        let order: Vec<Window> = self
            .wins
            .iter()
            .filter(|w| visible[self.win_idx(&w.window).unwrap()] && w.floating)
            .map(|w| w.window.clone())
            .collect();
        for w in order {
            self.space.raise_element(&w, false);
        }
        // scratchpads float above everything on their monitor
        for w in overlay_wins {
            self.space.raise_element(&w, false);
        }
        self.update_borders();
        self.dirty = true;
        self.kick_animations();
    }

    fn place(&mut self, i: usize, outer: Rectangle<i32, Logical>, border: i32, tiled: bool) {
        let now: Duration = self.clock.now().into();
        // while a window is dragged nothing animates: everything stays exactly under the pointer
        let dragging = self.drag.is_some();
        let outer = self.wins[i].drag_geo.unwrap_or(outer);
        let anims = &self.config.animations;
        let win = &mut self.wins[i];
        let previous = win.rect;
        win.rect = outer;
        win.border = border;
        win.tiled = tiled;
        let target = RectF::from_rect(outer);
        if win.base.w <= 0.0 {
            // first time this window is placed: it opens
            win.base = target;
            win.mv = None;
            win.open = (!win.fullscreen && anims.enabled && anims.windows_in.enabled).then_some(now);
            if anims.enabled && anims.fade_in.enabled && !win.fullscreen {
                win.fade = 0.0;
                win.fade_anim = Some(Tween { from: 0.0, to: 1.0, start: now });
            } else {
                win.fade = 1.0;
            }
        } else if dragging || win.drag_geo.is_some() || !(anims.enabled && anims.windows.enabled) {
            win.base = target;
            win.mv = None;
        } else if previous != outer {
            win.mv = Some(Tween { from: win.base, to: target, start: now });
        }
        self.eval_win(i, now);
        self.apply_visual(i);
    }

    /// A commit of a window that waits for its size: send the size after the first frame, show the window once it
    /// draws at that size (or after a short wait, for clients that keep their own size).
    pub fn held_commit(&mut self, i: usize) {
        let w = &self.wins[i];
        if w.held.is_none() {
            return;
        }
        let drawn = w.window.geometry().size;
        // nothing is drawn for a held window, so no frame goes out that would answer its frame callback: answer it
        // here, or the client waits (until the time-out) before drawing the next frame
        let window = w.window.clone();
        if let Some(o) = self.monitors.get(self.shown_on(w.ws).unwrap_or(self.focused_mon)).map(|m| m.output.clone()) {
            window.send_frame(&o, self.clock.now(), Some(Duration::ZERO), |_, _| Some(o.clone()));
        }
        let w = &self.wins[i];
        if w.size_deferred {
            if drawn.w > 0 && drawn.h > 0 {
                self.wins[i].size_deferred = false;
                self.apply_visual(i);
            }
            return;
        }
        let b = w.border;
        let want: Size<i32, Logical> = ((w.rect.size.w - 2 * b).max(1), (w.rect.size.h - 2 * b).max(1)).into();
        let late = w.held.is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(350));
        if drawn == want || late {
            self.release_held(i);
        }
    }

    fn release_held(&mut self, i: usize) {
        let now: Duration = self.clock.now().into();
        let anims = &self.config.animations;
        let w = &mut self.wins[i];
        w.held = None;
        w.size_deferred = false;
        // the open animation starts now that there is something to show
        if w.open.is_some() {
            w.open = Some(now);
        }
        if w.fade_anim.is_some() {
            w.fade = 0.0;
            w.fade_anim = Some(Tween { from: 0.0, to: 1.0, start: now });
        }
        let _ = anims;
        self.apply_visual(i);
        self.dirty = true;
        self.kick_animations();
    }

    /// The first frame of a floating window that chose its own size: centre it at that size (at most 90 % of the
    /// usable area), instead of the default floating size.
    pub fn float_to_client_size(&mut self, i: usize) {
        let w = &self.wins[i];
        let size = w.window.geometry().size;
        if size.w < 80 || size.h < 80 {
            return;
        }
        self.wins[i].auto_float = false;
        let w = &self.wins[i];
        let mi = self.shown_on(w.ws).unwrap_or(self.focused_mon);
        let Some(m) = self.monitors.get(mi) else { return };
        let Some(og) = self.space.output_geometry(&m.output) else { return };
        let zone = smithay::desktop::layer_map_for_output(&m.output).non_exclusive_zone();
        let area = Rectangle::new(og.loc + zone.loc, zone.size);
        let bs = w.border.max(0);
        let ww = (size.w + 2 * bs).min(area.size.w * 9 / 10);
        let hh = (size.h + 2 * bs).min(area.size.h * 9 / 10);
        self.wins[i].float_geo = Some(Rectangle::new((area.loc.x + (area.size.w - ww) / 2, area.loc.y + (area.size.h - hh) / 2).into(), (ww, hh).into()));
        self.arrange();
    }

    /// Chromium and Electron apps: their files sit next to the program (also for renamed Electron apps and inside
    /// Flatpaks, seen through /proc/PID/root). They get the size in two steps, see `apply_visual`.
    fn is_chromium(&self, i: usize) -> bool {
        let Some(pid) = self.window_pid(i) else { return false };
        let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) else { return false };
        let Some(dir) = exe.parent() else { return false };
        let root = std::path::PathBuf::from(format!("/proc/{pid}/root"));
        let dir = root.join(dir.strip_prefix("/").unwrap_or(dir));
        ["v8_context_snapshot.bin", "snapshot_blob.bin", "resources.pak"].iter().any(|f| dir.join(f).exists())
    }

    /// Windows that never drew at their size are shown anyway after a moment.
    pub fn release_late_windows(&mut self) {
        let late: Vec<usize> = (0..self.wins.len())
            .filter(|&i| self.wins[i].held.is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(350)))
            .collect();
        for i in late {
            if self.wins[i].size_deferred {
                self.wins[i].size_deferred = false;
                self.wins[i].held = Some(std::time::Instant::now());
                self.apply_visual(i);
            } else {
                self.release_held(i);
            }
        }
    }

    /// Advance the animations of window `i` to `now`. Returns true while something still moves.
    fn eval_win(&mut self, i: usize, now: Duration) -> bool {
        let anims = &self.config.animations;
        let w = &mut self.wins[i];
        let target = RectF::from_rect(w.rect);
        let mut active = false;

        match w.mv {
            Some(m) => {
                let (p, done) = progress(anims, &anims.windows, now.saturating_sub(m.start).as_secs_f64());
                if done {
                    w.mv = None;
                    w.base = target;
                } else {
                    w.base = m.from.lerp(target, p);
                    active = true;
                }
            }
            None => w.base = target,
        }

        w.cur = w.base;
        if let Some(start) = w.open {
            let (p, done) = progress(anims, &anims.windows_in, now.saturating_sub(start).as_secs_f64());
            if done {
                w.open = None;
            } else {
                active = true;
                if let Some(s0) = popin_scale(&anims.windows_in.style) {
                    w.cur = w.base.scaled(s0 + (1.0 - s0) * p);
                }
            }
        }

        if let Some(t) = w.fade_anim {
            let leaf = if t.to >= t.from { &anims.fade_in } else { &anims.fade_out };
            let (p, done) = progress(anims, leaf, now.saturating_sub(t.start).as_secs_f64());
            if done {
                w.fade = t.to;
                w.fade_anim = None;
            } else {
                w.fade = (t.from as f64 + (t.to - t.from) as f64 * p).clamp(0.0, 1.0) as f32;
                active = true;
            }
        }

        if let Some(t) = w.border_anim {
            let (p, done) = progress(anims, &anims.border, now.saturating_sub(t.start).as_secs_f64());
            if done {
                w.border_mix = t.to;
                w.border_anim = None;
            } else {
                w.border_mix = (t.from as f64 + (t.to - t.from) as f64 * p).clamp(0.0, 1.0) as f32;
                active = true;
            }
        }
        active
    }

    /// Configure the client to the final size and place it in the space. Animations only move
    /// pixels on screen; the client is never resized every frame.
    fn apply_visual(&mut self, i: usize) {
        let win = &self.wins[i];
        let b = win.border;
        let outer = win.rect;
        let inner_loc: Point<i32, Logical> = (outer.loc.x + b, outer.loc.y + b).into();
        let inner_size: Size<i32, Logical> = ((outer.size.w - 2 * b).max(1), (outer.size.h - 2 * b).max(1)).into();
        let (tiled, fullscreen, maximized) = (win.tiled, win.fullscreen, win.max_from.is_some());
        if let Some(x) = win.window.x11_surface() {
            let _ = x.set_fullscreen(fullscreen);
            let _ = x.configure(Rectangle::new(inner_loc, inner_size));
        }
        let first = (tiled || fullscreen) && win.window.toplevel().is_some_and(|t| !t.is_initial_configure_sent()) && self.is_chromium(i);
        // a floating window without a size of its own yet: it picks one (a phone-shaped scrcpy, a small tool), and is
        // centred at that size once it has drawn (see `float_to_client_size`)
        let desktop_like = self.config.general.floating_mode && !win.float_pref;
        let free = !tiled && !fullscreen && !desktop_like && win.fixed.is_none() && win.window.toplevel().is_some_and(|t| !t.is_initial_configure_sent());
        if free {
            self.wins[i].auto_float = true;
        }
        let win = &self.wins[i];
        let defer = first || win.size_deferred;
        if first {
            let win = &mut self.wins[i];
            win.size_deferred = true;
            win.held = Some(std::time::Instant::now());
        }
        // Chromium/Electron apps, like on Hyprland: the first configure has the screen's size, the real one follows
        // after the first frame. Electron apps that place their own views (BaseWindow) only lay them out again on a
        // second, real resize; with the right size at once they stay at their default size inside a bigger window.
        let first_size = self
            .shown_on(self.wins[i].ws)
            .or(Some(self.focused_mon))
            .and_then(|mi| self.monitors.get(mi))
            .and_then(|m| self.space.output_geometry(&m.output))
            .map(|g| g.size)
            .filter(|s| *s != inner_size);
        let win = &self.wins[i];
        if let Some(t) = win.window.toplevel() {
            t.with_pending_state(|st| {
                st.size = if free { None } else if defer { first_size } else { Some(inner_size) };
                for s in [TState::TiledLeft, TState::TiledRight, TState::TiledTop, TState::TiledBottom] {
                    if tiled {
                        st.states.set(s);
                    } else {
                        st.states.unset(s);
                    }
                }
                if maximized {
                    st.states.set(TState::Maximized);
                } else {
                    st.states.unset(TState::Maximized);
                }
                if fullscreen {
                    st.states.set(TState::Fullscreen);
                } else {
                    st.states.unset(TState::Fullscreen);
                }
            });
            if t.is_initial_configure_sent() {
                t.send_pending_configure();
            } else {
                t.send_configure();
            }
        }
        if win.visible {
            let window = win.window.clone();
            self.space.map_element(window, inner_loc, false);
        }
    }

    /// Advance all running animations. Returns whether any are still active.
    pub fn tick_animations(&mut self) -> bool {
        self.release_late_windows();
        let now: Duration = self.clock.now().into();
        let mut active = self.wins.iter().any(|w| w.held.is_some());
        for i in 0..self.wins.len() {
            if self.eval_win(i, now) {
                active = true;
            }
        }
        // finished close animations
        let anims = &self.config.animations;
        self.closing.retain(|c| {
            let e = now.saturating_sub(c.start).as_secs_f64();
            let (_, d1) = progress(anims, &anims.windows_out, e);
            let (_, d2) = progress(anims, &anims.fade_out, e);
            !(d1 && d2)
        });
        if !self.closing.is_empty() {
            active = true;
        }
        if self.tick_zoom(now) {
            active = true;
        }
        let anims = &self.config.animations;
        if let Some(wa) = &self.ws_anim {
            let e = now.saturating_sub(wa.start).as_secs_f64() / wa.slow();
            if progress(anims, &anims.workspaces, e).1 {
                self.ws_anim = None;
            } else {
                active = true;
            }
        }
        self.dirty = true;
        active
    }

    pub fn animations_running(&self) -> bool {
        self.ws_anim.is_some()
            || self.zoom_animating()
            || !self.closing.is_empty()
            || self.wins.iter().any(|w| w.held.is_some() || w.mv.is_some() || w.open.is_some() || w.fade_anim.is_some() || w.border_anim.is_some())
    }

    /// Start the frame timer if animations are running and it is not already ticking.
    pub fn kick_animations(&mut self) {
        if self.anim_timer || !self.animations_running() {
            return;
        }
        let refresh = self
            .monitors
            .iter()
            .filter_map(|m| m.output.current_mode())
            .map(|m| m.refresh)
            .max()
            .filter(|r| *r > 0)
            .unwrap_or(60_000);
        let frame = Duration::from_micros(1_000_000_000 / refresh as u64);
        self.anim_timer = true;
        let res = self.loop_handle.insert_source(Timer::from_duration(frame), move |_, _, state| {
            if state.tick_animations() {
                TimeoutAction::ToDuration(frame)
            } else {
                state.anim_timer = false;
                TimeoutAction::Drop
            }
        });
        if res.is_err() {
            self.anim_timer = false;
        }
    }

    /// Fade the border of every window toward its active/inactive state.
    pub fn retarget_borders(&mut self) {
        let now: Duration = self.clock.now().into();
        let animate = self.config.animations.enabled && self.config.animations.border.enabled;
        for w in &mut self.wins {
            let target = if self.focus.as_ref() == Some(&w.window) { 1.0 } else { 0.0 };
            let goal = w.border_anim.map_or(w.border_mix, |t| t.to);
            if (goal - target).abs() < f32::EPSILON {
                continue;
            }
            if animate {
                w.border_anim = Some(Tween { from: w.border_mix, to: target, start: now });
            } else {
                w.border_mix = target;
                w.border_anim = None;
            }
        }
        self.kick_animations();
    }

    pub fn switch_workspace(&mut self, n: u32) {
        if n == 0 || n >= SPECIAL_WS {
            return;
        }
        let leaving = self.cur_ws();
        // pinned windows come along
        for w in self.wins.iter_mut().filter(|w| w.sticky && w.ws == leaving && leaving != n) {
            w.ws = n;
        }
        let fm = self.focused_mon;
        if self.monitors.get(fm).is_some_and(|m| m.overlay == Some(SPECIAL_WS)) {
            self.hide_special(fm);
        }
        if let Some(mi) = self.shown_on(n) {
            self.focused_mon = mi;
        } else if let Some(m) = self.monitors.get_mut(self.focused_mon) {
            let old = m.ws;
            m.ws = n;
            let a = &self.config.animations;
            if a.enabled && a.workspaces.enabled && a.workspaces.style.trim() == "slide" && old != n {
                // going further than the next one: the workspaces with windows in between scroll by too
                let (lo, hi) = (old.min(n), old.max(n));
                let mut between: Vec<u32> = self.wins.iter().map(|w| w.ws).filter(|&w| w > lo && w < hi && w < SPECIAL_WS).collect();
                between.sort_unstable();
                between.dedup();
                if n < old {
                    between.reverse();
                }
                let mut stops = vec![old];
                stops.extend(between);
                stops.push(n);
                self.ws_anim = Some(WsAnim {
                    mon: self.focused_mon,
                    old_ws: old,
                    dir: if n > old { 1 } else { -1 },
                    start: self.clock.now().into(),
                    stops,
                });
            }
        }
        // a workspace nobody is on and without windows stops existing
        if leaving != n && !self.wins.iter().any(|w| w.ws == leaving) {
            self.last_focus.remove(&leaving);
            self.ws_layout.remove(&leaving);
        }
        self.arrange();
        self.refocus();
        self.kick_animations();
    }

    /// Workspace id `d` steps away from the current one (never below 1). Workspaces are unlimited.
    fn rel_workspace(&self, d: i32) -> u32 {
        let cur = self.monitors.get(self.focused_mon).map_or(1, |m| if m.ws == SPECIAL_WS { m.prev_ws } else { m.ws });
        (cur as i64 + d as i64).clamp(1, SPECIAL_WS as i64 - 1) as u32
    }

    /// The next (d > 0) or previous (d < 0) workspace that has windows or is on a screen.
    fn existing_workspace(&self, d: i32) -> u32 {
        let cur = self.monitors.get(self.focused_mon).map_or(1, |m| if m.ws == SPECIAL_WS { m.prev_ws } else { m.ws });
        let mut ids: Vec<u32> = self
            .wins
            .iter()
            .map(|w| w.ws)
            .chain(self.monitors.iter().map(|m| m.ws))
            .filter(|&id| id < SPECIAL_WS)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if d > 0 {
            ids.into_iter().find(|&id| id > cur).unwrap_or(cur)
        } else {
            ids.into_iter().rev().find(|&id| id < cur).unwrap_or(cur)
        }
    }

    /// Alt+Tab (floating mode): the window you used before this one comes to the front; pressing it again with Alt held goes
    /// further back. Letting go of Alt keeps where you ended up. Which windows take part is `general.switcher_scope`:
    /// "all" (every workspace), "workspace" (this one) or "app" (the focused app's windows).
    pub fn cycle_windows(&mut self, d: i32) {
        let scope = self.config.general.switcher_scope.clone();
        self.cycle_scoped(d, &scope);
    }

    fn cycle_scoped(&mut self, d: i32, scope: &str) {
        let ws = self.cur_ws();
        if self.cycle.is_none() {
            let app = self.focused_idx().map(|i| window_info(&self.wins[i].window).0);
            let wanted = |w: &Win| -> bool {
                match scope {
                    // (the hidden tabs of a group on this workspace count: choosing one shows it)
                    "workspace" => w.ws == ws && (w.visible || self.tabs.hidden(w.uid)),
                    "app" => w.ws != SPECIAL_WS && app.as_ref().is_some_and(|a| *a == window_info(&w.window).0),
                    _ => w.ws != SPECIAL_WS,
                }
            };
            let mut list: Vec<Window> = self.mru.iter().filter(|w| self.win_idx(w).is_some_and(|i| wanted(&self.wins[i]))).cloned().collect();
            for w in &self.wins {
                if wanted(w) && !list.contains(&w.window) {
                    list.push(w.window.clone());
                }
            }
            if list.len() < 2 {
                return;
            }
            self.cycle = Some((list, 0));
        }
        let Some((list, idx)) = self.cycle.as_mut() else { return };
        let n = list.len() as i32;
        *idx = (*idx as i32 + d).rem_euclid(n) as usize;
        let w = list[*idx].clone();
        self.dirty = true;
        // a window on a workspace that is not shown waits for Alt to be let go (the switcher shows it chosen meanwhile):
        // flipping through workspaces on every Tab would be restless
        let shown = self.win_idx(&w).is_some_and(|i| self.wins[i].visible);
        if !shown {
            self.broadcast_state();
            return;
        }
        // the window comes forward at once (focus and layering go together), so you see it while you choose
        let cyc = self.cycle.take();
        self.focus_window(Some(w.clone()));
        self.space.raise_element(&w, true);
        self.cycle = cyc;
    }

    /// Super+` : the next (or previous) window of the focused app, on any workspace, at once (no switcher).
    pub fn cycle_app_windows(&mut self, d: i32) {
        let Some(cur) = self.focused_idx() else { return };
        let app = window_info(&self.wins[cur].window).0;
        // in the order they were opened, so pressing it again walks through all of them
        let mut same: Vec<u64> = self.wins.iter().filter(|w| w.ws != SPECIAL_WS && window_info(&w.window).0 == app).map(|w| w.uid).collect();
        same.sort_unstable();
        let Some(pos) = same.iter().position(|u| *u == self.wins[cur].uid) else { return };
        if same.len() < 2 {
            return;
        }
        let next = same[(pos as i32 + d).rem_euclid(same.len() as i32) as usize];
        let _ = self.window_op(next, "focus", None, None);
    }

    /// Alt was let go: the window chosen in the switcher comes forward (going to its workspace first).
    pub fn commit_cycle(&mut self) {
        let Some((list, idx)) = self.cycle.take() else { return };
        if let Some(w) = list.get(idx).cloned() {
            match self.win_idx(&w).map(|i| self.wins[i].uid) {
                Some(uid) if !self.win_idx(&w).is_some_and(|i| self.wins[i].visible) => {
                    let _ = self.window_op(uid, "focus", None, None);
                }
                _ => {
                    self.focus_window(Some(w.clone()));
                    self.space.raise_element(&w, true);
                }
            }
        }
        self.dirty = true;
    }

    /// The usable part of an output (the bar's space left out), in layout coordinates.
    pub fn work_area(&self, output: &smithay::output::Output) -> Option<Rectangle<i32, Logical>> {
        let og = self.space.output_geometry(output)?;
        let zone = smithay::desktop::layer_map_for_output(output).non_exclusive_zone();
        Some(Rectangle::new(og.loc + zone.loc, zone.size))
    }

    /// Where a snapped window goes: a half, a quarter or the whole of `area`, with the gaps the tiling would leave.
    pub fn snap_rect(&self, area: Rectangle<i32, Logical>, zone: &str) -> Option<Rectangle<i32, Logical>> {
        let (go, gi) = if self.config.floating.keep_gaps { (self.config.general.gaps_out, self.config.general.gaps_in) } else { (0, 0) };
        let (x0, y0, x1, y1) = (area.loc.x, area.loc.y, area.loc.x + area.size.w, area.loc.y + area.size.h);
        let (cx, cy) = (x0 + area.size.w / 2, y0 + area.size.h / 2);
        let (l, t, r, b) = match zone {
            "left" => (x0, y0, cx, y1),
            "right" => (cx, y0, x1, y1),
            "max" => (x0, y0, x1, y1),
            "tl" => (x0, y0, cx, cy),
            "tr" => (cx, y0, x1, cy),
            "bl" => (x0, cy, cx, y1),
            "br" => (cx, cy, x1, y1),
            _ => return None,
        };
        let inset = |edge: i32, screen: i32| if edge == screen { go } else { gi / 2 };
        let (l2, t2, r2, b2) = (l + inset(l, x0), t + inset(t, y0), r - inset(r, x1), b - inset(b, y1));
        Some(Rectangle::new((l2, t2).into(), ((r2 - l2).max(80), (b2 - t2).max(80)).into()))
    }

    /// Which snap zone the pointer is in at the edge of the screen (floating mode), if any.
    pub fn snap_zone_at(&self, pos: Point<f64, Logical>) -> Option<(String, Rectangle<i32, Logical>)> {
        let fl = &self.config.floating;
        if !self.config.general.floating_mode || !fl.snap {
            return None;
        }
        let output = self.space.outputs().find(|o| self.space.output_geometry(o).is_some_and(|g| g.to_f64().contains(pos)))?;
        let area = self.work_area(output)?;
        let og = self.space.output_geometry(output)?;
        let d = fl.snap_distance.max(4) as f64;
        // measured on the whole output: the bar's strip counts as the edge too
        let (l, r) = (pos.x <= og.loc.x as f64 + d, pos.x >= (og.loc.x + og.size.w) as f64 - d);
        let (t, b) = (pos.y <= og.loc.y as f64 + d, pos.y >= (og.loc.y + og.size.h) as f64 - d);
        let zone = match (l, r, t, b) {
            (true, _, true, _) => "tl",
            (_, true, true, _) => "tr",
            (true, _, _, true) => "bl",
            (_, true, _, true) => "br",
            (_, _, true, _) => "max",
            (true, ..) => "left",
            (_, true, ..) => "right",
            _ => return None,
        };
        self.snap_rect(area, zone).map(|r| (zone.to_string(), r))
    }

    /// Snap the focused window (Super+arrows): "left", "right", "max", "tl", "tr", "bl", "br"; "restore": a half or quarter goes back
    /// to the way windows open, and a window that is already there comes out of its place and floats.
    pub fn snap_window(&mut self, zone: &str) {
        let Some(i) = self.focus.as_ref().and_then(|w| self.win_idx(w)) else { return };
        if self.wins[i].fullscreen || !self.wins[i].floating {
            return;
        }
        if zone == "restore" {
            if self.wins[i].snap.is_some() && !self.wins[i].free {
                self.wins[i].snap = None;
            } else if !self.wins[i].free {
                self.set_free(i, true);
            }
            self.arrange();
            return;
        }
        if !matches!(zone, "left" | "right" | "max" | "tl" | "tr" | "bl" | "br") {
            return;
        }
        self.wins[i].free = false;
        self.wins[i].snap = Some(zone.to_string());
        self.arrange();
    }

    /// Floating mode, Super+V: take the window out of its snapped place so it floats (and can be dragged and resized freely), or put it back.
    pub fn set_free(&mut self, i: usize, free: bool) {
        if free {
            if self.wins[i].float_geo.is_none() || !self.wins[i].free {
                let mi = self.shown_on(self.wins[i].ws).unwrap_or(self.focused_mon);
                let area = self.monitors.get(mi).and_then(|m| self.work_area(&m.output));
                self.wins[i].float_geo = Some(match area {
                    Some(a) => centered_in(a, self.config.floating.open_size.min(0.85)),
                    None => self.wins[i].rect,
                });
            }
            self.wins[i].free = true;
        } else {
            self.wins[i].free = false;
            self.wins[i].snap = None;
        }
    }

    /// Floating mode was switched on or off: windows keep their places when it starts, and go back to what they were when it ends.
    pub fn apply_window_mode(&mut self) {
        let on = self.config.general.floating_mode;
        if on == self.floating_applied {
            return;
        }
        self.floating_applied = on;
        for i in 0..self.wins.len() {
            if self.wins[i].fullscreen || self.wins[i].ws >= SPECIAL_WS {
                continue;
            }
            if on {
                self.wins[i].float_pref = self.wins[i].floating;
                self.wins[i].free = false;
                self.wins[i].snap = None;
                self.wins[i].floating = true;
            } else {
                self.wins[i].floating = self.wins[i].float_pref;
                self.wins[i].free = false;
                self.wins[i].snap = None;
                if !self.wins[i].float_pref {
                    self.wins[i].float_geo = None;
                }
            }
        }
        // there is no scratchpad in this mode: what is in it comes out
        if on {
            let back = self.cur_ws();
            for m in self.monitors.iter_mut() {
                if m.overlay == Some(SPECIAL_WS) {
                    m.overlay = None;
                }
            }
            for w in self.wins.iter_mut().filter(|w| w.ws == SPECIAL_WS) {
                w.ws = back;
                w.float_geo = None;
                w.base.w = 0.0;
            }
        }
        self.compile_binds();
        self.arrange();
    }

    /// The scratchpad is a layer over the current workspace: it opens above it (the workspace stays, dimmed) and closes again.
    fn toggle_special(&mut self) {
        let mi = self.focused_mon;
        if self.monitors.get(mi).is_some_and(|m| m.overlay == Some(SPECIAL_WS)) {
            self.hide_special(mi);
            return;
        }
        if !self.wins.iter().any(|w| w.ws == SPECIAL_WS) || mi >= self.monitors.len() {
            return;
        }
        for m in self.monitors.iter_mut() {
            if m.overlay == Some(SPECIAL_WS) {
                m.overlay = None;
            }
        }
        self.monitors[mi].overlay = Some(SPECIAL_WS);
        // its windows arrive like windows that open (they scale and fade in)
        let now: Duration = self.clock.now().into();
        for w in self.wins.iter_mut().filter(|w| w.ws == SPECIAL_WS) {
            w.base.w = 0.0;
            w.fade = 0.0;
            w.fade_anim = Some(Tween { from: 0.0, to: 1.0, start: now });
        }
        self.focus = None;
        self.arrange();
        if let Some(w) = self.wins.iter().rev().find(|w| w.ws == SPECIAL_WS).map(|w| w.window.clone()) {
            self.focus_window(Some(w));
        }
    }

    /// Close the scratchpad layer: its windows leave the way closed windows do (a picture of each shrinks and fades away).
    pub fn hide_special(&mut self, mi: usize) {
        let idx: Vec<usize> = (0..self.wins.len()).filter(|&i| self.wins[i].ws == SPECIAL_WS).collect();
        for i in idx {
            self.snapshot_ghost(i);
        }
        if let Some(m) = self.monitors.get_mut(mi) {
            m.overlay = None;
        }
        self.focus = None;
        self.arrange();
        self.refocus();
    }

    /// Super+Shift+S: the focused window goes into the scratchpad (a picture of it shrinks away), or comes back out of it to the
    /// workspace below (and pops in there).
    fn special_swap(&mut self) {
        let Some(i) = self.focused_idx() else { return };
        let mi = self.focused_mon;
        let window = self.wins[i].window.clone();
        if self.wins[i].ws == SPECIAL_WS {
            let back = self.monitors.get(mi).map_or(1, |m| m.ws);
            let now: Duration = self.clock.now().into();
            let w = &mut self.wins[i];
            w.ws = back;
            w.float_geo = None;
            w.floating = false;
            w.base.w = 0.0;
            w.fade = 0.0;
            w.fade_anim = Some(Tween { from: 0.0, to: 1.0, start: now });
            // the last one out closes the layer
            if !self.wins.iter().any(|w| w.ws == SPECIAL_WS) {
                if let Some(m) = self.monitors.get_mut(mi) {
                    m.overlay = None;
                }
            }
            self.focus = None;
            self.arrange();
            self.focus_window(Some(window));
        } else {
            self.snapshot_ghost(i);
            self.wins[i].ws = SPECIAL_WS;
            self.wins[i].float_geo = None;
            self.wins[i].fullscreen = false;
            self.focus = None;
            self.arrange();
            self.refocus();
        }
    }

    /// One window, by uid (the assistant's hands): focus, close, float, tile, fullscreen, unfullscreen, maximize, minimize,
    /// restore, move_to_workspace, move, resize, place.
    /// The maximize button of a floating window: it fills the usable area of its screen, again puts it back.
    pub fn set_maximized(&mut self, i: usize, on: bool) {
        if !self.wins[i].floating || self.wins[i].fullscreen || self.wins[i].max_from.is_some() == on {
            return;
        }
        if on {
            let Some(area) = self.shown_on(self.wins[i].ws).and_then(|mi| self.monitors.get(mi)).and_then(|m| {
                let og = self.space.output_geometry(&m.output)?;
                let zone = smithay::desktop::layer_map_for_output(&m.output).non_exclusive_zone();
                Some(Rectangle::<i32, Logical>::new(og.loc + zone.loc, zone.size))
            }) else { return };
            self.wins[i].max_from = Some(self.wins[i].float_geo.or(Some(self.wins[i].rect)));
            self.wins[i].float_geo = Some(area);
        } else if let Some(before) = self.wins[i].max_from.take() {
            self.wins[i].float_geo = before;
        }
        if self.config.general.floating_mode {
            self.wins[i].free = true;
        }
        self.arrange();
        let w = self.wins[i].window.clone();
        self.space.raise_element(&w, true);
    }

    pub fn window_op(&mut self, uid: u64, op: &str, workspace: Option<u32>, rect: Option<[i32; 4]>) -> Result<(), String> {
        let Some(i) = self.wins.iter().position(|w| w.uid == uid) else { return Err(format!("no window {uid} (it may have closed); ask oxide_state again")) };
        let win = self.wins[i].window.clone();
        // the usable area of the monitor the window is on (not under the bar)
        let area = {
            let mi = self.shown_on(self.wins[i].ws).unwrap_or(self.focused_mon);
            self.monitors.get(mi).and_then(|m| {
                let og = self.space.output_geometry(&m.output)?;
                let zone = smithay::desktop::layer_map_for_output(&m.output).non_exclusive_zone();
                Some(Rectangle::<i32, Logical>::new(og.loc + zone.loc, zone.size))
            })
        };
        match op {
            "focus" => {
                // a window on another workspace: go there first
                let ws = self.wins[i].ws;
                if ws == SPECIAL_WS && self.shown_on(ws).is_none() {
                    self.toggle_special();
                } else if ws >= oxide_config::GROUP_WS && self.shown_on(ws).is_none() {
                    // in a scratchpad group that is put away: show the group
                    if let Some(m) = self.monitors.get_mut(self.focused_mon) {
                        m.overlay = Some(ws);
                    }
                    self.arrange();
                } else if ws != SPECIAL_WS && self.shown_on(ws).is_none() {
                    self.switch_workspace(ws);
                }
                self.focus_window(Some(win.clone()));
                self.space.raise_element(&win, true);
            }
            "close" => {
                if let Some(t) = win.toplevel() {
                    t.send_close();
                } else if let Some(x) = win.x11_surface() {
                    let _ = x.close();
                }
            }
            "float" | "tile" => {
                self.wins[i].floating = op == "float";
                self.wins[i].fullscreen = false;
                self.wins[i].float_geo = None;
                self.arrange();
            }
            "fullscreen" | "unfullscreen" => {
                self.wins[i].fullscreen = op == "fullscreen";
                self.arrange();
            }
            "maximize" => {
                // fills the usable area (floating, so the others stay where they are underneath)
                let Some(a) = area else { return Err("no monitor".into()) };
                self.wins[i].floating = true;
                self.wins[i].fullscreen = false;
                self.wins[i].float_geo = Some(a);
                self.arrange();
                self.space.raise_element(&win, true);
            }
            "minimize" => {
                self.wins[i].ws = SPECIAL_WS;
                self.wins[i].float_geo = None;
                if self.focus.as_ref() == Some(&win) {
                    self.focus = None;
                }
                self.arrange();
                self.refocus();
            }
            "restore" => {
                let n = self.cur_ws();
                self.wins[i].ws = n;
                self.arrange();
                self.focus_window(Some(win));
            }
            "move_to_workspace" => {
                let n = workspace.filter(|n| *n >= 1 && *n < SPECIAL_WS).ok_or("workspace must be 1-9")?;
                self.wins[i].ws = n;
                if self.focus.as_ref() == Some(&win) {
                    self.focus = None;
                }
                self.arrange();
                self.refocus();
            }
            "place_rel" => {
                // a rectangle in permille of the usable area (the assistant's layouts)
                let r = rect.ok_or("a rect [x, y, w, h] in permille is needed")?;
                let a = area.ok_or("no monitor")?;
                let g = |v: i32, total: i32| (v as i64 * total as i64 / 1000) as i32;
                self.wins[i].floating = true;
                self.wins[i].fullscreen = false;
                self.wins[i].float_geo = Some(Rectangle::new((a.loc.x + g(r[0], a.size.w), a.loc.y + g(r[1], a.size.h)).into(), (g(r[2], a.size.w).max(120), g(r[3], a.size.h).max(80)).into()));
                self.arrange();
            }
            "move" | "resize" | "place" => {
                let r = rect.ok_or("a rect [x, y, w, h] is needed")?;
                let bs = self.wins[i].border.max(0);
                let cur = self.wins[i].float_geo.unwrap_or(self.wins[i].rect);
                let (x, y) = if op == "resize" { (cur.loc.x, cur.loc.y) } else { (r[0], r[1]) };
                let (w, h) = if op == "move" { (cur.size.w, cur.size.h) } else { (r[2].max(120) + 2 * bs, r[3].max(80) + 2 * bs) };
                self.wins[i].floating = true;
                self.wins[i].fullscreen = false;
                self.wins[i].float_geo = Some(Rectangle::new((x, y).into(), (w, h).into()));
                self.arrange();
            }
            other => return Err(format!("unknown window operation {other}")),
        }
        self.dirty = true;
        Ok(())
    }

    pub fn move_to_workspace(&mut self, n: u32) {
        if n == 0 || n >= SPECIAL_WS {
            return;
        }
        let Some(i) = self.focused_idx() else { return };
        let window = self.wins[i].window.clone();
        self.wins[i].ws = n;
        self.wins[i].float_geo = None;
        self.focus = None;
        // you follow it: the workspace switches along and the window keeps the focus, so the same key moves it on
        self.switch_workspace(n);
        self.focus_window(Some(window));
    }

    /// Monitor whose center is nearest in direction `dir` from the focused monitor.
    fn monitor_in_dir(&self, dir: Dir) -> Option<usize> {
        let geos: Vec<Rect> = self
            .monitors
            .iter()
            .filter_map(|m| self.space.output_geometry(&m.output))
            .map(to_rect)
            .collect();
        if geos.len() != self.monitors.len() {
            return None;
        }
        neighbor(&geos, self.focused_mon, dir)
    }

    pub(crate) fn focused_idx(&self) -> Option<usize> {
        // while a popup holds the keyboard, actions from it (the window options) apply to the window it was opened over
        let w = self.focus.clone().or_else(|| self.layer_focus.as_ref().and_then(|_| self.last_focus.get(&self.cur_ws()).cloned()));
        w.as_ref().and_then(|w| self.win_idx(w))
    }

    fn ws_windows(&self) -> Vec<usize> {
        let ws = self.cur_ws();
        (0..self.wins.len()).filter(|&i| self.wins[i].ws == ws && !self.tab_hidden(i)).collect()
    }

    pub(crate) fn neighbor_of_focus(&self, dir: Dir) -> Option<(usize, usize)> {
        let cur = self.focused_idx()?;
        let idxs = self.ws_windows();
        let rects: Vec<Rect> = idxs.iter().map(|&i| to_rect(self.wins[i].rect)).collect();
        let pos = idxs.iter().position(|&i| i == cur)?;
        neighbor(&rects, pos, dir).map(|n| (cur, idxs[n]))
    }

    pub fn dispatch_action(&mut self, action: &Action) {
        match action {
            Action::Exec(cmd) => {
                // panels of the bundled shell open without starting a process when it is listening
                let call = match cmd.trim() {
                    "oxide-ctl launcher" => Some("toggleLauncher"),
                    c => c.strip_prefix("oxide-ctl ipc shell ").filter(|f| !f.contains(' ')),
                };
                if !call.is_some_and(|c| self.shell_call(c)) {
                    self.spawn(cmd);
                }
            }
            Action::ShowShortcuts => self.dispatch_action(&Action::Exec("oxide-ctl ipc shell toggleShortcuts".into())),
            Action::Close => {
                if let Some(w) = self.focused_idx().map(|i| self.wins[i].window.clone()) {
                    if let Some(t) = w.toplevel() {
                        t.send_close();
                    } else if let Some(x) = w.x11_surface() {
                        let _ = x.close();
                    }
                }
            }
            Action::ToggleFloating if self.config.general.floating_mode => {
                if let Some(i) = self.focused_idx() {
                    if !self.wins[i].float_pref && self.wins[i].fixed.is_none() && !self.wins[i].fullscreen {
                        let free = !self.wins[i].free;
                        self.set_free(i, free);
                        self.arrange();
                        if let Some(w) = self.focus.clone() {
                            self.space.raise_element(&w, false);
                        }
                    }
                }
            }
            Action::ToggleFloating => {
                if let Some(i) = self.focused_idx() {
                    self.wins[i].floating = !self.wins[i].floating;
                    self.wins[i].float_geo = None;
                    self.arrange();
                    if let Some(w) = self.focus.clone() {
                        self.space.raise_element(&w, false);
                    }
                }
            }
            Action::Console => self.set_console(!self.console_open),
            Action::ConsoleLaunch(kind) => {
                // a big game can take minutes before its first window (shaders, updates)
                let game = kind == "game";
                let wait = std::time::Duration::from_secs(if game { 300 } else { 60 });
                self.console_launch = matches!(kind.as_str(), "game" | "app").then(|| crate::state::ConsoleLaunch {
                    until: std::time::Instant::now() + wait,
                    game,
                    opened: false,
                });
            }
            Action::ConsoleOpen(on) => {
                // the shell closed (or opened) it by itself: only the state follows, the shell is not told again
                self.console_open = *on;
                self.console_closed_at = (!*on).then(std::time::Instant::now);
                self.pad.release();
            }
            Action::ShowOverlay => {
                self.overlay_until = if self.overlay_until.is_some() { None } else { Some(std::time::Instant::now() + std::time::Duration::from_secs(6)) };
                self.broadcast_state();
            }
            Action::ToggleAbove => {
                if let Some(i) = self.focused_idx() {
                    let on = !self.wins[i].above;
                    self.wins[i].above = on;
                    // in front of the others means it floats (a tile cannot cover another tile)
                    if on && !self.wins[i].floating {
                        self.wins[i].floating = true;
                        self.wins[i].float_geo = None;
                    }
                    self.arrange();
                }
            }
            Action::FocusUrgent => {
                if let Some(uid) = self.wins.iter().find(|w| w.urgent).map(|w| w.uid) {
                    let _ = self.window_op(uid, "focus", None, None);
                }
            }
            Action::ShowDesktop => {
                if self.desk_hidden.is_empty() {
                    let ws = self.cur_ws();
                    let hide: Vec<_> = self.wins.iter().filter(|w| (w.ws == ws || w.sticky) && w.ws != SPECIAL_WS).map(|w| (w.window.clone(), w.ws)).collect();
                    for (win, from) in &hide {
                        if let Some(i) = self.win_idx(win) {
                            self.wins[i].ws = SPECIAL_WS;
                        }
                        let _ = from;
                    }
                    self.focus = None;
                    self.desk_hidden = hide;
                } else {
                    for (win, from) in std::mem::take(&mut self.desk_hidden) {
                        if let Some(i) = self.win_idx(&win) {
                            if self.wins[i].ws == SPECIAL_WS {
                                self.wins[i].ws = from;
                            }
                        }
                    }
                }
                self.arrange();
                self.refocus();
            }
            Action::TogglePin => {
                if let Some(i) = self.focused_idx() {
                    let on = !self.wins[i].sticky;
                    self.wins[i].sticky = on;
                    if on && !self.wins[i].floating {
                        self.wins[i].floating = true;
                        self.wins[i].float_geo = None;
                    }
                    self.arrange();
                    if let Some(w) = self.focus.clone() {
                        self.space.raise_element(&w, false);
                    }
                }
            }
            Action::ToggleFullscreen => {
                if let Some(i) = self.focused_idx() {
                    self.wins[i].fullscreen = !self.wins[i].fullscreen;
                    self.arrange();
                }
            }
            Action::FocusDir(d) => {
                if let Some((_, n)) = self.neighbor_of_focus(*d) {
                    let w = self.wins[n].window.clone();
                    self.focus_window(Some(w));
                }
            }
            Action::MoveDir(d) => {
                if let Some((a, b)) = self.neighbor_of_focus(*d) {
                    if !self.wins[a].floating && !self.wins[b].floating {
                        self.wins.swap(a, b);
                        self.arrange();
                    }
                }
            }
            Action::Workspace(n) => self.switch_workspace(*n),
            Action::MoveToWorkspace(n) => self.move_to_workspace(*n),
            Action::WorkspaceExisting(d) => {
                let n = self.existing_workspace(*d);
                self.switch_workspace(n);
            }
            Action::WorkspaceRel(d) => {
                let n = self.rel_workspace(*d);
                self.switch_workspace(n);
            }
            Action::MoveToWorkspaceRel(d) => {
                let n = self.rel_workspace(*d);
                self.move_to_workspace(n);
            }
            Action::ToggleSpecial => self.toggle_special(),
            Action::CycleWindows(d) => self.cycle_windows(*d),
            Action::CycleAppWindows(d) => self.cycle_app_windows(*d),
            Action::FocusWindow(uid) => {
                let _ = self.window_op(*uid, "focus", None, None);
            }
            Action::EnterMode(name) => {
                if self.mode_binds.iter().any(|(m, _)| m == name) {
                    self.active_mode = Some(name.clone());
                } else {
                    tracing::warn!("enter_mode: there is no [[mode]] named {name:?}");
                }
                self.broadcast_state();
            }
            Action::ExitMode => {
                self.active_mode = None;
                self.broadcast_state();
            }
            Action::Chain(actions) => {
                for a in actions {
                    self.dispatch_action(a);
                }
            }
            Action::SnapWindow(z) => self.snap_window(z),
            Action::ToggleWindowMode => {
                let mut c = self.user_config.clone();
                c.general.floating_mode = !c.general.floating_mode;
                // display settings that are only being tried are not written
                let _ = oxide_config::Config { monitors: self.confirmed_monitors(), ..c.clone() }.save();
                self.config_mtime = crate::confwatch::mtime();
                self.apply_config(c);
            }
            Action::MoveToSpecial => self.special_swap(),
            Action::FocusMonitor(d) => {
                if let Some(mi) = self.monitor_in_dir(*d) {
                    self.focused_mon = mi;
                    self.refocus();
                    // park the pointer on the newly focused monitor
                    if let Some(g) = self.space.output_geometry(&self.monitors[mi].output) {
                        self.pointer.set_location((g.loc.x as f64 + g.size.w as f64 / 2.0, g.loc.y as f64 + g.size.h as f64 / 2.0).into());
                    }
                    self.dirty = true;
                }
            }
            Action::MoveToMonitor(d) => {
                if let (Some(mi), Some(i)) = (self.monitor_in_dir(*d), self.focused_idx()) {
                    self.wins[i].ws = self.monitors[mi].ws;
                    self.wins[i].float_geo = None;
                    self.focus = None;
                    self.arrange();
                    let w = self.wins[i].window.clone();
                    self.focus_window(Some(w));
                }
            }
            Action::CycleLayout => {
                let ws = self.cur_ws();
                let next = match self.layout_of(ws) {
                    LayoutKind::Dwindle => LayoutKind::Master,
                    LayoutKind::Master => LayoutKind::Scrolling,
                    LayoutKind::Scrolling => LayoutKind::Dwindle,
                };
                self.ws_layout.insert(ws, next);
                self.arrange();
            }
            Action::GrowMaster | Action::ShrinkMaster => {
                let d = if matches!(action, Action::GrowMaster) { 0.05 } else { -0.05 };
                let l = &mut self.config.layout;
                l.scroll_width = (l.scroll_width + d).clamp(0.25, 1.0);
                l.master_factor = (l.master_factor + d).clamp(0.1, 0.9);
                l.split_ratio = (l.split_ratio + d).clamp(0.1, 0.9);
                self.arrange();
            }
            Action::ReloadConfig => {
                let _ = self.reload_config_from_disk();
            }
            Action::SendKey(combo) => self.send_key(combo),
            Action::ToggleScratchpad(name) => self.toggle_scratchpad(name),
            Action::ToggleOverview => self.toggle_overview(),
            Action::SetProfile(p) => self.set_profile(p),
            Action::Lock => self.lock_now(),
            Action::Quit => self.loop_signal.stop(),
            Action::ToggleGroup => self.toggle_group(),
            Action::MoveIntoGroup(d) => self.move_into_group(*d),
            Action::GroupNext => self.group_cycle(1),
            Action::GroupPrev => self.group_cycle(-1),
            Action::LeaveGroup => self.leave_group(),
            Action::ZoomIn => self.zoom_steps(1.0),
            Action::ZoomOut => self.zoom_steps(-1.0),
            Action::ZoomReset => self.zoom_reset(),
        }
    }

    pub fn state_info(&self) -> State {
        // while a popup or launcher holds the keyboard, the window it was opened over still counts as the focused one
        let ctx_focus = if self.focus.is_none() && self.layer_focus.is_some() {
            self.last_focus.get(&self.cur_ws()).filter(|w| self.win_idx(w).is_some()).cloned()
        } else {
            None
        };
        let focus = self.focus.as_ref().or(ctx_focus.as_ref());
        // only workspaces that hold windows or are on a screen exist
        let mut ids: Vec<u32> = self
            .wins
            .iter()
            .map(|w| w.ws)
            .chain(self.monitors.iter().map(|m| m.ws))
            // the workspaces of macro scratchpads are not workspaces you visit
            .filter(|&id| id < oxide_config::GROUP_WS)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let workspaces = ids
            .into_iter()
            .map(|id| WorkspaceInfo {
                id,
                windows: self.wins.iter().filter(|w| w.ws == id).count() as u32,
                visible: self.monitors.iter().any(|m| m.ws == id || m.overlay == Some(id)),
                special: id == SPECIAL_WS,
            })
            .collect();
        let (app_id, title) = focus.map(window_info).unwrap_or_default();
        State {
            profile: self.profile_applied.clone(),
            profile_choice: self.user_config.power.profile.clone(),
            on_ac: crate::power::on_ac(),
            animations: self.config.animations.enabled,
            active_workspace: self.cur_ws(),
            workspaces,
            layout: match self.layout_of(self.cur_ws()) {
                LayoutKind::Dwindle => "dwindle".into(),
                LayoutKind::Master => "master".into(),
                LayoutKind::Scrolling => "scrolling".into(),
            },
            focused: focus.map(|_| FocusedWindow { app_id, title }),
            windows: self
                .wins
                .iter()
                .map(|w| {
                    let (app_id, title) = window_info(&w.window);
                    let rule = self.config.rules.iter().find(|r| r.title.is_none() && r.app_id.as_ref().is_some_and(|a| a.eq_ignore_ascii_case(&app_id))).cloned();
                    WindowInfo {
                        uid: w.uid,
                        app_id,
                        title,
                        workspace: w.ws,
                        floating: w.floating,
                        focused: focus == Some(&w.window),
                        fullscreen: w.fullscreen,
                        signal: w.signal.map(|s| s.0.name().to_string()).unwrap_or_default(),
                        rule,
                        geometry: {
                            let r = w.cur.rounded();
                            [r.loc.x, r.loc.y, r.size.w, r.size.h]
                        },
                        target: [w.rect.loc.x, w.rect.loc.y, w.rect.size.w, w.rect.size.h],
                        urgent: w.urgent,
                    }
                })
                .collect(),
            outputs: self
                .monitors
                .iter()
                .enumerate()
                .filter_map(|(mi, m)| {
                    let geo = self.space.output_geometry(&m.output)?;
                    let mode = m.output.current_mode()?;
                    Some(OutputInfo {
                        name: m.output.name(),
                        width: geo.size.w,
                        height: geo.size.h,
                        x: geo.loc.x,
                        y: geo.loc.y,
                        scale: m.output.current_scale().fractional_scale(),
                        refresh: mode.refresh as f64 / 1000.0,
                        workspace: m.ws,
                        focused: mi == self.focused_mon,
                    })
                })
                .collect(),
            config_error: self.config_error.clone(),
            whats_new: self.whats_new.clone(),
            super_held: self.super_held || self.overlay_until.is_some(),
            mode: self.active_mode.clone(),
            groups: self.groups_info(),
            sticky: self.key_filter.sticky_names(),
            sticky_locked: self.key_filter.locked_names(),
            zoom: self.focused_zoom(),
            locked: self.locked(),
            switcher: self.cycle.as_ref().filter(|_| self.config.floating.switcher).map(|(list, idx)| oxide_ipc::Switcher {
                uids: list.iter().filter_map(|w| self.win_idx(w)).map(|i| self.wins[i].uid).collect(),
                index: *idx,
            }),
        }
    }
}

/// Render a window's current contents into a texture (physical size = geometry x scale).
fn snapshot_window(
    renderer: &mut smithay::backend::renderer::gles::GlesRenderer,
    window: &Window,
    scale: f64,
) -> Option<smithay::backend::renderer::gles::GlesTexture> {
    use smithay::{
        backend::{
            allocator::Fourcc,
            renderer::{
                element::{surface::WaylandSurfaceRenderElement, AsRenderElements},
                gles::GlesTexture,
                utils::draw_render_elements,
                Bind, Color32F, Frame, Offscreen, Renderer,
            },
        },
        desktop::space::SpaceElement,
        utils::{Physical, Scale, Transform},
    };
    let geo = SpaceElement::geometry(window);
    if geo.size.w <= 0 || geo.size.h <= 0 {
        return None;
    }
    let phys: Size<i32, Physical> = geo.size.to_f64().to_physical(scale).to_i32_ceil();
    let mut tex: GlesTexture =
        Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, (phys.w, phys.h).into()).ok()?;
    let loc: Point<i32, Physical> = Point::<i32, Logical>::from((-geo.loc.x, -geo.loc.y)).to_physical_precise_round(scale);
    let els: Vec<WaylandSurfaceRenderElement<_>> = window.render_elements(renderer, loc, Scale::from(scale), 1.0);
    if els.is_empty() {
        return None;
    }
    {
        let mut fb = renderer.bind(&mut tex).ok()?;
        let mut frame = renderer.render(&mut fb, phys, Transform::Normal).ok()?;
        let full = Rectangle::from_size(phys);
        frame.clear(Color32F::TRANSPARENT, &[full]).ok()?;
        draw_render_elements(&mut frame, scale, &els, &[full]).ok()?;
        let _sync = frame.finish().ok()?;
    }
    Some(tex)
}
