//! The smaller Wayland protocols that make real programs work: keyboard shortcuts inhibit (virtual machines, remote desktop,
//! games get every key), single pixel buffers, content type hints, system bell, xdg-foreign (portals and dialogs of other
//! processes). Each is a few lines here; smithay does the protocol.
use smithay::{
    delegate_content_type, delegate_keyboard_shortcuts_inhibit, delegate_single_pixel_buffer, delegate_xdg_foreign, delegate_xdg_system_bell,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::{
        keyboard_shortcuts_inhibit::{KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor, KeyboardShortcutsInhibitorSeat},
        xdg_foreign::{XdgForeignHandler, XdgForeignState},
        xdg_system_bell::XdgSystemBellHandler,
    },
};

use crate::state::Oxide;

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
