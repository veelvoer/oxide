//! What a session has to undo when it ends: the screen stream it runs and the mouse buttons it holds down.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

/// The screen stream of one session. Every stream gets a flag of its own: with one flag for all, a stop and a start right
/// after each other (entering full screen) are over before the old capture thread looks at it, and it goes on next to the
/// new one.
#[derive(Default)]
pub struct StreamSwitch(Option<Arc<AtomicBool>>);

impl StreamSwitch {
    /// End the stream that runs (if any); the flag for a new one, true until it has to stop.
    pub fn start(&mut self) -> Arc<AtomicBool> {
        self.stop();
        let on = Arc::new(AtomicBool::new(true));
        self.0 = Some(on.clone());
        on
    }

    pub fn stop(&mut self) {
        if let Some(on) = self.0.take() {
            on.store(false, Ordering::SeqCst);
        }
    }
}

impl Drop for StreamSwitch {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The mouse buttons a session holds down, so that a link that drops during a drag does not leave them down on the PC.
/// (Keys are always sent as a whole press, so there are none to release.)
#[derive(Default)]
pub struct HeldButtons(Vec<String>);

impl HeldButtons {
    pub fn note(&mut self, button: &str, pressed: bool) {
        self.0.retain(|b| b != button);
        if pressed {
            self.0.push(button.to_string());
        }
    }

    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }

    /// The buttons to release now; none is held after this.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_stream_does_not_wake_the_old_one() {
        let mut s = StreamSwitch::default();
        let first = s.start();
        // stop and start before the first stream looked at its flag
        s.stop();
        let second = s.start();
        assert!(!first.load(Ordering::SeqCst) && second.load(Ordering::SeqCst));
        // a start without a stop replaces it too
        let third = s.start();
        assert!(!second.load(Ordering::SeqCst) && third.load(Ordering::SeqCst));
        // the first one ends by itself later: the others do not notice
        first.store(false, Ordering::SeqCst);
        assert!(third.load(Ordering::SeqCst));
        drop(s);
        assert!(!third.load(Ordering::SeqCst));
    }

    #[test]
    fn held_buttons() {
        let mut h = HeldButtons::default();
        h.note("left", true);
        h.note("left", true);
        h.note("right", true);
        h.note("right", false);
        assert!(h.any());
        assert_eq!(h.take(), vec!["left".to_string()]);
        assert!(!h.any());
    }
}
