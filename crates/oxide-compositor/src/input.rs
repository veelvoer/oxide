//! Keyboard shortcuts, pointer routing and focus.
use oxide_config::Action;
use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, KeyState,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    desktop::{layer_map_for_output, WindowSurfaceType},
    input::{
        keyboard::{keysyms, FilterResult},
        pointer::{AxisFrame, ButtonEvent, MotionEvent, RelativeMotionEvent},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{IsAlive, Logical, Point, SERIAL_COUNTER},
    wayland::{
        pointer_constraints::{with_pointer_constraint, PointerConstraint},
        shell::wlr_layer::Layer,
    },
};

use crate::state::{Oxide, MOD_ALT, MOD_CTRL, MOD_LOGO, MOD_SHIFT};

enum Hit {
    Bind(Action),
    Vt(i32),
    Capture(String, String),
}

impl Oxide {
    pub fn process_input_event<B: InputBackend>(&mut self, event: InputEvent<B>) {
        self.idle_notifier_state.notify_activity(&self.seat);
        self.last_input = std::time::Instant::now();
        // the mouse is used again: the pointer is back
        if matches!(&event, InputEvent::PointerMotion { .. } | InputEvent::PointerMotionAbsolute { .. } | InputEvent::PointerButton { .. }) && self.pad_cursor_hidden {
            self.pad_cursor_hidden = false;
            self.dirty = true;
        }
        match event {
            InputEvent::GestureSwipeBegin { event } => {
                use smithay::backend::input::GestureBeginEvent;
                self.swipe = Some((event.fingers(), 0.0));
                // swipes with another number of fingers than the workspace swipe belong to the program under the pointer
                if event.fingers() != self.config.input.swipe_fingers {
                    let ev = smithay::input::pointer::GestureSwipeBeginEvent { serial: SERIAL_COUNTER.next_serial(), time: Event::time_msec(&event), fingers: event.fingers() };
                    let p = self.pointer.clone();
                    p.gesture_swipe_begin(self, &ev);
                    p.frame(self);
                }
            }
            InputEvent::GestureSwipeUpdate { event } => {
                use smithay::backend::input::GestureSwipeUpdateEvent;
                let (want, dist, invert) = (self.config.input.swipe_fingers, self.config.input.swipe_distance.max(10.0), self.config.input.swipe_invert);
                if self.swipe.is_some_and(|(f, _)| f != 0 && f != want) {
                    let ev = smithay::input::pointer::GestureSwipeUpdateEvent { time: Event::time_msec(&event), delta: (event.delta_x(), event.delta_y()).into() };
                    let p = self.pointer.clone();
                    p.gesture_swipe_update(self, &ev);
                    p.frame(self);
                }
                let step = match &mut self.swipe {
                    Some((fingers, dx)) if want > 0 && *fingers == want => {
                        *dx += event.delta_x();
                        if dx.abs() >= dist {
                            // fingers moving left bring the next workspace in, like turning a page
                            let dir = if *dx < 0.0 { 1 } else { -1 };
                            // one workspace per swipe: the rest of this swipe is ignored (lift the fingers and swipe again)
                            *fingers = 0;
                            *dx = 0.0;
                            Some(if invert { -dir } else { dir })
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(d) = step {
                    self.dispatch_action(&oxide_config::Action::WorkspaceExisting(d));
                }
            }
            InputEvent::GestureSwipeEnd { event } => {
                use smithay::backend::input::GestureEndEvent;
                if self.swipe.is_some_and(|(f, _)| f != 0 && f != self.config.input.swipe_fingers) {
                    let ev = smithay::input::pointer::GestureSwipeEndEvent { serial: SERIAL_COUNTER.next_serial(), time: Event::time_msec(&event), cancelled: event.cancelled() };
                    let p = self.pointer.clone();
                    p.gesture_swipe_end(self, &ev);
                    p.frame(self);
                }
                self.swipe = None;
            }
            // pinch (zoom, rotate) and hold (a finger resting) go to the program under the pointer
            InputEvent::GesturePinchBegin { event } => {
                use smithay::backend::input::GestureBeginEvent;
                let ev = smithay::input::pointer::GesturePinchBeginEvent { serial: SERIAL_COUNTER.next_serial(), time: Event::time_msec(&event), fingers: event.fingers() };
                let p = self.pointer.clone();
                p.gesture_pinch_begin(self, &ev);
                p.frame(self);
            }
            InputEvent::GesturePinchUpdate { event } => {
                use smithay::backend::input::GesturePinchUpdateEvent as _;
                use smithay::backend::input::GestureSwipeUpdateEvent as _;
                let ev = smithay::input::pointer::GesturePinchUpdateEvent { time: Event::time_msec(&event), delta: (event.delta_x(), event.delta_y()).into(), scale: event.scale(), rotation: event.rotation() };
                let p = self.pointer.clone();
                p.gesture_pinch_update(self, &ev);
                p.frame(self);
            }
            InputEvent::GesturePinchEnd { event } => {
                use smithay::backend::input::GestureEndEvent;
                let ev = smithay::input::pointer::GesturePinchEndEvent { serial: SERIAL_COUNTER.next_serial(), time: Event::time_msec(&event), cancelled: event.cancelled() };
                let p = self.pointer.clone();
                p.gesture_pinch_end(self, &ev);
                p.frame(self);
            }
            InputEvent::GestureHoldBegin { event } => {
                use smithay::backend::input::GestureBeginEvent;
                let ev = smithay::input::pointer::GestureHoldBeginEvent { serial: SERIAL_COUNTER.next_serial(), time: Event::time_msec(&event), fingers: event.fingers() };
                let p = self.pointer.clone();
                p.gesture_hold_begin(self, &ev);
                p.frame(self);
            }
            InputEvent::GestureHoldEnd { event } => {
                use smithay::backend::input::GestureEndEvent;
                let ev = smithay::input::pointer::GestureHoldEndEvent { serial: SERIAL_COUNTER.next_serial(), time: Event::time_msec(&event), cancelled: event.cancelled() };
                let p = self.pointer.clone();
                p.gesture_hold_end(self, &ev);
                p.frame(self);
            }
            InputEvent::SwitchToggle { event } => {
                use smithay::backend::input::{Switch, SwitchState, SwitchToggleEvent};
                if event.switch() == Some(Switch::Lid) {
                    self.lid_event(event.state() == SwitchState::On);
                }
            }
            InputEvent::Keyboard { event } => self.on_key::<B>(event),
            InputEvent::PointerMotionAbsolute { event } => {
                // the nested test window can hold several monitors: the pointer then spans all of them
                let geos: Vec<_> = self.monitors.iter().filter_map(|m| self.space.output_geometry(&m.output)).collect();
                let geo = if self.winit.is_some() && geos.len() > 1 {
                    let x0 = geos.iter().map(|g| g.loc.x).min().unwrap_or(0);
                    let y0 = geos.iter().map(|g| g.loc.y).min().unwrap_or(0);
                    let x1 = geos.iter().map(|g| g.loc.x + g.size.w).max().unwrap_or(0);
                    let y1 = geos.iter().map(|g| g.loc.y + g.size.h).max().unwrap_or(0);
                    smithay::utils::Rectangle::<i32, smithay::utils::Logical>::new((x0, y0).into(), (x1 - x0, y1 - y0).into())
                } else {
                    let Some(out) = self.monitors.get(self.focused_mon).map(|m| m.output.clone()) else { return };
                    let Some(geo) = self.space.output_geometry(&out) else { return };
                    geo
                };
                let pos = event.position_transformed(geo.size) + geo.loc.to_f64();
                self.pointer_motion(pos, Event::time_msec(&event));
            }
            InputEvent::PointerMotion { event } => {
                let cur = self.pointer.current_location();
                let focus = self.surface_under(cur);
                let pointer = self.pointer.clone();
                pointer.relative_motion(
                    self,
                    focus.clone(),
                    &RelativeMotionEvent { delta: event.delta(), delta_unaccel: event.delta_unaccel(), utime: Event::time(&event) },
                );
                let locked = focus.as_ref().is_some_and(|(s, _)| {
                    with_pointer_constraint(s, &pointer, |c| {
                        c.is_some_and(|c| c.is_active() && matches!(&*c, PointerConstraint::Locked(_)))
                    })
                });
                if locked {
                    pointer.frame(self);
                } else {
                    let mut pos = self.clamp_to_outputs(cur + event.delta());
                    // confined (a strategy game in a window): not past the edge of the surface
                    let confined = focus.as_ref().filter(|(s, _)| {
                        with_pointer_constraint(s, &pointer, |c| c.is_some_and(|c| c.is_active() && matches!(&*c, PointerConstraint::Confined(_))))
                    });
                    if let Some((s, loc)) = confined {
                        let size = smithay::wayland::compositor::with_states(s, |d| {
                            d.data_map.get::<smithay::backend::renderer::utils::RendererSurfaceStateUserData>().and_then(|d| d.lock().unwrap().surface_size())
                        });
                        if let Some(size) = size {
                            pos.x = pos.x.clamp(loc.x, loc.x + (size.w - 1).max(0) as f64);
                            pos.y = pos.y.clamp(loc.y, loc.y + (size.h - 1).max(0) as f64);
                        }
                    }
                    self.pointer_motion(pos, Event::time_msec(&event));
                }
            }
            InputEvent::PointerButton { event } => self.on_button::<B>(event),
            InputEvent::PointerAxis { event } => self.on_axis::<B>(event),
            _ => {}
        }
    }

    /// A key from the physical keyboard: through the accessibility filters (sticky, slow, bounce keys) first. Keys sent by
    /// oxide-ctl, the phone app and send-key binds call `key_event` directly and are not filtered.
    fn on_key<B: InputBackend>(&mut self, event: B::KeyboardKeyEvent) {
        let (code, state, time) = (event.key_code(), event.state(), Event::time_msec(&event));
        let out = self.key_filter.key(code.raw(), state == KeyState::Pressed, self.a11y_now());
        self.run_key_filter(out, time);
    }

    fn a11y_now(&self) -> u64 {
        std::time::Duration::from(self.clock.now()).as_millis() as u64
    }

    /// Carry out what the key filter decided: pass key events on, start slow-key timers.
    fn run_key_filter(&mut self, out: Vec<oxide_config::a11y_keys::Out>, time: u32) {
        use oxide_config::a11y_keys::Out;
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        for o in out {
            match o {
                Out::Key { code, pressed } => {
                    let state = if pressed { KeyState::Pressed } else { KeyState::Released };
                    self.key_event(smithay::input::keyboard::Keycode::new(code), state, time);
                }
                Out::SlowTimer { code, after_ms } => {
                    let _ = self.loop_handle.insert_source(Timer::from_duration(std::time::Duration::from_millis(after_ms as u64)), move |_, _, st| {
                        let now = st.a11y_now();
                        let out = st.key_filter.slow_due(code, now);
                        st.run_key_filter(out, now as u32);
                        TimeoutAction::Drop
                    });
                }
            }
        }
    }

    /// `[accessibility]` changed: new key filter settings (turning sticky keys off lets go of the modifiers it held) and
    /// the middle-click paste switch.
    pub fn apply_accessibility(&mut self) {
        use smithay::reexports::wayland_server::Resource;
        use smithay::wayland::selection::primary_selection::{clear_primary_selection, set_primary_focus};
        let a = self.config.accessibility.clone();
        let out = self.key_filter.set_cfg((&a).into());
        if !out.is_empty() {
            let t = self.a11y_now() as u32;
            self.run_key_filter(out, t);
        }
        let was = self.primary_ok.swap(a.middle_click_paste, std::sync::atomic::Ordering::Relaxed);
        if was != a.middle_click_paste {
            let dh = self.display_handle.clone();
            if a.middle_click_paste {
                let focus = self.seat.get_keyboard().and_then(|k| k.current_focus());
                let client = focus.and_then(|s| dh.get_client(s.id()).ok());
                set_primary_focus(&dh, &self.seat, client);
            } else {
                // apps already running keep the protocol: offer them nothing and forget what was selected
                set_primary_focus(&dh, &self.seat, None);
                clear_primary_selection(&dh, &self.seat);
            }
        }
    }

    pub fn key_event(&mut self, keycode: smithay::input::keyboard::Keycode, state: KeyState, time: u32) {
        let serial = SERIAL_COUNTER.next_serial();
        let keyboard = self.seat.get_keyboard().unwrap();
        let locked = self.locked();
        if locked {
            self.focus_lock();
        }
        let layer_focused = locked || self.layer_focus.as_ref().is_some_and(|s| s.alive());
        let binds = std::mem::take(&mut self.binds);
        let mut suppressed = std::mem::take(&mut self.suppressed);
        if matches!(self.capture, Some(None)) && std::time::Instant::now() > self.capture_deadline {
            self.capture = None;
        }
        let capturing = matches!(self.capture, Some(None));
        // a program that asked for every key (VM, remote desktop, game) gets them; Super+Escape takes them back
        let bypass = self.bypass_binds || self.shortcuts_inhibited();

        let mut suppressed_esc = false;
        let (filtered, mods_changed) = keyboard.input_intercept::<FilterResult<Option<Hit>>, _>(self, keycode, state, |st, mods, handle| {
            let Some(sym) = handle.raw_latin_sym_or_raw_current_sym() else { return FilterResult::Forward };
            st.note_key_for_hud(sym.raw(), state == KeyState::Pressed);
            // Escape zooms back in from the overview
            if st.overview.is_some() && sym.raw() == keysyms::KEY_Escape {
                if state == KeyState::Pressed {
                    suppressed_esc = true;
                    return FilterResult::Intercept(Some(Hit::Bind(Action::ToggleOverview)));
                }
                return FilterResult::Intercept(None);
            }
            if sym.raw() == keysyms::KEY_Escape && mods.logo && state == KeyState::Pressed && (st.inhibit_requested() || st.inhibit_off) {
                st.inhibit_off = !st.inhibit_off;
                return FilterResult::Intercept(None);
            }
            let modified = handle.modified_sym().raw();
            if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12).contains(&modified) {
                if state == KeyState::Pressed {
                    return FilterResult::Intercept(Some(Hit::Vt((modified - keysyms::KEY_XF86Switch_VT_1 + 1) as i32)));
                }
                return FilterResult::Intercept(None);
            }
            let is_alt = sym.raw() == keysyms::KEY_Alt_L || sym.raw() == keysyms::KEY_Alt_R;
            // Alt let go: an Alt+Tab choice is final
            if is_alt && state == KeyState::Released && st.cycle.is_some() {
                st.cycle_commit = true;
            }
            // Alt on its own (pressed and let go without anything in between) is not for the app: Electron and Chromium apps show
            // their hidden menu bar at it. It is held back until a key or a click shows that it is part of something.
            if is_alt && !locked && !bypass && !capturing && st.config.input.alt_tap_quiet {
                if state == KeyState::Pressed {
                    if st.alt_pending.is_none() && !mods.ctrl && !mods.logo && !mods.shift {
                        st.alt_pending = Some((keycode, time));
                        return FilterResult::Intercept(None);
                    }
                } else if st.alt_pending.is_some_and(|(k, _)| k == keycode) {
                    st.alt_pending = None;
                    return FilterResult::Intercept(None);
                }
            }
            if state == KeyState::Pressed {
                if capturing {
                    if is_modifier(sym.raw()) {
                        return FilterResult::Intercept(None);
                    }
                    let mut parts: Vec<&str> = vec![];
                    if mods.logo {
                        parts.push("SUPER");
                    }
                    if mods.ctrl {
                        parts.push("CTRL");
                    }
                    if mods.alt {
                        parts.push("ALT");
                    }
                    if mods.shift {
                        parts.push("SHIFT");
                    }
                    suppressed.push(sym);
                    return FilterResult::Intercept(Some(Hit::Capture(parts.join("+"), smithay::input::keyboard::xkb::keysym_get_name(sym))));
                }
                if locked || bypass {
                    return FilterResult::Forward;
                }
                let mut m = 0;
                if mods.logo {
                    m |= MOD_LOGO;
                }
                if mods.ctrl {
                    m |= MOD_CTRL;
                }
                if mods.alt {
                    m |= MOD_ALT;
                }
                if mods.shift {
                    m |= MOD_SHIFT;
                }
                // the number row counts by position, so Super+1..9 also work on layouts like AZERTY where the
                // unshifted keys give & é " ' ...
                let row = handle.raw_code().raw();
                let digit = (10..=19).contains(&row).then(|| smithay::input::keyboard::Keysym::from(if row == 19 { keysyms::KEY_0 } else { keysyms::KEY_1 + row - 10 }));
                // a binding mode: its own keys first, then the normal shortcuts; any other key is swallowed (modifiers pass,
                // so combinations still work)
                if let Some(mode) = st.active_mode.as_deref() {
                    let hit = st
                        .mode_binds
                        .iter()
                        .find(|(n, _)| n == mode)
                        .and_then(|(_, v)| v.iter().find(|b| b.mods == m && (b.sym == sym || digit == Some(b.sym))))
                        .or_else(|| binds.iter().find(|b| b.mods == m && (b.sym == sym || digit == Some(b.sym))))
                        .map(|b| b.action.clone());
                    if let Some(action) = hit {
                        suppressed.push(sym);
                        return FilterResult::Intercept(Some(Hit::Bind(action)));
                    }
                    if is_modifier(sym.raw()) {
                        return FilterResult::Forward;
                    }
                    suppressed.push(sym);
                    return FilterResult::Intercept(None);
                }
                if let Some(b) = binds.iter().find(|b| b.mods == m && (b.sym == sym || digit == Some(b.sym))) {
                    // popups and launchers keep their own keys, except the key remaps (Alt+J as Left works there too)
                    // (Super shortcuts and the media keys keep working over a popup: no text field wants those)
                    let always = m & MOD_LOGO != 0 || (m == 0 && (0x1008_ff00..=0x1008_ffff).contains(&sym.raw()));
                    if layer_focused && !always && !matches!(b.action, Action::SendKey(_)) {
                        return FilterResult::Forward;
                    }
                    suppressed.push(sym);
                    return FilterResult::Intercept(Some(Hit::Bind(b.action.clone())));
                }
                FilterResult::Forward
            } else if let Some(pos) = suppressed.iter().position(|s| *s == sym) {
                // swallow the release of an intercepted key
                suppressed.swap_remove(pos);
                FilterResult::Intercept(None)
            } else {
                FilterResult::Forward
            }
        });
        if self.cycle_commit {
            self.cycle_commit = false;
            self.commit_cycle();
        }
        let action = match filtered {
            FilterResult::Intercept(v) => v,
            FilterResult::Forward => {
                // something else is typed while Alt is held: the app gets the Alt first
                if state == KeyState::Pressed {
                    if let Some((akc, atime)) = self.alt_pending.take() {
                        keyboard.input_forward(self, akc, KeyState::Pressed, serial, atime, true);
                    }
                }
                keyboard.input_forward(self, keycode, state, serial, time, mods_changed);
                None
            }
        };
        let _ = suppressed_esc;
        self.binds = binds;
        self.suppressed = suppressed;
        if state == KeyState::Released && self.send_repeat.is_some_and(|(k, _)| k == keycode.raw()) {
            self.send_repeat = None;
        }
        match action {
            Some(Hit::Bind(action)) => {
                if let Action::SendKey(combo) = &action {
                    self.start_send_repeat(keycode.raw(), combo.clone());
                }
                self.dispatch_action(&action)
            }
            Some(Hit::Vt(n)) => self.change_vt(n),
            Some(Hit::Capture(mods, key)) => {
                // Escape alone cancels
                self.capture = if mods.is_empty() && key == "Escape" { None } else { Some(Some((mods, key))) };
            }
            None => {}
        }
    }

    /// Super held on its own for a moment shows the ambient HUD; any other key (a shortcut) or letting go hides it.
    pub fn note_key_for_hud(&mut self, sym: u32, pressed: bool) {
        let is_super = sym == keysyms::KEY_Super_L || sym == keysyms::KEY_Super_R;
        if is_super && pressed {
            if self.super_down.is_none() {
                self.super_down = Some(std::time::Instant::now());
                self.super_combo = false;
                let _ = self.loop_handle.insert_source(
                    smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_millis(220)),
                    |_, _, st| {
                        if st.super_down.is_some() && !st.super_combo && !st.super_held {
                            st.super_held = true;
                        }
                        smithay::reexports::calloop::timer::TimeoutAction::Drop
                    },
                );
            }
        } else if is_super {
            self.super_down = None;
            self.super_held = false;
        } else if pressed && self.super_down.is_some() {
            self.super_combo = true;
            self.super_held = false;
        }
    }

    fn current_mods(&self) -> u8 {
        let m = self.seat.get_keyboard().map(|k| k.modifier_state()).unwrap_or_default();
        (m.logo as u8 * MOD_LOGO) | (m.ctrl as u8 * MOD_CTRL) | (m.alt as u8 * MOD_ALT) | (m.shift as u8 * MOD_SHIFT)
    }

    /// A window asks to be moved (its title bar was dragged) or resized (`edges`: 1 left, 2 right, 4 top, 8 bottom). Only while
    /// the button that was pressed on it is still down.
    pub fn client_drag(&mut self, window: smithay::desktop::Window, serial: Option<smithay::utils::Serial>, edges: Option<u8>) {
        let pointer = self.pointer.clone();
        let held = match serial {
            Some(s) => pointer.has_grab(s),
            // X11 tells no serial
            None => pointer.is_grabbed(),
        };
        let own = pointer.grab_start_data().and_then(|d| d.focus).is_some_and(|(s, _)| {
            let mut root = s;
            while let Some(p) = smithay::wayland::compositor::get_parent(&root) {
                root = p;
            }
            self.window_for_surface(&root).as_ref() == Some(&window)
        });
        tracing::debug!(held, own, ?serial, ?edges, grab = ?pointer.grab_start_data().map(|d| (d.focus.is_some(), d.button)), "a window asks to be moved or resized");
        if !held || !own || self.drag.is_some() || self.locked() {
            return;
        }
        let button = pointer.grab_start_data().map_or(0x110, |d| d.button);
        let time = self.clock.now().as_millis();
        // the press belongs to the compositor from here on: the window sees the pointer leave
        pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), time);
        if self.start_drag_of(window, button, edges.is_some()) {
            if let (Some(d), Some(e)) = (self.drag.as_mut(), edges) {
                (d.left, d.top) = (e & 1 != 0, e & 4 != 0);
                if !d.tiled {
                    d.edges = e;
                }
            }
            let pos = pointer.current_location();
            pointer.motion(self, None, &MotionEvent { location: pos, serial: SERIAL_COUNTER.next_serial(), time });
            pointer.frame(self);
        }
    }

    fn start_drag(&mut self, button: u32, resize: bool) -> bool {
        let pos = self.pointer.current_location();
        let Some(window) = self.space.element_under(pos).map(|(w, _)| w.clone()) else { return false };
        self.start_drag_of(window, button, resize)
    }

    fn start_drag_of(&mut self, window: smithay::desktop::Window, button: u32, resize: bool) -> bool {
        let pos = self.pointer.current_location();
        let Some(i) = self.win_idx(&window) else { return false };
        if self.wins[i].fullscreen {
            return false;
        }
        // like Hyprland: a tiled window stays tiled (Super+drag swaps it with the one you drop it on, Super+right-drag
        // moves the split); only floating windows move and resize freely
        let mut tiled = !self.wins[i].floating;
        // floating mode: a snapped window follows the pointer and goes back to its place when let go (unless dropped at an edge);
        // resizing it takes it out of its place
        let snapped = self.config.general.floating_mode && self.wins[i].floating && !self.wins[i].float_pref && self.wins[i].fixed.is_none() && !self.wins[i].free;
        if snapped && resize {
            self.wins[i].float_geo = Some(self.wins[i].rect);
            self.wins[i].free = true;
        } else if snapped {
            tiled = true;
        }
        let geo = if tiled { self.wins[i].rect } else { self.wins[i].float_geo.unwrap_or(self.wins[i].rect) };
        if self.wins[i].max_from.take().is_some() {
            self.dirty = true;
        }
        self.focus_window(Some(window.clone()));
        self.drag = Some(crate::state::Drag {
            window,
            resize,
            button,
            start_ptr: pos,
            start_geo: geo,
            left: pos.x < (geo.loc.x + geo.size.w / 2) as f64,
            top: pos.y < (geo.loc.y + geo.size.h / 2) as f64,
            tiled,
            edges: 0,
        });
        true
    }

    /// Floating mode: the window whose frame (grown by a few pixels, minus the window's own surface) holds `pos`, and which
    /// edges that is (1 left, 2 right, 4 top, 8 bottom). Dragging there resizes, like on any desktop.
    pub fn edge_hit(&self, pos: Point<f64, Logical>) -> Option<(usize, u8)> {
        if !self.config.general.floating_mode || self.locked() || self.layer_focus.is_some() || self.panel_under(pos) {
            return None;
        }
        let m = self.config.floating.resize_zone.clamp(2, 40) as f64;
        for w in self.space.elements().rev() {
            let Some(i) = self.win_idx(w) else { continue };
            let win = &self.wins[i];
            if !win.visible || win.fullscreen || !win.floating {
                continue;
            }
            let r = win.rect.to_f64();
            let b = win.border.max(0) as f64;
            let grown = smithay::utils::Rectangle::<f64, Logical>::new((r.loc.x - m, r.loc.y - m).into(), (r.size.w + 2.0 * m, r.size.h + 2.0 * m).into());
            if !grown.contains(pos) {
                continue;
            }
            let inner = smithay::utils::Rectangle::<f64, Logical>::new((r.loc.x + b, r.loc.y + b).into(), ((r.size.w - 2.0 * b).max(1.0), (r.size.h - 2.0 * b).max(1.0)).into());
            if inner.contains(pos) {
                return None;
            }
            let mut e = 0u8;
            if pos.x < r.loc.x + m + b {
                e |= 1;
            }
            if pos.x > r.loc.x + r.size.w - m - b {
                e |= 2;
            }
            if pos.y < r.loc.y + m + b {
                e |= 4;
            }
            if pos.y > r.loc.y + r.size.h - m - b {
                e |= 8;
            }
            // only the sides the pointer is really near (a corner when two)
            if pos.x >= r.loc.x && pos.x <= r.loc.x + r.size.w && pos.y >= r.loc.y && pos.y <= r.loc.y + r.size.h {
                if pos.x >= r.loc.x + b && pos.x <= r.loc.x + r.size.w - b {
                    e &= !3;
                }
                if pos.y >= r.loc.y + b && pos.y <= r.loc.y + r.size.h - b {
                    e &= !12;
                }
            }
            return (e != 0).then_some((i, e));
        }
        None
    }

    /// The cursor for the edges of a frame.
    fn edge_icon(e: u8) -> smithay::input::pointer::CursorIcon {
        use smithay::input::pointer::CursorIcon as C;
        match e {
            3 | 1 | 2 => if e == 1 { C::WResize } else { C::EResize },
            5 => C::NwResize,
            6 => C::NeResize,
            9 => C::SwResize,
            10 => C::SeResize,
            4 => C::NResize,
            8 => C::SResize,
            _ => C::Default,
        }
    }

    /// The button came up: a moved tiled window is swapped with the tiled window under the pointer (or goes back).
    fn end_drag(&mut self) {
        let Some(d) = self.drag.take() else { return };
        self.drag_ratio_start = None;
        self.snap_preview = None;
        let snap = self.snap_target.take();
        let Some(i) = self.win_idx(&d.window) else { return };
        self.wins[i].drag_geo = None;
        if let (Some(z), false) = (snap, d.resize) {
            // dropped at an edge: it snaps there (and is no longer free)
            self.wins[i].snap = Some(z);
            self.wins[i].free = false;
        }
        if d.tiled && !d.resize && !self.config.general.floating_mode {
            let pos = self.pointer.current_location();
            let ws = self.wins[i].ws;
            let target = (0..self.wins.len()).find(|&j| {
                j != i && self.wins[j].ws == ws && self.wins[j].visible && !self.wins[j].floating && !self.wins[j].fullscreen && self.wins[j].rect.to_f64().contains(pos)
            });
            if let Some(j) = target {
                self.wins.swap(i, j);
            }
        }
        self.arrange();
    }

    fn update_drag(&mut self, pos: Point<f64, Logical>) {
        let Some(d) = &self.drag else { return };
        let (dx, dy) = ((pos.x - d.start_ptr.x).round() as i32, (pos.y - d.start_ptr.y).round() as i32);
        let g = d.start_geo;
        let min = 120;
        let window = d.window.clone();
        let (tiled, resize) = (d.tiled, d.resize);
        if tiled && resize {
            // the split moves: growing toward the screen's middle or away from it, by how far the pointer went
            let Some(i) = self.win_idx(&window) else { return };
            let ws = self.wins[i].ws;
            let Some(mi) = self.monitors.iter().position(|m| m.ws == ws) else { return };
            let Some(og) = self.space.output_geometry(&self.monitors[mi].output) else { return };
            let in_left_half = (g.loc.x + g.size.w / 2) < og.loc.x + og.size.w / 2;
            let grow = if in_left_half { dx } else { -dx } as f32 / og.size.w.max(1) as f32;
            let start = self.drag_ratio_start.get_or_insert((self.config.layout.split_ratio, self.config.layout.master_factor));
            let (s0, m0) = *start;
            self.config.layout.split_ratio = (s0 + grow).clamp(0.1, 0.9);
            self.config.layout.master_factor = (m0 + grow).clamp(0.1, 0.9);
            self.arrange();
            return;
        }
        let new = if resize && d.edges != 0 {
            // an edge or a corner of the frame: only that side moves
            let e = d.edges;
            let (mut x, mut y, mut w, mut h) = (g.loc.x, g.loc.y, g.size.w, g.size.h);
            if e & 1 != 0 {
                x = g.loc.x + dx.min(g.size.w - min);
                w = (g.size.w - dx).max(min);
            }
            if e & 2 != 0 {
                w = (g.size.w + dx).max(min);
            }
            if e & 4 != 0 {
                y = g.loc.y + dy.min(g.size.h - min);
                h = (g.size.h - dy).max(min);
            }
            if e & 8 != 0 {
                h = (g.size.h + dy).max(min);
            }
            smithay::utils::Rectangle::new((x, y).into(), (w, h).into())
        } else if resize {
            let (x, w) = if d.left { (g.loc.x + dx.min(g.size.w - min), (g.size.w - dx).max(min)) } else { (g.loc.x, (g.size.w + dx).max(min)) };
            let (y, h) = if d.top { (g.loc.y + dy.min(g.size.h - min), (g.size.h - dy).max(min)) } else { (g.loc.y, (g.size.h + dy).max(min)) };
            smithay::utils::Rectangle::new((x, y).into(), (w, h).into())
        } else {
            smithay::utils::Rectangle::new((g.loc.x + dx, g.loc.y + dy).into(), g.size)
        };
        // floating mode: against the edge of the screen the window would snap
        let snapping = !resize && self.config.general.floating_mode;
        let found = if snapping { self.snap_zone_at(pos) } else { None };
        let show = found.as_ref().map(|f| f.1).filter(|_| self.config.floating.snap_preview);
        let target = found.map(|f| f.0);
        if show != self.snap_preview {
            self.snap_preview = show;
            self.dirty = true;
        }
        self.snap_target = target;
        if let Some(i) = self.win_idx(&window) {
            if tiled {
                // follows the pointer, its tile stays where it is until the drop
                self.wins[i].drag_geo = Some(new);
                self.space.raise_element(&window, false);
            } else {
                self.wins[i].float_geo = Some(new);
            }
            self.arrange();
        }
    }

    /// A click or scroll while a lone Alt was held back: the app should know Alt is down (Alt+click).
    fn flush_alt(&mut self) {
        if let Some((akc, atime)) = self.alt_pending.take() {
            if let Some(kb) = self.seat.get_keyboard() {
                kb.input_forward(self, akc, KeyState::Pressed, SERIAL_COUNTER.next_serial(), atime, true);
                // a key in between: letting go of Alt after the click must not count as a lone Alt tap
                let f24 = smithay::input::keyboard::Keycode::new(194 + 8);
                kb.input_forward(self, f24, KeyState::Pressed, SERIAL_COUNTER.next_serial(), atime, false);
                kb.input_forward(self, f24, KeyState::Released, SERIAL_COUNTER.next_serial(), atime, false);
            }
        }
    }

    fn on_button<B: InputBackend>(&mut self, event: B::PointerButtonEvent) {
        self.flush_alt();
        let (state, time) = (event.state(), Event::time_msec(&event));
        self.button_event(event.button_code(), state, time);
        // sticky keys: a click uses up the latched modifiers (Shift+click, Super+drag) when the button is let go
        let out = self.key_filter.button(state == ButtonState::Pressed);
        self.run_key_filter(out, time);
    }

    pub fn button_event(&mut self, code: u32, state: ButtonState, time: u32) {
        let serial = SERIAL_COUNTER.next_serial();
        // Super + click (drag a window) is a shortcut too: no HUD
        if self.super_down.is_some() {
            self.super_combo = true;
            self.super_held = false;
        }
        if code == 0x110 && self.overview_button(state == ButtonState::Pressed) {
            return;
        }
        // interactive move/resize
        if let Some(d) = &self.drag {
            if state == ButtonState::Released && d.button == code {
                self.end_drag();
            }
            return;
        }
        if state == ButtonState::Pressed && !self.pointer.is_grabbed() && !self.locked() {
            let mods = self.current_mods();
            let hit = self.mouse_binds.iter().find(|b| b.mods == mods && b.button == code).map(|b| b.action);
            if let Some(action) = hit {
                let resize = matches!(action, oxide_config::MouseAction::ResizeWindow);
                if self.start_drag(code, resize) {
                    return;
                }
            }
        }
        if state == ButtonState::Pressed && code == 0x110 && !self.pointer.is_grabbed() && !self.locked() && self.current_mods() == 0 {
            let pos = self.pointer.current_location();
            if let Some((i, e)) = self.edge_hit(pos) {
                let window = self.wins[i].window.clone();
                if !self.wins[i].free && !self.wins[i].float_pref {
                    // an edge of a snapped window: it comes out of its place
                    self.wins[i].float_geo = Some(self.wins[i].rect);
                    self.wins[i].free = true;
                }
                let geo = self.wins[i].float_geo.unwrap_or(self.wins[i].rect);
                self.focus_window(Some(window.clone()));
                self.drag = Some(crate::state::Drag { window, resize: true, button: code, start_ptr: pos, start_geo: geo, left: e & 1 != 0, top: e & 4 != 0, tiled: false, edges: e });
                return;
            }
        }
        if state == ButtonState::Pressed && !self.pointer.is_grabbed() && !self.locked() {
            let pos = self.pointer.current_location();
            if self.group_click(pos) || self.tab_click(pos, code) {
                self.group_swallow = Some(code);
                return;
            }
        }
        if state == ButtonState::Released && self.group_swallow == Some(code) {
            self.group_swallow = None;
            return;
        }
        if state == ButtonState::Pressed && !self.pointer.is_grabbed() {
            let pos = self.pointer.current_location();
            self.focus_under(pos);
        }
        let pointer = self.pointer.clone();
        pointer.button(
            self,
            &ButtonEvent { button: code, state, serial, time },
        );
        pointer.frame(self);
    }

    fn on_axis<B: InputBackend>(&mut self, event: B::PointerAxisEvent) {
        self.flush_alt();
        let amount = |axis| {
            event.amount(axis).unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0)
        };
        if self.current_mods() == MOD_LOGO | MOD_CTRL {
            // Super + Ctrl + wheel zooms the screen (up = in), one step per wheel notch
            self.scroll_accum += amount(Axis::Vertical);
            while self.scroll_accum.abs() >= 15.0 {
                let step = if self.scroll_accum > 0.0 { 1.0 } else { -1.0 };
                self.scroll_accum -= 15.0 * step;
                self.zoom_steps(-step);
            }
            return;
        }
        if self.config.general.scroll_workspaces && self.current_mods() == MOD_LOGO {
            // Super + wheel switches workspace instead of scrolling the client
            self.scroll_accum += amount(Axis::Vertical);
            while self.scroll_accum.abs() >= 15.0 {
                let step = if self.scroll_accum > 0.0 { 1 } else { -1 };
                self.scroll_accum -= 15.0 * step as f64;
                self.dispatch_action(&Action::WorkspaceExisting(step));
            }
            return;
        }
        if self.current_mods() == 0 && !self.locked() && !self.pointer.is_grabbed() {
            let v = amount(Axis::Vertical);
            if self.tab_wheel(v) {
                return;
            }
        }
        let factor = Some(self.config.input.scroll_factor).filter(|f| f.is_finite() && *f > 0.0).unwrap_or(1.0);
        let mut frame = AxisFrame::new(Event::time_msec(&event)).source(event.source());
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let v = amount(axis);
            if v != 0.0 {
                frame = frame.relative_direction(axis, event.relative_direction(axis)).value(axis, v * factor);
                if let Some(d) = event.amount_v120(axis) {
                    frame = frame.v120(axis, (d * factor).round() as i32);
                }
            }
            if event.source() == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                frame = frame.stop(axis);
            }
        }
        let pointer = self.pointer.clone();
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// Activate the pointer constraint of the focused surface, release the previous one.
    fn update_constraint(&mut self) {
        let focus = self.pointer.current_focus();
        if let Some(prev) = self.constraint_surface.take() {
            if focus.as_ref() != Some(&prev) {
                with_pointer_constraint(&prev, &self.pointer, |c| {
                    if let Some(c) = c {
                        if c.is_active() {
                            c.deactivate();
                        }
                    }
                });
            } else {
                self.constraint_surface = Some(prev);
            }
        }
        if let Some(surface) = focus {
            let has = with_pointer_constraint(&surface, &self.pointer, |c| {
                c.is_some_and(|c| {
                    if !c.is_active() {
                        c.activate();
                    }
                    true
                })
            });
            if has {
                self.constraint_surface = Some(surface);
            }
        }
    }

    /// Keep the pointer inside the union of all outputs.
    pub fn clamp_to_outputs(&self, pos: Point<f64, Logical>) -> Point<f64, Logical> {
        let geos: Vec<_> = self.monitors.iter().filter_map(|m| self.space.output_geometry(&m.output)).collect();
        if geos.is_empty() || geos.iter().any(|g| g.to_f64().contains(pos)) {
            return pos;
        }
        let mut best = pos;
        let mut best_d = f64::MAX;
        for g in geos {
            let x = pos.x.clamp(g.loc.x as f64, (g.loc.x + g.size.w) as f64 - 1.0);
            let y = pos.y.clamp(g.loc.y as f64, (g.loc.y + g.size.h) as f64 - 1.0);
            let d = (x - pos.x).powi(2) + (y - pos.y).powi(2);
            if d < best_d {
                best_d = d;
                best = (x, y).into();
            }
        }
        best
    }

    pub fn pointer_motion(&mut self, pos: Point<f64, Logical>, time: u32) {
        let serial = SERIAL_COUNTER.next_serial();
        if self.drag.is_some() {
            // clients do not see the pointer while a window is dragged
            let pointer = self.pointer.clone();
            pointer.motion(self, None, &MotionEvent { location: pos, serial, time });
            pointer.frame(self);
            self.update_drag(pos);
            self.dirty = true;
            return;
        }
        // the overview takes the pointer: clients do not see it meanwhile
        if self.overview_motion(pos) {
            let pointer = self.pointer.clone();
            pointer.motion(self, None, &MotionEvent { location: pos, serial, time });
            pointer.frame(self);
            return;
        }
        // floating mode: the resize cursor over the edges of a window
        if self.config.general.floating_mode {
            let icon = self.edge_hit(pos).map(|(_, e)| Self::edge_icon(e));
            if icon != self.edge_cursor {
                self.edge_cursor = icon;
                self.cursor_status = match icon {
                    Some(i) => smithay::input::pointer::CursorImageStatus::Named(i),
                    None => smithay::input::pointer::CursorImageStatus::default_named(),
                };
            }
        }
        let under = self.surface_under(pos);
        let pointer = self.pointer.clone();
        pointer.motion(self, under, &MotionEvent { location: pos, serial, time });
        pointer.frame(self);
        self.dirty = true;
        self.update_constraint();

        // the monitor under the pointer is the active one (new windows open there)
        if !pointer.is_grabbed() && self.layer_focus.is_none() && !self.locked() {
            let mi = self.monitors.iter().position(|m| self.space.output_geometry(&m.output).is_some_and(|g| g.to_f64().contains(pos)));
            if let Some(mi) = mi.filter(|&mi| mi != self.focused_mon) {
                self.focused_mon = mi;
                self.refocus();
            }
        }

        if self.config.general.focus_follows_mouse && !self.no_ffm && !pointer.is_grabbed() && self.layer_focus.is_none() && !self.locked() {
            if let Some((w, _)) = self.space.element_under(pos).map(|(w, l)| (w.clone(), l)) {
                if self.focus.as_ref() != Some(&w) && self.win_idx(&w).is_some() {
                    self.focus_window(Some(w));
                }
            }
        }
    }

    /// Give keyboard focus to whatever is under `pos` (click to focus).
    fn focus_under(&mut self, pos: Point<f64, Logical>) {
        for m in &self.monitors {
            let Some(geo) = self.space.output_geometry(&m.output) else { continue };
            if !geo.to_f64().contains(pos) {
                continue;
            }
            let layers = layer_map_for_output(&m.output);
            let local = pos - geo.loc.to_f64();
            // the layer that really takes input at this point (a popup's empty input region lets the click through)
            let fullscreen = self.fullscreen_on(&m.output).is_some();
            let hit = [Layer::Overlay, Layer::Top].into_iter().filter(|l| !(fullscreen && *l == Layer::Top)).find_map(|layer| {
                layers.layers_on(layer).rev().find(|l| {
                    layers.layer_geometry(l).is_some_and(|g| {
                        g.to_f64().contains(local) && l.surface_under(local - g.loc.to_f64(), WindowSurfaceType::ALL).is_some()
                    })
                })
            });
            if let Some(l) = hit {
                if l.can_receive_keyboard_focus() {
                    let s = l.wl_surface().clone();
                    drop(layers);
                    self.focus_layer(s);
                    return;
                }
                return;
            }
        }
        if let Some(w) = self.space.element_under(pos).map(|(w, _)| w.clone()) {
            if self.win_idx(&w).is_some() {
                self.focus_window(Some(w));
            }
        }
    }

    /// Is there a panel or popup of the shell (top or overlay layer) that takes the pointer at `pos`?
    pub fn panel_under(&self, pos: Point<f64, Logical>) -> bool {
        let Some((m, ogeo)) = self.monitors.iter().find_map(|m| self.space.output_geometry(&m.output).filter(|g| g.to_f64().contains(pos)).map(|g| (m, g))) else { return false };
        let layers = layer_map_for_output(&m.output);
        let local = pos - ogeo.loc.to_f64();
        [Layer::Overlay, Layer::Top].into_iter().any(|layer| {
            layers.layers_on(layer).any(|l| {
                layers.layer_geometry(l).is_some_and(|g| g.to_f64().contains(local) && l.surface_under(local - g.loc.to_f64(), WindowSurfaceType::ALL).is_some())
            })
        })
    }

    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let m = self.monitors.iter().find(|m| {
            self.space.output_geometry(&m.output).is_some_and(|g| g.to_f64().contains(pos))
        })?;
        let ogeo = self.space.output_geometry(&m.output)?;
        if self.locked() {
            let ls = self.lock_surface_for(&m.output)?;
            return Some((ls.wl_surface().clone(), ogeo.loc.to_f64()));
        }
        let layers = layer_map_for_output(&m.output);
        let local = pos - ogeo.loc.to_f64();

        // topmost layer that really has a surface under the pointer: popups that are hidden stay mapped with an
        // empty input region and must not hide the visible ones below them
        let fullscreen = self.fullscreen_on(&m.output).is_some();
        let layer_hit = |layer: Layer| {
            if fullscreen && layer == Layer::Top {
                return None;
            }
            layers.layers_on(layer).rev().find_map(|l| {
                let lgeo = layers.layer_geometry(l)?;
                if !lgeo.to_f64().contains(local) {
                    return None;
                }
                l.surface_under(local - lgeo.loc.to_f64(), WindowSurfaceType::ALL)
                    .map(|(s, loc)| (s, (loc + lgeo.loc + ogeo.loc).to_f64()))
            })
        };

        if let Some(hit) = layer_hit(Layer::Overlay).or_else(|| layer_hit(Layer::Top)) {
            return Some(hit);
        }
        if let Some((w, loc)) = self.space.element_under(pos) {
            if let Some((s, sloc)) = w.surface_under(pos - loc.to_f64(), WindowSurfaceType::ALL) {
                return Some((s, (sloc + loc).to_f64()));
            }
        }
        layer_hit(Layer::Bottom).or_else(|| layer_hit(Layer::Background))
    }
}

impl Oxide {
    /// A send-key bind (like Alt+J sending Left) keeps sending while the key is held, with the keyboard's repeat settings.
    fn start_send_repeat(&mut self, code: u32, combo: String) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        self.repeat_gen += 1;
        let gen = self.repeat_gen;
        self.send_repeat = Some((code, gen));
        let delay = std::time::Duration::from_millis(self.config.input.repeat_delay.max(100) as u64);
        let period = std::time::Duration::from_millis((1000 / self.config.input.repeat_rate.max(1)) as u64);
        let _ = self.loop_handle.insert_source(Timer::from_duration(delay), move |_, _, state| {
            if state.send_repeat != Some((code, gen)) {
                return TimeoutAction::Drop;
            }
            state.send_key(&combo);
            TimeoutAction::ToDuration(period)
        });
    }
}

/// Shift, Ctrl, Alt, Super, Meta, Caps Lock and AltGr: keys that only change other keys.
fn is_modifier(raw: u32) -> bool {
    [
        keysyms::KEY_Shift_L, keysyms::KEY_Shift_R, keysyms::KEY_Control_L, keysyms::KEY_Control_R,
        keysyms::KEY_Alt_L, keysyms::KEY_Alt_R, keysyms::KEY_Super_L, keysyms::KEY_Super_R,
        keysyms::KEY_Meta_L, keysyms::KEY_Meta_R, keysyms::KEY_Caps_Lock, keysyms::KEY_ISO_Level3_Shift,
    ]
    .contains(&raw)
}
