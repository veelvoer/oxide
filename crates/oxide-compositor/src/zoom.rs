//! Screen magnifier: a zoom factor per output, centred on the pointer. The math (focus point, view, clamping) is in
//! `oxide_config::zoom`; rendering is in `render.rs` (`build_elements` scales the whole element list).
use std::time::Duration;

use oxide_config::zoom;
use smithay::output::Output;

use crate::{
    anim::{progress, Tween},
    state::Oxide,
};

impl Oxide {
    /// The monitor the zoom keys act on: the one under the pointer (the magnifier follows it), else the focused one.
    fn zoom_monitor(&self) -> Option<usize> {
        let pos = self.pointer.current_location();
        self.monitors
            .iter()
            .position(|m| self.space.output_geometry(&m.output).is_some_and(|g| g.to_f64().contains(pos)))
            .or_else(|| (self.focused_mon < self.monitors.len()).then_some(self.focused_mon))
    }

    /// Where the zoom of monitor `mi` is going (the factor drawn now while it animates).
    fn zoom_target(&self, mi: usize) -> f64 {
        let m = &self.monitors[mi];
        m.zoom_anim.map_or(m.zoom, |t| t.to)
    }

    /// Zoom in (positive) or out (negative) by `steps` times `[accessibility] zoom_step`.
    pub fn zoom_steps(&mut self, steps: f64) {
        let Some(mi) = self.zoom_monitor() else { return };
        let to = zoom::stepped(self.zoom_target(mi), self.config.accessibility.zoom_step, steps);
        self.zoom_to(mi, to);
    }

    /// Turn the zoom off on every monitor.
    pub fn zoom_reset(&mut self) {
        for mi in 0..self.monitors.len() {
            self.zoom_to(mi, zoom::MIN);
        }
    }

    /// Move monitor `mi`'s zoom to `to`: animated like window moves, at once when animations are off.
    pub fn zoom_to(&mut self, mi: usize, to: f64) {
        let to = zoom::clamp(to);
        if mi >= self.monitors.len() || (self.zoom_target(mi) - to).abs() < 1e-9 {
            return;
        }
        let animate = self.config.animations.enabled && self.config.animations.windows.enabled;
        let now: Duration = self.clock.now().into();
        let m = &mut self.monitors[mi];
        if animate {
            m.zoom_anim = Some(Tween { from: m.zoom, to, start: now });
        } else {
            m.zoom = to;
            m.zoom_anim = None;
        }
        self.dirty = true;
        self.kick_animations();
        self.broadcast_state();
    }

    /// Advance the zoom animations to `now`. Returns whether one is still running.
    pub fn tick_zoom(&mut self, now: Duration) -> bool {
        let anims = &self.config.animations;
        let mut active = false;
        for m in &mut self.monitors {
            let Some(t) = m.zoom_anim else { continue };
            let (p, done) = progress(anims, &anims.windows, now.saturating_sub(t.start).as_secs_f64());
            if done {
                m.zoom = t.to;
                m.zoom_anim = None;
            } else {
                // (a spring may overshoot: never below 1x)
                m.zoom = zoom::clamp(t.from + (t.to - t.from) * p);
                active = true;
            }
        }
        active
    }

    pub fn zoom_animating(&self) -> bool {
        self.monitors.iter().any(|m| m.zoom_anim.is_some())
    }

    /// The factor drawn on `output` now (1.0 = off).
    pub fn zoom_of(&self, output: &Output) -> f64 {
        self.monitors.iter().find(|m| &m.output == output).map_or(zoom::MIN, |m| m.zoom)
    }

    /// For the IPC state: the zoom the focused output is set to.
    pub fn focused_zoom(&self) -> f64 {
        if self.focused_mon < self.monitors.len() { self.zoom_target(self.focused_mon) } else { zoom::MIN }
    }
}
