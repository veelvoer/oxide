//! The smaller Wayland protocols that make real programs work: keyboard shortcuts inhibit (virtual machines, remote desktop,
//! games get every key), single pixel buffers, content type hints, system bell, xdg-foreign (portals and dialogs of other
//! processes). Each is a few lines here; smithay does the protocol.
use smithay::{
    delegate_input_method_manager, delegate_text_input_manager, delegate_virtual_keyboard_manager,
    desktop::space::SpaceElement,
    utils::{Logical, Rectangle},
    delegate_content_type, delegate_keyboard_shortcuts_inhibit, delegate_single_pixel_buffer, delegate_xdg_foreign, delegate_xdg_system_bell,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        input_method::{InputMethodHandler, PopupSurface as ImPopup},
        keyboard_shortcuts_inhibit::{KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor, KeyboardShortcutsInhibitorSeat},
        xdg_foreign::{XdgForeignHandler, XdgForeignState},
        xdg_system_bell::XdgSystemBellHandler,
    },
};

use crate::state::Oxide;

impl smithay::wayland::foreign_toplevel_list::ForeignToplevelListHandler for Oxide {
    fn foreign_toplevel_list_state(&mut self) -> &mut smithay::wayland::foreign_toplevel_list::ForeignToplevelListState {
        &mut self.foreign_toplevel_state
    }
}
smithay::delegate_foreign_toplevel_list!(Oxide);

impl Oxide {
    /// Tell task bars and switchers (ext-foreign-toplevel-list) about the windows: new ones, a changed title, closed ones go in
    /// `remove_win_at`.
    pub fn sync_toplevels(&mut self) {
        for i in 0..self.wins.len() {
            let (app_id, title) = crate::wm::window_info(&self.wins[i].window);
            if title.is_empty() && app_id.is_empty() {
                continue;
            }
            match &mut self.wins[i].foreign {
                None => {
                    let h = self.foreign_toplevel_state.new_toplevel::<Oxide>(title.clone(), app_id.clone());
                    self.wins[i].foreign = Some((h, title, app_id));
                }
                Some((h, t, a)) => {
                    let mut changed = false;
                    if *t != title {
                        h.send_title(&title);
                        *t = title;
                        changed = true;
                    }
                    if *a != app_id {
                        h.send_app_id(&app_id);
                        *a = app_id;
                        changed = true;
                    }
                    if changed {
                        h.send_done();
                    }
                }
            }
        }
        // the controlling protocols of other shells' bars follow the same windows and workspaces
        crate::toplevel_mgmt::sync(self);
        crate::ext_workspace::sync(self);
    }
}

impl KeyboardShortcutsInhibitHandler for Oxide {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.shortcuts_inhibit_state
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        // it works at once when its window has the keyboard; otherwise when it gets it (see `focus_changed`)
        if self.seat.get_keyboard().and_then(|k| k.current_focus()).as_ref() == Some(inhibitor.wl_surface()) {
            inhibitor.activate();
        }
    }
}
delegate_keyboard_shortcuts_inhibit!(Oxide);

impl XdgForeignHandler for Oxide {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.xdg_foreign_state
    }
}
delegate_xdg_foreign!(Oxide);

impl XdgSystemBellHandler for Oxide {
    fn ring(&mut self, _surface: Option<WlSurface>) {
        // the desktop's own bell: a short flash of the shell's busy signal is enough; nothing to do for now
        tracing::debug!("system bell");
    }
}
delegate_xdg_system_bell!(Oxide);

delegate_single_pixel_buffer!(Oxide);
delegate_content_type!(Oxide);

impl Oxide {
    /// A program that asked for all keys (a VM viewer, a remote desktop, a game) has the keyboard, and the user has not taken the keys back.
    pub fn shortcuts_inhibited(&self) -> bool {
        !self.inhibit_off && self.seat.keyboard_shortcuts_inhibited()
    }

    /// The focused window asked for all keys (whether or not the user has taken them back).
    pub fn inhibit_requested(&self) -> bool {
        self.seat.keyboard_shortcuts_inhibited()
    }

    /// The focus moved: the inhibitor of the window that has it now starts, the one that lost it stops counting (smithay checks the focus).
    pub fn activate_inhibitor_for(&mut self, surface: Option<&WlSurface>) {
        self.inhibit_off = false;
        if let Some(i) = surface.and_then(|s| self.seat.keyboard_shortcuts_inhibitor_for_surface(s)) {
            i.activate();
        }
    }
}

// ---- input methods: typing Chinese, Japanese, Korean and accents (fcitx5, ibus), and on-screen keyboards
delegate_text_input_manager!(Oxide);
delegate_virtual_keyboard_manager!(Oxide);
delegate_input_method_manager!(Oxide);

impl InputMethodHandler for Oxide {
    fn new_popup(&mut self, surface: ImPopup) {
        self.im_popups.push(surface);
        self.dirty = true;
    }

    fn dismiss_popup(&mut self, surface: ImPopup) {
        self.im_popups.retain(|p| p != &surface);
        self.dirty = true;
    }

    fn popup_repositioned(&mut self, _surface: ImPopup) {
        self.dirty = true;
    }

    /// Where the window that is being typed in is (the candidate window is placed under the text cursor inside it).
    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        self.wins
            .iter()
            .find(|w| crate::wm::surface_of(&w.window).as_ref() == Some(parent))
            .and_then(|w| self.space.element_location(&w.window).map(|l| Rectangle::new(l, w.window.geometry().size)))
            .unwrap_or_default()
    }
}

impl Oxide {
    /// The candidate windows of the input method, with the place of their parent's surface on the screen.
    pub fn im_popup_places(&self) -> Vec<(WlSurface, smithay::utils::Point<i32, Logical>)> {
        self.im_popups
            .iter()
            .filter(|p| p.alive())
            .map(|p| {
                let base = self.wins.iter().find(|w| p.get_parent().is_some_and(|pp| crate::wm::surface_of(&w.window).as_ref() == Some(&pp.surface))).and_then(|w| self.space.element_location(&w.window)).unwrap_or_default();
                // under the text cursor, kept on the screen
                let r = p.text_input_rectangle();
                let loc = base + smithay::utils::Point::from((r.loc.x, r.loc.y + r.size.h));
                (p.wl_surface().clone(), loc)
            })
            .collect()
    }
}

// ---- sandboxes (Flatpak, bubblewrap): a program in a sandbox gets a socket of its own and sees fewer protocols
impl smithay::wayland::security_context::SecurityContextHandler for Oxide {
    fn context_created(&mut self, source: smithay::wayland::security_context::SecurityContextListenerSource, context: smithay::wayland::security_context::SecurityContext) {
        tracing::info!(engine = ?context.sandbox_engine, app = ?context.app_id, "sandbox socket");
        let _ = self.loop_handle.insert_source(source, move |stream, _, state| {
            let data = std::sync::Arc::new(crate::state::ClientState { sandboxed: true, ..Default::default() });
            if let Err(e) = state.display_handle.insert_client(stream, data) {
                tracing::warn!("sandboxed client: {e}");
            }
        });
    }
}
smithay::delegate_security_context!(Oxide);

// ---- touchpad pinch, swipe and hold gestures reach the programs (browsers, maps, image viewers zoom with them)
smithay::delegate_pointer_gestures!(Oxide);
