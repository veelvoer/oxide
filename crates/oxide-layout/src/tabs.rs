//! Tabbed window groups (like Hyprland groups, i3 / GlazeWM tabs, AeroSpace accordion): several windows share one
//! tile, only the active member is shown and a strip of tabs above the tile shows how many there are.
//!
//! This is only the bookkeeping, by window uid, so it can be tested without a compositor: who belongs to which group,
//! which member is active, and what happens when one is closed, leaves, or moves to another workspace. The compositor
//! asks [`TabGroups::hidden`] to know which windows it leaves unmapped, and [`split_tab_bar`] for the tab strip's place.
use crate::Rect;

/// Height of the tab strip above a group's tile (logical px).
pub const TAB_BAR_H: i32 = 26;
/// Space between the tab strip and the window under it.
pub const TAB_BAR_GAP: i32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabGroup {
    /// Lasts as long as the group does.
    pub id: u32,
    /// Window uids, in tab order (left to right).
    pub members: Vec<u64>,
    /// Index into `members` of the window that is shown.
    pub active: usize,
    /// The workspace the group lives on (a member that turns up on another one has left).
    pub ws: u32,
}

impl TabGroup {
    pub fn active_uid(&self) -> u64 {
        self.members[self.active.min(self.members.len() - 1)]
    }
}

#[derive(Debug, Clone, Default)]
pub struct TabGroups {
    pub groups: Vec<TabGroup>,
    next_id: u32,
}

impl TabGroups {
    pub fn new() -> Self {
        Self::default()
    }

    /// The group `uid` is in.
    pub fn group_of(&self, uid: u64) -> Option<&TabGroup> {
        self.groups.iter().find(|g| g.members.contains(&uid))
    }

    fn index_of(&self, uid: u64) -> Option<usize> {
        self.groups.iter().position(|g| g.members.contains(&uid))
    }

    /// A member of a group that is not the active one: it is not shown (not mapped, takes no tile).
    pub fn hidden(&self, uid: u64) -> bool {
        self.group_of(uid).is_some_and(|g| g.active_uid() != uid)
    }

    /// The active member of a group (shown, with the tab strip above it).
    pub fn is_active_member(&self, uid: u64) -> bool {
        self.group_of(uid).is_some_and(|g| g.active_uid() == uid)
    }

    /// Make `uid` a group of its own (on workspace `ws`); a window already in a group: the group is dissolved instead.
    /// Returns the new group's id (None when a group was dissolved).
    pub fn toggle(&mut self, uid: u64, ws: u32) -> Option<u32> {
        if let Some(gi) = self.index_of(uid) {
            self.groups.remove(gi);
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.groups.push(TabGroup { id, members: vec![uid], active: 0, ws });
        Some(id)
    }

    /// `joiner` joins the group of `into` (which becomes a group first if it is not one), as the tab after the active one.
    /// The joiner leaves the group it was in. The active member stays the same. False when there is nothing to do.
    pub fn join(&mut self, into: u64, joiner: u64, ws: u32) -> bool {
        if into == joiner || self.group_of(into).is_some_and(|g| g.members.contains(&joiner)) {
            return false;
        }
        self.remove(joiner);
        if self.index_of(into).is_none() {
            self.toggle(into, ws);
        }
        let gi = self.index_of(into).unwrap();
        let g = &mut self.groups[gi];
        let at = g.active + 1;
        g.members.insert(at.min(g.members.len()), joiner);
        true
    }

    /// Take `uid` out of its group (closed, or left with LeaveGroup). When it was the active member, its neighbour
    /// becomes active (the next tab, or the previous one when it was the last); that neighbour is returned. An empty
    /// group goes away. A group of one stays (one tab) until it is toggled off.
    pub fn remove(&mut self, uid: u64) -> Option<u64> {
        let gi = self.index_of(uid)?;
        let g = &mut self.groups[gi];
        let pos = g.members.iter().position(|&m| m == uid)?;
        let was_active = g.active == pos;
        g.members.remove(pos);
        if g.members.is_empty() {
            self.groups.remove(gi);
            return None;
        }
        if pos < g.active || g.active >= g.members.len() {
            g.active = g.active.saturating_sub(1).min(g.members.len() - 1);
        }
        was_active.then(|| g.active_uid())
    }

    /// Show the next (`d` > 0) or previous tab of the group `uid` is in, wrapping around. Returns the member now active.
    pub fn cycle(&mut self, uid: u64, d: i32) -> Option<u64> {
        let gi = self.index_of(uid)?;
        let g = &mut self.groups[gi];
        let n = g.members.len() as i32;
        g.active = (g.active as i32 + d.signum()).rem_euclid(n) as usize;
        Some(g.active_uid())
    }

    /// Make `uid` the shown member of its group (it got the focus some other way: Alt+Tab, a click in a task bar).
    /// True when that changed anything.
    pub fn activate(&mut self, uid: u64) -> bool {
        let Some(gi) = self.index_of(uid) else { return false };
        let g = &mut self.groups[gi];
        let pos = g.members.iter().position(|&m| m == uid).unwrap();
        let changed = g.active != pos;
        g.active = pos;
        changed
    }

    /// Bring the groups in line with the windows: `ws_of(uid)` is a window's workspace, None when it is gone. Gone
    /// members are removed (the neighbour of a closed active member becomes active). When every member moved to the
    /// same other workspace the group went along (show desktop, a workspace moved); a member alone on another
    /// workspace has left the group. True when anything changed.
    pub fn sync(&mut self, ws_of: impl Fn(u64) -> Option<u32>) -> bool {
        let mut changed = false;
        let gone: Vec<u64> = self.groups.iter().flat_map(|g| g.members.iter().copied()).filter(|&u| ws_of(u).is_none()).collect();
        for u in gone {
            self.remove(u);
            changed = true;
        }
        let mut leave = vec![];
        for g in &mut self.groups {
            let wss: Vec<u32> = g.members.iter().filter_map(|&u| ws_of(u)).collect();
            if let Some(&first) = wss.first() {
                if first != g.ws && wss.iter().all(|&w| w == first) {
                    g.ws = first;
                    changed = true;
                }
            }
            leave.extend(g.members.iter().copied().filter(|&u| ws_of(u) != Some(g.ws)));
        }
        for u in leave {
            self.remove(u);
            changed = true;
        }
        changed
    }
}

/// Where a group's tab strip goes in its tile, and what is left for the window: the strip on top, then a small gap.
/// A tile too short for both keeps the whole tile for the window (and the strip overlaps its top).
pub fn split_tab_bar(tile: Rect) -> (Rect, Rect) {
    let bar = Rect::new(tile.x, tile.y, tile.w, TAB_BAR_H);
    let take = TAB_BAR_H + TAB_BAR_GAP;
    if tile.h <= take * 2 {
        return (bar, tile);
    }
    (bar, Rect::new(tile.x, tile.y + take, tile.w, tile.h - take))
}

/// The tab strip of a window drawn at `win` (its strip sits just above it), split into `n` tabs side by side with
/// `gap` px between them. Rounded to whole pixels; the last tab takes the remainder so the strip is filled exactly.
pub fn tab_rects(win: Rect, n: usize, gap: i32) -> Vec<Rect> {
    if n == 0 {
        return vec![];
    }
    let y = win.y - TAB_BAR_GAP - TAB_BAR_H;
    let n_i = n as i32;
    let w = ((win.w - gap * (n_i - 1)) / n_i).max(1);
    (0..n_i)
        .map(|k| {
            let x = win.x + k * (w + gap);
            let ww = if k == n_i - 1 { (win.x + win.w - x).max(1) } else { w };
            Rect::new(x, y, ww, TAB_BAR_H)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(t: &TabGroups, uid: u64) -> TabGroup {
        t.group_of(uid).cloned().unwrap()
    }

    #[test]
    fn toggle_makes_and_dissolves_a_group() {
        let mut t = TabGroups::new();
        let id = t.toggle(1, 1).unwrap();
        assert_eq!(group(&t, 1), TabGroup { id, members: vec![1], active: 0, ws: 1 });
        assert!(!t.hidden(1));
        assert!(t.is_active_member(1));
        assert_eq!(t.toggle(1, 1), None);
        assert!(t.groups.is_empty());
        // ids are not reused
        assert_ne!(t.toggle(1, 1), Some(id));
    }

    #[test]
    fn n_windows_in_a_group_take_one_tile_and_only_the_active_one_is_shown() {
        let mut t = TabGroups::new();
        assert!(t.join(1, 2, 1));
        assert!(t.join(1, 3, 1));
        let g = group(&t, 1);
        // the joiners go after the active tab, in the order they came (each after the active one: 1, 3, 2)
        assert_eq!(g.members, vec![1, 3, 2]);
        assert_eq!(g.active_uid(), 1);
        let shown: Vec<u64> = [1, 2, 3, 4].into_iter().filter(|&u| !t.hidden(u)).collect();
        // 4 is in no group: it has its own tile; 1 holds the group's tile
        assert_eq!(shown, vec![1, 4]);
        // the layout gets one tile per shown window: 2 tiles for 4 windows
        let tiles = crate::dwindle(Rect::new(0, 0, 1000, 800), shown.len(), 0.5);
        assert_eq!(tiles.len(), 2);
    }

    #[test]
    fn join_is_refused_for_the_same_window_or_a_member() {
        let mut t = TabGroups::new();
        assert!(!t.join(1, 1, 1));
        assert!(t.join(1, 2, 1));
        assert!(!t.join(1, 2, 1));
        assert!(!t.join(2, 1, 1));
    }

    #[test]
    fn join_takes_the_window_out_of_its_old_group() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        t.join(5, 6, 1);
        assert!(t.join(1, 6, 1));
        assert_eq!(group(&t, 1).members, vec![1, 6, 2]);
        assert_eq!(group(&t, 5).members, vec![5]);
    }

    #[test]
    fn cycle_wraps_both_ways() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        t.join(1, 3, 1); // 1, 3, 2
        assert_eq!(t.cycle(1, 1), Some(3));
        assert!(t.hidden(1));
        assert_eq!(t.cycle(3, 1), Some(2));
        assert_eq!(t.cycle(2, 1), Some(1));
        assert_eq!(t.cycle(1, -1), Some(2));
        assert_eq!(t.cycle(9, 1), None);
    }

    #[test]
    fn closing_the_active_member_activates_the_neighbour() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        t.join(2, 3, 1);
        // order 1, 2, 3 is not what joins give; build it by hand
        t.groups[0].members = vec![1, 2, 3];
        t.groups[0].active = 1;
        // the middle one closes: the next tab takes its place
        assert_eq!(t.remove(2), Some(3));
        assert_eq!(group(&t, 1).active_uid(), 3);
        // the last one closes: the previous tab
        assert_eq!(t.remove(3), Some(1));
        assert_eq!(group(&t, 1).active_uid(), 1);
        // the last member: the group goes
        assert_eq!(t.remove(1), None);
        assert!(t.groups.is_empty());
    }

    #[test]
    fn closing_a_hidden_member_keeps_the_active_one() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        t.groups[0].members = vec![1, 2, 3];
        t.groups[0].active = 2;
        // a tab before the active one goes: the active index moves along, the shown window does not change
        assert_eq!(t.remove(1), None);
        assert_eq!(group(&t, 3).active_uid(), 3);
        assert_eq!(t.remove(2), None);
        assert_eq!(group(&t, 3).members, vec![3]);
        assert_eq!(group(&t, 3).active, 0);
    }

    #[test]
    fn activate_switches_the_shown_member() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        assert!(t.activate(2));
        assert!(!t.activate(2));
        assert!(t.hidden(1));
        assert!(!t.activate(7));
    }

    #[test]
    fn sync_drops_closed_windows_and_members_on_another_workspace() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        t.join(1, 3, 1); // 1, 3, 2
        // 3 is gone, 2 moved to workspace 4
        let ws = |u: u64| match u {
            1 => Some(1),
            2 => Some(4),
            _ => None,
        };
        assert!(t.sync(ws));
        assert_eq!(group(&t, 1).members, vec![1]);
        assert!(t.group_of(2).is_none());
        assert!(!t.sync(ws));
    }

    #[test]
    fn sync_lets_the_group_move_when_every_member_moved() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        assert!(t.sync(|_| Some(7)));
        let g = group(&t, 1);
        assert_eq!((g.ws, g.members.len()), (7, 2));
    }

    #[test]
    fn the_active_member_moving_away_leaves_and_the_neighbour_shows() {
        let mut t = TabGroups::new();
        t.join(1, 2, 1);
        t.join(1, 3, 1); // 1, 3, 2; active 1
        t.sync(|u| Some(if u == 1 { 5 } else { 1 }));
        assert!(t.group_of(1).is_none());
        assert_eq!(group(&t, 3).active_uid(), 3);
    }

    #[test]
    fn tab_bar_takes_the_top_of_the_tile() {
        let (bar, body) = split_tab_bar(Rect::new(10, 20, 400, 300));
        assert_eq!(bar, Rect::new(10, 20, 400, TAB_BAR_H));
        assert_eq!(body, Rect::new(10, 20 + TAB_BAR_H + TAB_BAR_GAP, 400, 300 - TAB_BAR_H - TAB_BAR_GAP));
        // too short: the window keeps the tile
        let tiny = Rect::new(0, 0, 100, 40);
        assert_eq!(split_tab_bar(tiny).1, tiny);
    }

    #[test]
    fn tabs_fill_the_strip_above_the_window() {
        let win = Rect::new(100, 200, 301, 400);
        let tabs = tab_rects(win, 3, 4);
        assert_eq!(tabs.len(), 3);
        assert!(tabs.iter().all(|r| r.y == 200 - TAB_BAR_GAP - TAB_BAR_H && r.h == TAB_BAR_H));
        assert_eq!(tabs[0].x, 100);
        assert_eq!(tabs[2].x + tabs[2].w, 401);
        assert_eq!(tabs[1].x, tabs[0].x + tabs[0].w + 4);
        assert!(tab_rects(win, 0, 4).is_empty());
        assert_eq!(tab_rects(win, 1, 4), vec![Rect::new(100, 200 - TAB_BAR_GAP - TAB_BAR_H, 301, TAB_BAR_H)]);
    }
}
