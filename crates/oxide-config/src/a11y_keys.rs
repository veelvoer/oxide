//! Sticky, slow and bounce keys as a pure state machine (no compositor types, so it can be unit tested).
//!
//! The compositor feeds every physical key event in (`key`), and the slow-key timers it was asked to start when they
//! fire (`slow_due`). What comes out is the list of key events to pass on (in order) and timers to start. Key codes are
//! xkb key codes (evdev + 8). Time is in milliseconds from any fixed start.
//!
//! Order: bounce keys see the raw events, slow keys what bounce keys let through, sticky keys what slow keys accepted.
//!
//! Sticky keys keep a latched modifier *logically pressed*: its release is held back until the next ordinary key (or
//! click) is let go, so the keyboard state, the app and Oxide's own shortcuts all see an ordinary held modifier.

use std::collections::{HashMap, HashSet};

/// What to do after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    /// Pass this key event on (to the shortcuts and the focused app).
    Key { code: u32, pressed: bool },
    /// Call `slow_due(code, ..)` after this many ms.
    SlowTimer { code: u32, after_ms: u32 },
}

/// The settings the filters use (from `[accessibility]`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyFilterCfg {
    pub sticky: bool,
    pub slow_ms: u32,
    pub bounce_ms: u32,
}

impl From<&crate::AccessibilityCfg> for KeyFilterCfg {
    fn from(a: &crate::AccessibilityCfg) -> Self {
        Self { sticky: a.sticky_keys, slow_ms: a.slow_keys_ms, bounce_ms: a.bounce_keys_ms }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sticky {
    #[default]
    Off,
    /// On for the next key.
    Latched,
    /// On until the modifier is pressed again.
    Locked,
}

/// The four sticky modifiers, in the order `MOD_NAMES` lists them.
pub const MOD_NAMES: [&str; 4] = ["shift", "ctrl", "alt", "super"];

/// Which sticky modifier an xkb key code is (Shift, Ctrl, Alt, Super on both sides).
pub fn modifier_of(code: u32) -> Option<usize> {
    match code.checked_sub(8)? {
        42 | 54 => Some(0),
        29 | 97 => Some(1),
        56 | 100 => Some(2),
        125 | 126 => Some(3),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Mod {
    state: Sticky,
    /// The key code the app saw pressed (the one to release).
    code: u32,
    /// Physically held right now.
    held: bool,
}

#[derive(Debug, Default)]
pub struct KeyFilter {
    cfg: KeyFilterCfg,
    // bounce keys
    last_release: HashMap<u32, u64>,
    bounced: HashSet<u32>,
    // slow keys: key -> when it went down
    slow_pending: HashMap<u32, u64>,
    // sticky keys
    mods: [Mod; 4],
    /// A modifier pressed with nothing else since (a tap if it is let go now).
    tap: Option<u32>,
}

impl KeyFilter {
    pub fn new(cfg: KeyFilterCfg) -> Self {
        Self { cfg, ..Default::default() }
    }

    pub fn cfg(&self) -> KeyFilterCfg {
        self.cfg
    }

    /// New settings. Returns the releases of modifiers held by sticky keys if it was turned off.
    pub fn set_cfg(&mut self, cfg: KeyFilterCfg) -> Vec<Out> {
        let out = if self.cfg.sticky && !cfg.sticky { self.reset() } else { vec![] };
        if cfg.slow_ms == 0 {
            self.slow_pending.clear();
        }
        if cfg.bounce_ms == 0 {
            self.last_release.clear();
        }
        self.cfg = cfg;
        out
    }

    /// Forget everything; release the modifiers sticky keys keep down.
    pub fn reset(&mut self) -> Vec<Out> {
        let mut out = vec![];
        for m in &mut self.mods {
            if m.state != Sticky::Off {
                out.push(Out::Key { code: m.code, pressed: false });
            }
            *m = Mod::default();
        }
        self.tap = None;
        self.slow_pending.clear();
        self.bounced.clear();
        out
    }

    /// The sticky state of each modifier, in `MOD_NAMES` order.
    pub fn sticky_states(&self) -> [Sticky; 4] {
        self.mods.map(|m| m.state)
    }

    /// Names of the latched or locked modifiers (for the bar).
    pub fn sticky_names(&self) -> Vec<String> {
        self.names(|s| s != Sticky::Off)
    }

    /// Names of the locked modifiers.
    pub fn locked_names(&self) -> Vec<String> {
        self.names(|s| s == Sticky::Locked)
    }

    fn names(&self, f: impl Fn(Sticky) -> bool) -> Vec<String> {
        self.mods.iter().zip(MOD_NAMES).filter(|(m, _)| f(m.state)).map(|(_, n)| n.to_string()).collect()
    }

    /// A physical key event.
    pub fn key(&mut self, code: u32, pressed: bool, now: u64) -> Vec<Out> {
        // bounce keys: a key pressed again too soon after it was let go is ignored, and so is its release
        if self.cfg.bounce_ms > 0 {
            if pressed {
                if self.last_release.get(&code).is_some_and(|&t| now.saturating_sub(t) < self.cfg.bounce_ms as u64) {
                    self.bounced.insert(code);
                    return vec![];
                }
            } else if self.bounced.remove(&code) {
                return vec![];
            } else {
                self.last_release.insert(code, now);
            }
        }
        // slow keys: a press waits; let go before the time is up, it never happened
        if self.cfg.slow_ms > 0 {
            if pressed {
                self.slow_pending.insert(code, now);
                return vec![Out::SlowTimer { code, after_ms: self.cfg.slow_ms }];
            } else if self.slow_pending.remove(&code).is_some() {
                return vec![];
            }
        }
        self.sticky(code, pressed)
    }

    /// A slow-key timer fired: the key counts if it is still held.
    pub fn slow_due(&mut self, code: u32, now: u64) -> Vec<Out> {
        let Some(&t) = self.slow_pending.get(&code) else { return vec![] };
        let due = t + self.cfg.slow_ms as u64;
        if now + 1 < due {
            // early (or the key was pressed again meanwhile): wait the rest
            return vec![Out::SlowTimer { code, after_ms: (due - now) as u32 }];
        }
        self.slow_pending.remove(&code);
        self.sticky(code, true)
    }

    /// A mouse button: a click uses up latched modifiers (Shift-click, Super-drag) when the button is let go.
    pub fn button(&mut self, pressed: bool) -> Vec<Out> {
        if !self.cfg.sticky {
            return vec![];
        }
        if pressed {
            self.tap = None;
            return vec![];
        }
        self.release_latched()
    }

    fn release_latched(&mut self) -> Vec<Out> {
        let mut out = vec![];
        for m in &mut self.mods {
            if m.state == Sticky::Latched && !m.held {
                m.state = Sticky::Off;
                out.push(Out::Key { code: m.code, pressed: false });
            }
        }
        out
    }

    fn sticky(&mut self, code: u32, pressed: bool) -> Vec<Out> {
        let ev = Out::Key { code, pressed };
        if !self.cfg.sticky {
            return vec![ev];
        }
        let Some(i) = modifier_of(code) else {
            if pressed {
                self.tap = None;
                return vec![ev];
            }
            let mut out = vec![ev];
            out.extend(self.release_latched());
            return out;
        };
        let tapped = !pressed && self.tap == Some(code);
        if pressed {
            self.tap = Some(code);
        } else if tapped {
            self.tap = None;
        }
        let m = &mut self.mods[i];
        m.held = pressed;
        match (m.state, pressed) {
            (Sticky::Off, true) => {
                m.code = code;
                vec![ev]
            }
            // on its own: it stays on for the next key (the release is held back)
            (Sticky::Off, false) if tapped && m.code == code => {
                m.state = Sticky::Latched;
                vec![]
            }
            (Sticky::Off, false) => vec![ev],
            // already logically down
            (Sticky::Latched | Sticky::Locked, true) => vec![],
            (Sticky::Latched, false) if tapped => {
                m.state = Sticky::Locked;
                vec![]
            }
            // held while latched and used for a combination, or pressed a third time: off
            (Sticky::Latched | Sticky::Locked, false) => {
                m.state = Sticky::Off;
                vec![Out::Key { code: m.code, pressed: false }]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: u32 = 42 + 8;
    const SHIFT_R: u32 = 54 + 8;
    const CTRL: u32 = 29 + 8;
    const A: u32 = 30 + 8;
    const B: u32 = 48 + 8;

    fn k(code: u32, pressed: bool) -> Out {
        Out::Key { code, pressed }
    }

    fn sticky() -> KeyFilter {
        KeyFilter::new(KeyFilterCfg { sticky: true, ..Default::default() })
    }

    #[test]
    fn off_passes_everything() {
        let mut f = KeyFilter::new(KeyFilterCfg::default());
        assert_eq!(f.key(SHIFT, true, 0), vec![k(SHIFT, true)]);
        assert_eq!(f.key(SHIFT, false, 1), vec![k(SHIFT, false)]);
        assert_eq!(f.key(A, true, 2), vec![k(A, true)]);
        assert!(f.sticky_names().is_empty());
    }

    #[test]
    fn sticky_latch_applies_to_next_key_only() {
        let mut f = sticky();
        assert_eq!(f.key(SHIFT, true, 0), vec![k(SHIFT, true)]);
        assert_eq!(f.key(SHIFT, false, 50), vec![], "the release is held back");
        assert_eq!(f.sticky_names(), vec!["shift"]);
        assert!(f.locked_names().is_empty());
        // tapped Shift, then A = Shift+A, then Shift is let go
        assert_eq!(f.key(A, true, 100), vec![k(A, true)]);
        assert_eq!(f.key(A, false, 150), vec![k(A, false), k(SHIFT, false)]);
        assert!(f.sticky_names().is_empty());
        // the next key is plain
        assert_eq!(f.key(B, true, 200), vec![k(B, true)]);
        assert_eq!(f.key(B, false, 250), vec![k(B, false)]);
    }

    #[test]
    fn sticky_two_modifiers_combine() {
        let mut f = sticky();
        f.key(CTRL, true, 0);
        f.key(CTRL, false, 10);
        f.key(SHIFT, true, 20);
        f.key(SHIFT, false, 30);
        assert_eq!(f.sticky_names(), vec!["shift", "ctrl"]);
        let out = f.key(A, false, 50);
        assert_eq!(out.len(), 3);
        assert!(out.contains(&k(CTRL, false)) && out.contains(&k(SHIFT, false)));
    }

    #[test]
    fn sticky_lock_and_unlock() {
        let mut f = sticky();
        f.key(SHIFT, true, 0);
        f.key(SHIFT, false, 10);
        // second tap: locked, nothing reaches the app (Shift is still down there)
        assert_eq!(f.key(SHIFT, true, 20), vec![]);
        assert_eq!(f.key(SHIFT, false, 30), vec![]);
        assert_eq!(f.locked_names(), vec!["shift"]);
        // stays on over several keys
        f.key(A, true, 40);
        assert_eq!(f.key(A, false, 50), vec![k(A, false)]);
        f.key(B, true, 60);
        assert_eq!(f.key(B, false, 70), vec![k(B, false)]);
        assert_eq!(f.sticky_names(), vec!["shift"]);
        // third press: off
        assert_eq!(f.key(SHIFT, true, 80), vec![]);
        assert_eq!(f.key(SHIFT, false, 90), vec![k(SHIFT, false)]);
        assert!(f.sticky_names().is_empty());
    }

    #[test]
    fn sticky_releases_the_key_the_app_saw() {
        let mut f = sticky();
        f.key(SHIFT, true, 0);
        f.key(SHIFT, false, 10);
        f.key(SHIFT_R, true, 20);
        f.key(SHIFT_R, false, 30);
        f.key(SHIFT_R, true, 40);
        assert_eq!(f.key(SHIFT_R, false, 50), vec![k(SHIFT, false)]);
    }

    #[test]
    fn held_modifier_works_as_usual() {
        let mut f = sticky();
        assert_eq!(f.key(SHIFT, true, 0), vec![k(SHIFT, true)]);
        assert_eq!(f.key(A, true, 10), vec![k(A, true)]);
        assert_eq!(f.key(A, false, 20), vec![k(A, false)]);
        assert_eq!(f.key(SHIFT, false, 30), vec![k(SHIFT, false)], "used in a combination: not latched");
        assert!(f.sticky_names().is_empty());
    }

    #[test]
    fn click_uses_up_a_latch_and_turning_off_releases() {
        let mut f = sticky();
        f.key(SHIFT, true, 0);
        f.key(SHIFT, false, 10);
        assert_eq!(f.button(true), vec![]);
        assert_eq!(f.button(false), vec![k(SHIFT, false)]);
        f.key(CTRL, true, 20);
        f.key(CTRL, false, 30);
        assert_eq!(f.set_cfg(KeyFilterCfg::default()), vec![k(CTRL, false)]);
        assert!(f.sticky_names().is_empty());
    }

    #[test]
    fn slow_keys_accept_and_reject() {
        let mut f = KeyFilter::new(KeyFilterCfg { slow_ms: 300, ..Default::default() });
        // held long enough: counts when the timer fires
        assert_eq!(f.key(A, true, 1000), vec![Out::SlowTimer { code: A, after_ms: 300 }]);
        assert_eq!(f.slow_due(A, 1300), vec![k(A, true)]);
        assert_eq!(f.key(A, false, 1500), vec![k(A, false)]);
        // let go too early: dropped, and the late timer does nothing
        f.key(B, true, 2000);
        assert_eq!(f.key(B, false, 2299), vec![]);
        assert_eq!(f.slow_due(B, 2300), vec![]);
        // a timer that fires early waits the rest
        f.key(A, true, 3000);
        assert_eq!(f.slow_due(A, 3100), vec![Out::SlowTimer { code: A, after_ms: 200 }]);
        assert_eq!(f.slow_due(A, 3300), vec![k(A, true)]);
    }

    #[test]
    fn bounce_keys_reject_quick_repeats() {
        let mut f = KeyFilter::new(KeyFilterCfg { bounce_ms: 300, ..Default::default() });
        assert_eq!(f.key(A, true, 0), vec![k(A, true)]);
        assert_eq!(f.key(A, false, 50), vec![k(A, false)]);
        // the same key again within 300 ms: ignored, with its release
        assert_eq!(f.key(A, true, 200), vec![]);
        assert_eq!(f.key(A, false, 220), vec![]);
        // another key is not affected
        assert_eq!(f.key(B, true, 230), vec![k(B, true)]);
        // later is fine
        assert_eq!(f.key(A, true, 400), vec![k(A, true)]);
    }

    #[test]
    fn filters_combine() {
        let mut f = KeyFilter::new(KeyFilterCfg { sticky: true, slow_ms: 100, bounce_ms: 0 });
        f.key(SHIFT, true, 0);
        assert_eq!(f.slow_due(SHIFT, 100), vec![k(SHIFT, true)]);
        assert_eq!(f.key(SHIFT, false, 150), vec![]);
        f.key(A, true, 200);
        assert_eq!(f.slow_due(A, 300), vec![k(A, true)]);
        assert_eq!(f.key(A, false, 350), vec![k(A, false), k(SHIFT, false)]);
    }

    #[test]
    fn modifiers_are_classified() {
        assert_eq!(modifier_of(SHIFT), Some(0));
        assert_eq!(modifier_of(CTRL), Some(1));
        assert_eq!(modifier_of(125 + 8), Some(3));
        assert_eq!(modifier_of(A), None);
        assert_eq!(modifier_of(3), None);
    }
}
