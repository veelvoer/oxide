//! Which connected screens are on, mirror another one or are off, for both backends, and trying new display settings with
//! an automatic way back. The decisions themselves are in `oxide_config::displays`.
use std::{cell::RefCell, time::Duration};

use oxide_config::{
    displays::{roles, turns_off_last, DisplayMode, Role},
    Monitor,
};
use oxide_ipc::DisplayInfo;
use smithay::{
    output::Output,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::backend::GlobalId,
    },
};
use tracing::info;

use crate::state::Oxide;

/// The wl_output global of an output while it is part of the desktop.
struct OutputGlobal(RefCell<Option<GlobalId>>);

/// Display settings being tried: they go back to `before` unless they are confirmed in time.
pub struct DisplayTest {
    before: Vec<Monitor>,
    serial: u64,
}

pub fn wire_mode(m: smithay::output::Mode, preferred: bool) -> DisplayMode {
    DisplayMode { width: m.size.w, height: m.size.h, refresh: m.refresh as f64 / 1000.0, preferred }
}

impl Oxide {
    /// Make an output part of the desktop: clients see it and it shows a workspace.
    pub fn enable_output(&mut self, output: &Output) {
        let global = output.create_global::<Oxide>(&self.display_handle);
        output.user_data().insert_if_missing(|| OutputGlobal(RefCell::new(None)));
        if let Some(g) = output.user_data().get::<OutputGlobal>() {
            g.0.replace(Some(global));
        }
        self.add_monitor(output.clone(), (0, 0));
    }

    /// Take away the global made by `enable_output`.
    pub fn drop_output_global(&mut self, output: &Output) {
        if let Some(g) = output.user_data().get::<OutputGlobal>().and_then(|g| g.0.take()) {
            self.display_handle.remove_global::<Oxide>(g);
        }
    }

    /// The desktop output with this name.
    pub fn monitor_output(&self, name: &str) -> Option<Output> {
        self.monitors.iter().find(|m| m.output.name() == name).map(|m| m.output.clone())
    }

    /// Bring the screens in line with the config: on, off or mirroring, and their modes.
    pub fn sync_outputs(&mut self) {
        let before: Vec<Output> = self.monitors.iter().map(|m| m.output.clone()).collect();
        self.drm_sync();
        self.winit_sync();
        let after = self.monitors.iter().map(|m| &m.output);
        if before.iter().ne(after) {
            self.apply_monitors();
            self.arrange();
            // the window with the keyboard was on a screen that is gone: typing must not go on in it unseen
            let unseen = self.focus.as_ref().and_then(|w| self.win_idx(w)).is_some_and(|i| self.shown_on(self.wins[i].ws).is_none());
            if unseen {
                self.refocus();
            }
            // the pointer was on a screen that is gone
            let p = self.pointer.current_location();
            if self.space.output_under(p).next().is_none() {
                if let Some(g) = self.monitors.get(self.focused_mon).and_then(|m| self.space.output_geometry(&m.output)) {
                    self.pointer.set_location((g.loc.x as f64 + g.size.w as f64 / 2.0, g.loc.y as f64 + g.size.h as f64 / 2.0).into());
                }
            }
        }
    }

    /// The nested test window's outputs: always connected, one fixed mode each.
    fn winit_sync(&mut self) {
        if self.winit_outputs.is_empty() {
            return;
        }
        let names = self.connected_names();
        let new = roles(&names, &self.config.monitors);
        // the ones that come on first, so there is never no output at all
        for on in [true, false] {
            for (i, role) in new.iter().enumerate() {
                let output = self.winit_outputs[i].0.clone();
                let is_on = self.monitors.iter().any(|m| m.output == output);
                match (on, *role == Role::On) {
                    (true, true) if !is_on => self.enable_output(&output),
                    (false, false) if is_on => self.remove_monitor(&output),
                    _ => {}
                }
            }
        }
        for (o, role) in self.winit_outputs.iter_mut().zip(new) {
            o.1 = role;
        }
    }

    /// Names of every connected screen, the ones that are off too.
    pub fn connected_names(&self) -> Vec<String> {
        match &self.drm {
            Some(d) => d.connected_names(),
            None => self.winit_outputs.iter().map(|o| o.0.name()).collect(),
        }
    }

    /// Every connected screen, for IPC.
    pub fn displays_info(&self) -> Vec<DisplayInfo> {
        let mut list = match &self.drm {
            Some(d) => d.displays_info(),
            None => self
                .winit_outputs
                .iter()
                .map(|(o, role)| DisplayInfo {
                    name: o.name(),
                    make: o.physical_properties().make,
                    model: o.physical_properties().model,
                    current: o.current_mode().filter(|_| *role != Role::Off).map(|m| wire_mode(m, true)),
                    enabled: *role != Role::Off,
                    mirror_of: if let Role::Mirror(s) = role { Some(s.clone()) } else { None },
                    ..Default::default()
                })
                .collect(),
        };
        for i in &mut list {
            if let Some((g, o)) = self.monitor_output(&i.name).and_then(|o| Some((self.space.output_geometry(&o)?, o))) {
                (i.x, i.y, i.scale) = (g.loc.x, g.loc.y, o.current_scale().fractional_scale());
            }
        }
        list
    }

    /// An error when `new` would turn off the last screen that is on.
    pub fn check_displays(&self, new: &[Monitor]) -> Result<(), String> {
        if turns_off_last(&self.connected_names(), &self.user_config.monitors, new) {
            return Err("this would turn off the last screen that is on".into());
        }
        Ok(())
    }

    /// Use other display settings for `seconds`, then go back unless `keep_displays` was called.
    pub fn test_displays(&mut self, monitors: Vec<Monitor>, seconds: u32) -> Result<(), String> {
        self.check_displays(&monitors)?;
        // trying something else while a test runs: the way back stays the confirmed settings
        let before = self.display_test.take().map_or_else(|| self.user_config.monitors.clone(), |t| t.before);
        self.display_tests += 1;
        let serial = self.display_tests;
        let mut c = self.user_config.clone();
        c.monitors = monitors;
        self.apply_config(c);
        self.display_test = Some(DisplayTest { before, serial });
        let after = Duration::from_secs(seconds.clamp(5, 120) as u64);
        let _ = self.loop_handle.insert_source(Timer::from_duration(after), move |_, _, state| {
            if state.display_test.as_ref().is_some_and(|t| t.serial == serial) {
                info!("new display settings were not confirmed, going back");
                state.revert_displays();
            }
            TimeoutAction::Drop
        });
        Ok(())
    }

    /// Confirm the settings being tried (whoever asked for them saves them).
    pub fn keep_displays(&mut self) -> Result<(), String> {
        self.display_test.take().map(|_| ()).ok_or_else(|| "no display settings are being tried (the time ran out)".into())
    }

    /// Back to the settings before the test; nothing when none runs.
    pub fn revert_displays(&mut self) {
        if let Some(t) = self.display_test.take() {
            let mut c = self.user_config.clone();
            c.monitors = t.before;
            self.apply_config(c);
        }
    }

    /// The display settings that may be written to disk: not the ones that are only being tried.
    pub fn confirmed_monitors(&self) -> Vec<Monitor> {
        self.display_test.as_ref().map_or(&self.user_config.monitors, |t| &t.before).clone()
    }
}
