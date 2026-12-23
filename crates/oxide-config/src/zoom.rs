//! Screen magnifier math (full-screen zoom, GNOME's "proportional" tracking), kept free of the compositor so it is
//! unit tested.
//!
//! All points are in the output's own logical coordinates (0,0 = its top left corner). The picture is scaled by the
//! zoom factor around the focus point, which is the pointer clamped into the output: a point `q` of the desktop is
//! drawn at `f + (q - f) * zoom`. The pointer itself (`q = f`) therefore stays where it is on the screen and the part
//! of the desktop under it is what it points at, so input needs no conversion; moving the pointer to an edge pans the
//! view to that edge of the desktop.

/// Zoom off.
pub const MIN: f64 = 1.0;
/// The strongest magnification.
pub const MAX: f64 = 8.0;
/// Below this the zoom counts as off (the frame is drawn without the transform).
pub const OFF_EPS: f64 = 1e-3;

/// A zoom factor within 1 ..= 8 (NaN counts as off).
pub fn clamp(z: f64) -> f64 {
    if z.is_nan() { MIN } else { z.clamp(MIN, MAX) }
}

/// The zoom step from the config, kept sensible (0.1 ..= 4, default 0.5).
pub fn clamp_step(step: f64) -> f64 {
    if step.is_finite() && step > 0.0 { step.clamp(0.1, 4.0) } else { 0.5 }
}

/// The factor after `steps` steps in (positive) or out (negative) from `cur`; snaps to exactly 1.0 near it.
pub fn stepped(cur: f64, step: f64, steps: f64) -> f64 {
    let z = clamp(cur + clamp_step(step) * steps);
    if z - MIN < OFF_EPS { MIN } else { z }
}

/// Whether the zoom is on (a factor visibly above 1).
pub fn is_on(z: f64) -> bool {
    z > MIN + OFF_EPS
}

/// The focus point: the pointer clamped into an output of `size` (pointer and result in output coordinates).
pub fn focus(pointer: (f64, f64), size: (f64, f64)) -> (f64, f64) {
    let c = |v: f64, max: f64| if v.is_nan() { max / 2.0 } else { v.clamp(0.0, max.max(0.0)) };
    (c(pointer.0, size.0), c(pointer.1, size.1))
}

/// The part of the desktop that is shown, as (x, y, w, h) in output coordinates. Always inside the output.
pub fn view_rect(focus: (f64, f64), size: (f64, f64), zoom: f64) -> (f64, f64, f64, f64) {
    let z = clamp(zoom);
    let (w, h) = (size.0 / z, size.1 / z);
    // the focus keeps its relative place: (f - o) / w = f / W  ->  o = f * (1 - 1/z)
    let o = |f: f64, max: f64, len: f64| (f * (1.0 - 1.0 / z)).clamp(0.0, (max - len).max(0.0));
    (o(focus.0, size.0, w), o(focus.1, size.1, h), w, h)
}

/// Where a desktop point is drawn on the screen.
pub fn to_screen(p: (f64, f64), focus: (f64, f64), zoom: f64) -> (f64, f64) {
    let z = clamp(zoom);
    (focus.0 + (p.0 - focus.0) * z, focus.1 + (p.1 - focus.1) * z)
}

/// Which desktop point is drawn at a screen point (the inverse of [`to_screen`]).
pub fn to_desktop(s: (f64, f64), focus: (f64, f64), zoom: f64) -> (f64, f64) {
    let z = clamp(zoom);
    (focus.0 + (s.0 - focus.0) / z, focus.1 + (s.1 - focus.1) / z)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn clamps_and_steps() {
        assert_eq!(clamp(0.2), 1.0);
        assert_eq!(clamp(20.0), 8.0);
        assert_eq!(clamp(f64::NAN), 1.0);
        assert_eq!(stepped(1.0, 0.5, 1.0), 1.5);
        assert_eq!(stepped(1.5, 0.5, -1.0), 1.0);
        assert_eq!(stepped(1.0, 0.5, -1.0), 1.0);
        assert_eq!(stepped(7.8, 0.5, 1.0), 8.0);
        assert_eq!(stepped(1.0004, 0.5, 0.0), 1.0);
        // a broken step falls back to the default
        assert_eq!(stepped(1.0, -3.0, 1.0), 1.5);
        assert_eq!(clamp_step(f64::INFINITY), 0.5);
        assert!(!is_on(1.0) && is_on(1.5));
    }

    #[test]
    fn focus_is_clamped_into_the_output() {
        assert_eq!(focus((-20.0, 50.0), (1920.0, 1080.0)), (0.0, 50.0));
        assert_eq!(focus((3000.0, 2000.0), (1920.0, 1080.0)), (1920.0, 1080.0));
        assert_eq!(focus((f64::NAN, 10.0), (100.0, 100.0)), (50.0, 10.0));
    }

    #[test]
    fn the_pointer_stays_put_and_points_at_what_it_shows() {
        let size = (1920.0, 1080.0);
        for p in [(0.0, 0.0), (960.0, 540.0), (1919.0, 1079.0), (300.0, 900.0)] {
            for z in [1.0, 1.5, 2.0, 8.0] {
                let f = focus(p, size);
                assert!(close(to_screen(p, f, z), p));
                assert!(close(to_desktop(p, f, z), p));
                // round trip of any point
                let q = (123.0, 456.0);
                assert!(close(to_desktop(to_screen(q, f, z), f, z), q));
            }
        }
    }

    #[test]
    fn the_view_stays_inside_the_output_and_matches_the_transform() {
        let size = (1920.0, 1080.0);
        for p in [(0.0, 0.0), (960.0, 540.0), (1920.0, 1080.0), (100.0, 1000.0)] {
            for z in [1.0, 2.0, 3.5, 8.0] {
                let f = focus(p, size);
                let (x, y, w, h) = view_rect(f, size, z);
                assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 + 1e-9 && y + h <= size.1 + 1e-9);
                assert!((w - size.0 / z).abs() < 1e-9 && (h - size.1 / z).abs() < 1e-9);
                // the view's corners are drawn at the screen's corners
                assert!(close(to_screen((x, y), f, z), (0.0, 0.0)));
                assert!(close(to_screen((x + w, y + h), f, z), size));
            }
        }
        // pointer in the top left corner: the top left of the desktop; centered: the middle
        assert_eq!(view_rect((0.0, 0.0), size, 2.0), (0.0, 0.0, 960.0, 540.0));
        assert_eq!(view_rect((960.0, 540.0), size, 2.0), (480.0, 270.0, 960.0, 540.0));
        assert_eq!(view_rect((960.0, 540.0), size, 1.0), (0.0, 0.0, 1920.0, 1080.0));
    }
}
