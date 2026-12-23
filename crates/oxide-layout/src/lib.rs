//! Pure tiling geometry: no Wayland dependencies, fully unit-testable.
use oxide_config::{Dir, LayoutKind};

pub mod tabs;
pub use tabs::{TabGroup, TabGroups};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x as f64 && py >= self.y as f64 && px < self.right() as f64 && py < self.bottom() as f64
    }
}

/// Dwindle: every window takes `ratio` of the longer side of the remaining area.
pub fn dwindle(area: Rect, n: usize, ratio: f32) -> Vec<Rect> {
    let ratio = ratio.clamp(0.1, 0.9);
    let mut out = Vec::with_capacity(n);
    let mut rest = area;
    for i in 0..n {
        if i == n - 1 {
            out.push(rest);
            break;
        }
        if rest.w >= rest.h {
            let w = (rest.w as f32 * ratio) as i32;
            out.push(Rect::new(rest.x, rest.y, w, rest.h));
            rest = Rect::new(rest.x + w, rest.y, rest.w - w, rest.h);
        } else {
            let h = (rest.h as f32 * ratio) as i32;
            out.push(Rect::new(rest.x, rest.y, rest.w, h));
            rest = Rect::new(rest.x, rest.y + h, rest.w, rest.h - h);
        }
    }
    out
}

/// Master/stack: window 0 is master on the left, the rest stack on the right.
pub fn master(area: Rect, n: usize, factor: f32) -> Vec<Rect> {
    match n {
        0 => vec![],
        1 => vec![area],
        _ => {
            let mw = (area.w as f32 * factor.clamp(0.1, 0.9)) as i32;
            let mut out = vec![Rect::new(area.x, area.y, mw, area.h)];
            let stack = n - 1;
            let sh = area.h / stack as i32;
            for i in 0..stack {
                let y = area.y + sh * i as i32;
                let h = if i == stack - 1 { area.bottom() - y } else { sh };
                out.push(Rect::new(area.x + mw, y, area.w - mw, h));
            }
            out
        }
    }
}

/// Scrolling: every window is a column of `frac` of the area's width (and its whole height) side by side on an endless strip.
/// While the columns fit, they sit in a row from the left edge; when there are more, the strip slides so the column of
/// `focus` is in the middle (the strip never leaves empty room at its ends). Columns off the area are placed off the area.
pub fn scrolling(area: Rect, n: usize, frac: f32, focus: usize) -> Vec<Rect> {
    if n == 0 {
        return vec![];
    }
    let colw = ((area.w as f32 * frac.clamp(0.25, 1.0)) as i32).max(1);
    let total = colw * n as i32;
    let offset = if total <= area.w {
        0
    } else {
        // the focused column in the middle, but the strip's ends stay at the edges of the area
        let want = focus.min(n - 1) as i32 * colw - (area.w - colw) / 2;
        want.clamp(0, total - area.w)
    };
    (0..n).map(|i| Rect::new(area.x + i as i32 * colw - offset, area.y, colw, area.h)).collect()
}

pub fn compute(kind: LayoutKind, area: Rect, n: usize, split_ratio: f32, master_factor: f32) -> Vec<Rect> {
    if n == 0 {
        return vec![];
    }
    match kind {
        LayoutKind::Dwindle => dwindle(area, n, split_ratio),
        LayoutKind::Master => master(area, n, master_factor),
        // (the focused window decides where the strip sits: see `scrolling`, which the compositor calls itself)
        LayoutKind::Scrolling => scrolling(area, n, master_factor, 0),
    }
}

/// Inset tiles: `gaps_out` against the area edge, `gaps_in` between tiles.
/// Like `compute`, but window `hot` (one that needs attention: a failed build, a call) gets `weight` of the space it
/// shares, so it grows without you resizing anything. Every window still gets some room.
pub fn compute_weighted(kind: LayoutKind, area: Rect, n: usize, split_ratio: f32, master_factor: f32, hot: Option<usize>, weight: f32) -> Vec<Rect> {
    let Some(h) = hot.filter(|&h| h < n && n > 1) else { return compute(kind, area, n, split_ratio, master_factor) };
    let weight = weight.clamp(0.5, 0.85);
    match kind {
        LayoutKind::Scrolling => compute(kind, area, n, split_ratio, master_factor),
        LayoutKind::Dwindle => {
            let mut out = Vec::with_capacity(n);
            let mut rest = area;
            for i in 0..n {
                if i == n - 1 {
                    out.push(rest);
                    break;
                }
                // the split that separates the hot window from the others leans its way
                let ratio = if i == h { weight } else if i < h { 1.0 - weight } else { split_ratio.clamp(0.1, 0.9) };
                if rest.w >= rest.h {
                    let w = (rest.w as f32 * ratio) as i32;
                    out.push(Rect::new(rest.x, rest.y, w, rest.h));
                    rest = Rect::new(rest.x + w, rest.y, rest.w - w, rest.h);
                } else {
                    let hh = (rest.h as f32 * ratio) as i32;
                    out.push(Rect::new(rest.x, rest.y, rest.w, hh));
                    rest = Rect::new(rest.x, rest.y + hh, rest.w, rest.h - hh);
                }
            }
            out
        }
        LayoutKind::Master => {
            if h == 0 {
                return master(area, n, weight);
            }
            let mw = (area.w as f32 * (1.0 - weight)) as i32;
            let mut out = vec![Rect::new(area.x, area.y, mw, area.h)];
            let stack = n - 1;
            // the hot one takes `weight` of the stack height, the others share the rest
            let hot_h = if stack == 1 { area.h } else { (area.h as f32 * weight) as i32 };
            let other_h = if stack > 1 { (area.h - hot_h) / (stack as i32 - 1) } else { 0 };
            let mut y = area.y;
            for i in 1..n {
                let hh = if i == n - 1 { area.bottom() - y } else if i == h { hot_h } else { other_h };
                out.push(Rect::new(area.x + mw, y, area.w - mw, hh));
                y += hh;
            }
            out
        }
    }
}

pub fn apply_gaps(rects: &[Rect], area: Rect, gaps_in: i32, gaps_out: i32) -> Vec<Rect> {
    let half = gaps_in / 2;
    rects
        .iter()
        .map(|r| {
            let l = if r.x == area.x { gaps_out } else { half };
            let t = if r.y == area.y { gaps_out } else { half };
            let rr = if r.right() == area.right() { gaps_out } else { half };
            let b = if r.bottom() == area.bottom() { gaps_out } else { half };
            Rect::new(r.x + l, r.y + t, (r.w - l - rr).max(1), (r.h - t - b).max(1))
        })
        .collect()
}

/// Nearest tile in direction `dir` from tile `cur`.
pub fn neighbor(rects: &[Rect], cur: usize, dir: Dir) -> Option<usize> {
    let (cx, cy) = rects.get(cur)?.center();
    rects
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != cur)
        .filter_map(|(i, r)| {
            let (x, y) = r.center();
            let (along, across) = match dir {
                Dir::Left => (cx - x, (cy - y).abs()),
                Dir::Right => (x - cx, (cy - y).abs()),
                Dir::Up => (cy - y, (cx - x).abs()),
                Dir::Down => (y - cy, (cx - x).abs()),
            };
            (along > 0).then_some((i, along + across * 2))
        })
        .min_by_key(|(_, score)| *score)
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Rect = Rect { x: 0, y: 0, w: 1000, h: 600 };

    fn area_sum(r: &[Rect]) -> i64 {
        r.iter().map(|r| r.w as i64 * r.h as i64).sum()
    }

    #[test]
    fn dwindle_covers_area() {
        for n in 1..8 {
            let r = dwindle(A, n, 0.5);
            assert_eq!(r.len(), n);
            assert_eq!(area_sum(&r), 600_000, "n={n}");
        }
    }
    #[test]
    fn master_covers_area() {
        for n in 1..8 {
            assert_eq!(area_sum(&master(A, n, 0.55)), 600_000, "n={n}");
        }
    }
    #[test]
    fn gaps_shrink() {
        let r = apply_gaps(&[A], A, 5, 10);
        assert_eq!(r[0], Rect::new(10, 10, 980, 580));
    }
    #[test]
    fn weighted_grows_the_hot_window_and_covers_the_area() {
        let a = Rect::new(0, 0, 1000, 600);
        for kind in [LayoutKind::Dwindle, LayoutKind::Master] {
            for n in 2..5 {
                for hot in 0..n {
                    let r = compute_weighted(kind, a, n, 0.5, 0.55, Some(hot), 0.6);
                    assert_eq!(r.len(), n);
                    assert_eq!(area_sum(&r), 600_000, "{kind:?} n={n} hot={hot}");
                    let plain = compute(kind, a, n, 0.5, 0.55);
                    let (rh, ph) = (r[hot].w as i64 * r[hot].h as i64, plain[hot].w as i64 * plain[hot].h as i64);
                    assert!(rh >= ph, "{kind:?} n={n} hot={hot}: {rh} < {ph}");
                }
            }
        }
    }

    #[test]
    fn nav() {
        let r = master(A, 3, 0.5);
        assert_eq!(neighbor(&r, 0, Dir::Right), Some(1));
        assert_eq!(neighbor(&r, 1, Dir::Down), Some(2));
        assert_eq!(neighbor(&r, 2, Dir::Left), Some(0));
        assert_eq!(neighbor(&r, 0, Dir::Left), None);
    }
}

#[cfg(test)]
mod scrolling_tests {
    use super::*;

    #[test]
    fn few_columns_sit_in_a_row_many_slide_with_the_focus() {
        let area = Rect::new(0, 0, 1000, 500);
        let r = scrolling(area, 2, 0.5, 0);
        assert_eq!((r[0].x, r[1].x, r[0].w), (0, 500, 500));
        let r = scrolling(area, 5, 0.5, 2);
        // the third column is in the middle of the area
        assert_eq!(r[2].x, 250);
        // the strip never leaves a gap at its ends
        let first = scrolling(area, 5, 0.5, 0);
        assert_eq!(first[0].x, 0);
        let last = scrolling(area, 5, 0.5, 4);
        assert_eq!(last[4].x + last[4].w, 1000);
    }
}
