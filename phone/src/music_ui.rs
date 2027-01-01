//! The music screens: what YouTube Music offers, the user's lists, search, the small player above the navigation bar and the big one.
use egui::{vec2, Align2, Color32, Pos2, Rect, RichText, Sense, Ui, Vec2};
use serde_json::json;

use crate::{
    music::{clock, Cover, Listing, Load, Music, Track},
    platform,
    store::Pc,
    theme::*,
    ui::{self, ic, tap, Kind},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Home,
    Playlists,
    Albums,
    Liked,
    History,
}

const TABS: [(Tab, &str, &str); 5] = [(Tab::Home, "For you", "home"), (Tab::Playlists, "Playlists", "library"), (Tab::Liked, "Liked", "liked"), (Tab::Albums, "Albums", "albums"), (Tab::History, "History", "history")];

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Cover,
    Queue,
    Lyrics,
}

enum Sheet {
    /// what to do with a song (in the queue: its place)
    Song(Track, Option<usize>),
    Devices,
    Timer,
    AddTo(Track, String),
    Account,
}

pub struct Screens {
    tab: Tab,
    stack: Vec<Track>,
    query: String,
    /// what was searched for (Enter, or a suggestion)
    searched: String,
    filter: usize,
    pub big: bool,
    /// something was opened that is on the music page
    pub go: bool,
    panel: Panel,
    sheet: Option<Sheet>,
    seeking: Option<f32>,
    swipe: f32,
    typed: std::time::Instant,
}

impl Default for Screens {
    fn default() -> Self {
        Self { tab: Tab::Home, stack: vec![], query: String::new(), searched: String::new(), filter: 0, big: false, go: false, panel: Panel::Cover, sheet: None, seeking: None, swipe: 0.0, typed: std::time::Instant::now() }
    }
}

/// The PCs music can be sent to, and who this phone is.
pub struct Pcs<'a> {
    pub list: Vec<(&'a Pc, bool)>,
    pub phone_id: &'a str,
}

const FILTERS: [(&str, &str); 4] = [("Songs", "songs"), ("Albums", "albums"), ("Artists", "artists"), ("Playlists", "playlists")];
pub const MINI: f32 = 68.0;

/// A cover in `rect`.
fn cover(ui: &Ui, m: &mut Music, url: &str, rect: Rect, radius: f32, kind: &str) -> Option<Color32> {
    let p = pal();
    let px = if rect.width() > 200.0 { 544 } else { 226 };
    let radius = if kind == "artist" { rect.width() / 2.0 } else { radius };
    match m.art.get(url, px) {
        Cover::Ready(t, c) => {
            let c = *c;
            egui::Image::new(egui::load::SizedTexture::new(t.id(), rect.size())).corner_radius(egui::CornerRadius::same(radius.min(250.0) as u8)).paint_at(ui, rect);
            Some(c)
        }
        other => {
            ui.painter().rect_filled(rect, radius, p.raised);
            if matches!(other, Cover::None) {
                ui::icon_at(ui, rect.center(), if kind == "artist" { ic::USER } else { ic::MUSIC }, rect.width() * 0.4, p.muted, false);
            }
            None
        }
    }
}

/// Bars that move while it plays.
fn bars(ui: &Ui, c: Pos2, color: Color32, moving: bool) {
    let t = ui.input(|i| i.time) as f32;
    for k in 0..3 {
        let h = if moving { 5.0 + 9.0 * ((t * (5.0 + k as f32 * 1.7) + k as f32).sin() * 0.5 + 0.5) } else { 5.0 };
        let x = c.x - 6.0 + k as f32 * 6.0;
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x - 1.75, c.y + 7.0 - h), Pos2::new(x + 1.75, c.y + 7.0)), 1.5, color);
    }
    if moving {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
}

const ROW: f32 = 64.0;

/// One song (or list) as a line: (tapped, its menu asked for).
fn track_row(ui: &mut Ui, m: &mut Music, t: &Track, now: bool) -> (bool, bool) {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    if !ui.is_rect_visible(rect) {
        return (false, false);
    }
    if now {
        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), 16.0, p.container.gamma_multiply(0.6));
    }
    let menu = ui.interact(Rect::from_min_max(Pos2::new(rect.right() - 48.0, rect.top()), rect.max), resp.id.with("menu"), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), 16.0, p.text.gamma_multiply(0.06));
    }
    let art = Rect::from_center_size(Pos2::new(rect.left() + 32.0, rect.center().y), vec2(48.0, 48.0));
    cover(ui, m, &t.art, art, 10.0, &t.kind);
    if now {
        ui.painter().rect_filled(art, 10.0, Color32::from_black_alpha(130));
        bars(ui, art.center(), Color32::WHITE, m.state().playing);
    }
    let w = rect.width() - 64.0 - 52.0 - if t.len.is_empty() { 0.0 } else { 40.0 };
    let a = ui::ellipsis(ui, &t.title, medium(15.5), if now { p.accent } else { p.text }, w);
    let b = ui::ellipsis(ui, &t.sub, egui::FontId::proportional(13.0), p.muted, w);
    let x = rect.left() + 66.0;
    if t.sub.is_empty() {
        ui.painter().galley(Pos2::new(x, rect.center().y - a.size().y / 2.0), a, p.text);
    } else {
        let h = a.size().y + b.size().y + 1.0;
        let y = rect.center().y - h / 2.0;
        let ah = a.size().y;
        ui.painter().galley(Pos2::new(x, y), a, p.text);
        ui.painter().galley(Pos2::new(x, y + ah + 1.0), b, p.muted);
    }
    if !t.len.is_empty() {
        ui.painter().text(Pos2::new(rect.right() - 50.0, rect.center().y), Align2::RIGHT_CENTER, &t.len, egui::FontId::proportional(13.0), p.muted);
    }
    let song = t.song();
    ui::icon_at(ui, Pos2::new(rect.right() - 22.0, rect.center().y), if song { ic::DOTS } else { ic::CARET_RIGHT }, 20.0, p.muted, false);
    let asked = song && tap(&menu);
    (tap(&resp) || !song && menu.clicked(), asked || song && resp.long_touched())
}

/// A card on a shelf.
fn tile(ui: &mut Ui, m: &mut Music, t: &Track, size: f32) -> egui::Response {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size + 50.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let s = ui::spring(ui.ctx(), resp.id.with("press"), if resp.is_pointer_button_down_on() { 0.95 } else { 1.0 }, 800.0, 0.6);
    let art = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + size / 2.0), vec2(size, size) * s);
    cover(ui, m, &t.art, art, 20.0, &t.kind);
    if t.song() {
        let c = Pos2::new(art.right() - 22.0, art.bottom() - 22.0);
        ui.painter().circle_filled(c, 15.0, Color32::from_black_alpha(150));
        ui::icon_at(ui, c, ic::PLAY, 15.0, Color32::WHITE, true);
    }
    let centered = t.kind == "artist";
    let a = ui::ellipsis(ui, &t.title, medium(14.5), p.text, size);
    let b = ui::ellipsis(ui, &t.sub, egui::FontId::proportional(12.5), p.muted, size);
    let left = |g: &egui::Galley| if centered { rect.center().x - g.size().x / 2.0 } else { rect.left() + 2.0 };
    let (xa, xb, ah) = (left(&a), left(&b), a.size().y);
    ui.painter().galley(Pos2::new(xa, rect.top() + size + 7.0), a, p.text);
    ui.painter().galley(Pos2::new(xb, rect.top() + size + 8.0 + ah), b, p.muted);
    resp
}

/// Waiting: grey shapes where the songs will be.
fn skeleton(ui: &mut Ui, rows: usize) {
    let p = pal();
    let t = ui.input(|i| i.time) as f32;
    for k in 0..rows {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let c = mix(p.card, p.raised, 0.5 + 0.5 * (t * 3.0 - k as f32 * 0.35).sin());
        ui.painter().rect_filled(Rect::from_center_size(Pos2::new(rect.left() + 32.0, rect.center().y), vec2(48.0, 48.0)), 10.0, c);
        let w = rect.width() - 120.0;
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(rect.left() + 66.0, rect.center().y - 14.0), vec2(w * (0.55 + 0.1 * (k % 4) as f32), 12.0)), 6.0, c);
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(rect.left() + 66.0, rect.center().y + 5.0), vec2(w * 0.4, 9.0)), 5.0, c);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
}

impl Screens {
    /// The back gesture. False: nothing to go back to here.
    pub fn back(&mut self) -> bool {
        if self.sheet.take().is_some() {
            return true;
        }
        if self.big {
            if self.panel != Panel::Cover {
                self.panel = Panel::Cover;
            } else {
                self.big = false;
            }
            return true;
        }
        if self.stack.pop().is_some() {
            return true;
        }
        if !self.searched.is_empty() || !self.query.is_empty() {
            self.searched.clear();
            self.query.clear();
            return true;
        }
        if self.tab != Tab::Home {
            self.tab = Tab::Home;
            return true;
        }
        false
    }

    /// For the cards' arrival: another number for another screen.
    pub fn view(&self) -> u64 {
        self.tab as u64 + 10 * self.stack.len() as u64 + 1000 * u64::from(!self.searched.is_empty())
    }

    // ------------------------------------------------------------ the page

    pub fn page(&mut self, ui: &mut Ui, m: &mut Music) {
        let p = pal();
        m.wake();
        if let Some(t) = self.stack.last().cloned() {
            self.opened(ui, m, &t);
            return;
        }
        ui.horizontal(|ui| {
            ui.set_min_height(64.0);
            ui.vertical(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("Music").font(semibold(28.0)).color(p.text));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tap(&ui::icon_button(ui, ic::USER, if m.phone.state.login { p.accent } else { p.text }, None)) {
                    self.sheet = Some(Sheet::Account);
                }
                if tap(&ui::icon_button(ui, ic::DEVICES, if m.on_pc() { p.accent } else { p.text }, None)) {
                    self.sheet = Some(Sheet::Devices);
                }
            });
        });
        // ---- search
        let w = ui.available_width();
        let mut go = false;
        ui.horizontal(|ui| {
            let busy = !self.query.is_empty();
            let f = ui::field(ui, &mut self.query, "Songs, artists, albums", if busy { w - 52.0 } else { w });
            if f.changed() {
                self.searched.clear();
                self.typed = std::time::Instant::now();
            }
            go = f.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if busy && tap(&ui::icon_button(ui, ic::CLOSE, p.muted, None)) {
                self.query.clear();
                self.searched.clear();
            }
        });
        if go && !self.query.trim().is_empty() {
            self.searched = self.query.trim().to_string();
            self.filter = 0;
        }
        ui.add_space(8.0);
        if !self.query.trim().is_empty() {
            self.search(ui, m);
            return;
        }
        egui::ScrollArea::horizontal().id_salt("music-tabs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (t, name, _) in TABS {
                    if tap(&ui::chip(ui, None, name, self.tab == t)) {
                        self.tab = t;
                    }
                }
            });
        });
        ui.add_space(8.0);
        let what = TABS.iter().find(|t| t.0 == self.tab).map_or("home", |t| t.2);
        if let Some(l) = self.wait(ui, m, what, "", "") {
            if l.shelves.is_empty() {
                self.songs(ui, m, &l, None);
            } else {
                self.shelves(ui, m, &l);
            }
        }
    }

    /// The answer, or what is shown instead of it.
    fn wait(&mut self, ui: &mut Ui, m: &mut Music, what: &str, arg: &str, arg2: &str) -> Option<std::sync::Arc<Listing>> {
        let p = pal();
        if !platform::has_music() {
            ui::empty_state(ui, ic::MUSIC, "On your phone", "Choosing music works in the phone app. Here you see and steer what a PC plays.", p.accent);
            return None;
        }
        let page = m.phone.state.page.clone();
        if page == "consent" {
            ui::empty_state(ui, ic::MUSIC, "One question first", "YouTube asks once whether it may use cookies. Answer it, then the music is here.", p.accent);
            ui.vertical_centered(|ui| {
                if tap(&ui::button(ui, Kind::Filled, None, "Open the question", 0.0)) {
                    platform::music_login(true);
                }
            });
            return None;
        }
        if page == "offline" {
            ui::empty_state(ui, ic::WIFI, "No internet", "It tries again by itself.", p.warn);
            return None;
        }
        let (failed, login) = match m.list(what, arg, arg2) {
            Load::Ready(l) => return Some(l.clone()),
            Load::Pending(_) => {
                skeleton(ui, 8);
                return None;
            }
            Load::Failed { text, login } => (text.clone(), *login),
        };
        if login {
            ui::empty_state(ui, ic::USER, "Sign in to see your music", "With your Google account, on Google's own page. Your playlists, likes and history are here then, also when your PC is off.", p.accent);
        } else {
            ui::empty_state(ui, ic::WARNING, "That did not work", &failed, p.warn);
        }
        ui.vertical_centered(|ui| {
            if tap(&ui::button(ui, Kind::Filled, None, if login { "Sign in" } else { "Try again" }, 0.0)) {
                if login {
                    platform::music_login(false);
                }
                m.forget(what);
            }
        });
        None
    }

    fn search(&mut self, ui: &mut Ui, m: &mut Music) {
        let p = pal();
        if self.searched.is_empty() {
            // suggestions, a moment after the last letter
            let q = self.query.trim().to_string();
            let mut pick = None;
            if self.typed.elapsed().as_millis() > 250 {
                m.list("suggest", &q, "");
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(260));
            }
            let words = m.ready("suggest", &q, "").map(|l| l.words.clone()).unwrap_or_default();
            for w in std::iter::once(q.clone()).chain(words.into_iter().filter(|w| *w != q)) {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
                ui::icon_at(ui, Pos2::new(rect.left() + 20.0, rect.center().y), ic::SEARCH, 19.0, p.muted, false);
                let g = ui::ellipsis(ui, &w, egui::FontId::proportional(16.0), p.text, rect.width() - 60.0);
                ui.painter().galley(Pos2::new(rect.left() + 46.0, rect.center().y - g.size().y / 2.0), g, p.text);
                if tap(&resp) {
                    pick = Some(w);
                }
            }
            if let Some(w) = pick {
                self.query.clone_from(&w);
                self.searched = w;
                self.filter = 0;
                ui.ctx().memory_mut(|m| m.stop_text_input());
            }
            return;
        }
        ui.horizontal(|ui| {
            for (i, (name, _)) in FILTERS.iter().enumerate() {
                if tap(&ui::chip(ui, None, name, self.filter == i)) {
                    self.filter = i;
                }
            }
        });
        ui.add_space(8.0);
        let q = self.searched.clone();
        if let Some(l) = self.wait(ui, m, "search", &q, FILTERS[self.filter].1) {
            self.songs(ui, m, &l, None);
        }
    }

    fn shelves(&mut self, ui: &mut Ui, m: &mut Music, l: &Listing) {
        let p = pal();
        let (mut open, mut play) = (None, None);
        egui::ScrollArea::vertical().id_salt(("shelves", self.view())).auto_shrink([false, false]).show(ui, |ui| {
            for (n, s) in l.shelves.iter().enumerate() {
                if !s.title.is_empty() {
                    ui.label(RichText::new(&s.title).font(semibold(19.0)).color(p.text));
                    ui.add_space(4.0);
                }
                let size = 146.0;
                egui::ScrollArea::horizontal().id_salt(("shelf", n)).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        for t in &s.items {
                            let r = tile(ui, m, t, size);
                            if r.long_touched() && t.song() {
                                self.sheet = Some(Sheet::Song(t.clone(), None));
                            } else if tap(&r) {
                                if t.song() {
                                    play = Some((n, t.id.clone()));
                                } else {
                                    open = Some(t.clone());
                                }
                            }
                        }
                    });
                });
                ui.add_space(16.0);
            }
            ui.add_space(MINI + 20.0);
        });
        if let Some((n, id)) = play {
            m.play(&l.shelves[n].items, &id, Some(false));
        }
        if let Some(t) = open {
            self.stack.push(t);
        }
    }

    /// A playlist, album or artist.
    fn opened(&mut self, ui: &mut Ui, m: &mut Music, t: &Track) {
        if ui::top_bar(ui, true, "", None, |_| {}) {
            self.back();
            return;
        }
        let Some(l) = self.wait(ui, m, "open", &t.id, "") else { return };
        if l.shelves.is_empty() {
            self.songs(ui, m, &l, Some(t));
        } else {
            self.shelves(ui, m, &l);
        }
    }

    /// Songs under each other (only the ones on the screen are drawn), with the list's own header.
    fn songs(&mut self, ui: &mut Ui, m: &mut Music, l: &Listing, of: Option<&Track>) {
        let p = pal();
        if l.items.is_empty() {
            ui::empty_state(ui, ic::MUSIC, "Nothing here yet", "", p.muted);
            return;
        }
        let now = m.state().song.as_ref().map(|s| s.id.clone()).unwrap_or_default();
        let (mut play, mut open) = (None, None);
        egui::ScrollArea::vertical().id_salt(("songs", self.view(), of.map(|t| t.id.clone()))).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show_viewport(ui, |ui, view| {
            ui.set_width(ui.available_width());
            let top = ui.cursor().top();
            let songs = l.items.iter().any(Track::song);
            if let Some(t) = of {
                let h = l.header.clone().unwrap_or_default();
                let art = if h.art.is_empty() { t.art.clone() } else { h.art };
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(190.0, 190.0), Sense::hover());
                    cover(ui, m, &art, rect, 26.0, &t.kind);
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(RichText::new(if h.title.is_empty() { &t.title } else { &h.title }).font(semibold(22.0)).color(p.text)).wrap());
                    ui.add(egui::Label::new(RichText::new(if h.sub.is_empty() { &t.sub } else { &h.sub }).size(13.5).color(p.muted)).wrap());
                });
                ui.add_space(10.0);
            }
            if songs {
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 10.0) / 2.0;
                    if tap(&ui::button(ui, Kind::Filled, Some(ic::PLAY), "Play", w)) {
                        play = Some((l.items.iter().find(|t| t.song()).map(|t| t.id.clone()).unwrap_or_default(), Some(false)));
                    }
                    if tap(&ui::button(ui, Kind::Tonal, Some(ic::SHUFFLE), "Shuffle", w)) {
                        play = Some((String::new(), Some(true)));
                    }
                });
                ui.add_space(8.0);
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            let above = ui.cursor().top() - top;
            let first = (((view.top() - above) / ROW).floor().max(0.0) as usize).min(l.items.len());
            let last = (((view.bottom() - above) / ROW).ceil().max(0.0) as usize + 1).min(l.items.len());
            ui.add_space(first as f32 * ROW);
            for t in &l.items[first..last.max(first)] {
                let (hit, menu) = track_row(ui, m, t, t.id == now);
                if menu {
                    self.sheet = Some(Sheet::Song(t.clone(), None));
                } else if hit {
                    if t.song() {
                        play = Some((t.id.clone(), None));
                    } else {
                        open = Some(t.clone());
                    }
                }
            }
            ui.add_space((l.items.len() - last.max(first)) as f32 * ROW + MINI + 24.0);
        });
        if let Some((id, mix)) = play {
            if id == now && mix.is_none() {
                self.big = true;
            } else {
                m.play(&l.items, &id, mix);
            }
        }
        if let Some(t) = open {
            self.stack.push(t);
        }
    }

    // ------------------------------------------------------------ the small player

    /// Above the navigation bar, when there is something to play.
    pub fn mini(&mut self, ctx: &egui::Context, m: &mut Music, bottom: f32, full: Rect) {
        let p = pal();
        let st = m.state().clone();
        let Some(song) = st.song.clone() else { return };
        let on = ui::spring(ctx, egui::Id::unique("mini"), 1.0, 320.0, 0.8);
        egui::Area::new(egui::Id::unique("mini-player")).order(egui::Order::Middle).fixed_pos(Pos2::new(full.left() + 10.0, full.bottom() - bottom - MINI * on + 2.0)).show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(full.width() - 20.0, 60.0), Sense::click_and_drag());
            let art = Rect::from_center_size(Pos2::new(rect.left() + 32.0, rect.center().y), vec2(46.0, 46.0));
            let c = match m.art.get(&song.art, 226) {
                Cover::Ready(_, c) => mix(p.raised, *c, if p.dark { 0.35 } else { 0.22 }),
                _ => p.raised,
            };
            ui.painter().rect_filled(rect.translate(vec2(0.0, 2.0)), 20.0, Color32::from_black_alpha(if p.dark { 70 } else { 25 }));
            ui.painter().rect_filled(rect, 20.0, c);
            cover(ui, m, &song.art, art, 13.0, "");
            let w = rect.width() - 64.0 - 104.0;
            let a = ui::ellipsis(ui, &song.title, medium(15.0), p.text, w);
            let sub = if st.ad { "Advertisement".to_string() } else if let Some(pc) = &m.pc { format!("On {}", pc.name) } else if !st.error.is_empty() && !st.wanted { st.error.clone() } else { song.sub.clone() };
            let b = ui::ellipsis(ui, &sub, egui::FontId::proportional(12.5), p.muted, w);
            let y = rect.center().y - (a.size().y + b.size().y) / 2.0;
            let ah = a.size().y;
            ui.painter().galley(Pos2::new(rect.left() + 66.0, y), a, p.text);
            ui.painter().galley(Pos2::new(rect.left() + 66.0, y + ah), b, p.muted);
            // how far it is, along the bottom
            let f = if st.dur > 0.0 { (st.now() / st.dur) as f32 } else { 0.0 };
            let line = Rect::from_min_max(Pos2::new(rect.left() + 20.0, rect.bottom() - 3.0), Pos2::new(rect.right() - 20.0, rect.bottom() - 1.0));
            ui.painter().rect_filled(line, 1.0, p.text.gamma_multiply(0.12));
            ui.painter().rect_filled(Rect::from_min_max(line.min, Pos2::new(line.left() + line.width() * f.clamp(0.0, 1.0), line.bottom())), 1.0, p.accent);
            let btn = |x: f32, id: &str| ui.interact(Rect::from_center_size(Pos2::new(x, rect.center().y), vec2(48.0, 56.0)), resp.id.with(id), Sense::click());
            let (play, next) = (btn(rect.right() - 76.0, "play"), btn(rect.right() - 28.0, "next"));
            if st.wanted && (st.buffering || !st.playing) && !st.ad {
                ring(ui, play.rect.center(), 13.0, p.text);
            } else {
                ui::icon_at(ui, play.rect.center(), if st.wanted { ic::PAUSE } else { ic::PLAY }, 25.0, p.text, true);
            }
            ui::icon_at(ui, next.rect.center(), ic::NEXT, 22.0, p.text, true);
            if tap(&play) && st.need_login && !st.wanted {
                self.sheet = Some(Sheet::Account);
            } else if play.clicked() {
                m.toggle();
            } else if tap(&next) {
                m.send(json!({"do": "next"}));
            } else if tap(&resp) || resp.dragged() && resp.drag_delta().y < -6.0 {
                self.big = true;
                self.panel = Panel::Cover;
            }
            if st.playing {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        });
    }

    // ------------------------------------------------------------ the big player

    /// Over everything. It slides in and out.
    pub fn big(&mut self, ctx: &egui::Context, m: &mut Music, full: Rect, insets: [f32; 5]) {
        let open = self.big && m.state().song.is_some();
        let t = ui::spring(ctx, egui::Id::unique("big"), if open { 1.0 } else { 0.0 }, 380.0, 0.9).clamp(0.0, 1.0);
        if t < 0.01 {
            return;
        }
        let st = m.state().clone();
        let Some(song) = st.song.clone() else { return };
        let y = (1.0 - t) * full.height();
        egui::Area::new(egui::Id::unique("big-player")).order(egui::Order::Middle).fixed_pos(full.min + vec2(0.0, y)).constrain(false).show(ctx, |ui| {
            let (rect, back) = ui.allocate_exact_size(full.size(), Sense::click_and_drag());
            self.big_in(ui, m, rect, &back, &st, &song, insets);
        });
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("big-player")));
    }

    #[allow(clippy::too_many_arguments)]
    fn big_in(&mut self, ui: &mut Ui, m: &mut Music, rect: Rect, back: &egui::Response, st: &crate::music::Playing, song: &Track, insets: [f32; 5]) {
        let p = pal();
        let px = match m.art.get(&song.art, 544) {
            Cover::Ready(_, c) => Some(*c),
            _ => None,
        };
        // the cover's colour runs down the screen
        let to = mix(p.bg, px.unwrap_or(p.container), if p.dark { 0.42 } else { 0.30 });
        let id = egui::Id::unique("big-color");
        let k = |n: u8, v: u8| ui::spring(ui.ctx(), id.with(n), f32::from(v), 60.0, 1.0).clamp(0.0, 255.0) as u8;
        let hue = Color32::from_rgb(k(0, to.r()), k(1, to.g()), k(2, to.b()));
        let mut mesh = egui::Mesh::default();
        for (y, c) in [(rect.top(), hue), (rect.top() + rect.height() * 0.62, p.bg), (rect.bottom(), p.bg)] {
            mesh.colored_vertex(Pos2::new(rect.left(), y), c);
            mesh.colored_vertex(Pos2::new(rect.right(), y), c);
        }
        for i in [0, 2] {
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 2, i + 3);
        }
        ui.painter().add(mesh);
        let [top, bottom, left, right, _] = insets;
        let inner = Rect::from_min_max(Pos2::new(rect.left() + left + 24.0, rect.top() + top + 8.0), Pos2::new(rect.right() - right - 24.0, rect.bottom() - bottom - 12.0));
        let soft = p.text.gamma_multiply(0.7);
        // ---- top: close, where it plays, menu
        let b = |ui: &Ui, c: Pos2, n: &str, s: f32| ui.interact(Rect::from_center_size(c, vec2(s, s)), back.id.with(n), Sense::click());
        let ty = inner.top() + 24.0;
        let down = b(ui, Pos2::new(inner.left() + 12.0, ty), "down", 52.0);
        ui::icon_at(ui, down.rect.center(), ic::CARET_DOWN, 26.0, p.text, false);
        let dots = b(ui, Pos2::new(inner.right() - 12.0, ty), "dots", 52.0);
        ui::icon_at(ui, dots.rect.center(), ic::DOTS, 26.0, p.text, false);
        let on = m.pc.as_ref().map_or("this phone".to_string(), |p| p.name.clone());
        ui.painter().text(Pos2::new(inner.center().x, ty - 8.0), Align2::CENTER_CENTER, "Playing on", egui::FontId::proportional(12.0), soft);
        ui.painter().text(Pos2::new(inner.center().x, ty + 8.0), Align2::CENTER_CENTER, &on, medium(14.5), p.text);
        if tap(&down) {
            self.big = false;
        }
        if tap(&dots) {
            self.sheet = Some(Sheet::Song(song.clone(), None));
        }
        // ---- from below: the tools, the buttons, the line, the title
        let tools = inner.bottom() - 24.0;
        let ctl = tools - 76.0;
        let seek = ctl - 74.0;
        let title = seek - 62.0;
        let area = Rect::from_min_max(Pos2::new(inner.left(), ty + 34.0), Pos2::new(inner.right(), title - 14.0));
        match self.panel {
            Panel::Cover => {
                let s = area.width().min(area.height()).max(60.0);
                let pulse = ui::spring(ui.ctx(), id.with("size"), if st.wanted { 1.0 } else { 0.88 }, 260.0, 0.62);
                if back.dragged() {
                    self.swipe += back.drag_delta().x;
                    if back.drag_delta().y > 14.0 && self.swipe.abs() < 30.0 {
                        self.big = false;
                    }
                }
                let off = ui::spring(ui.ctx(), id.with("swipe"), if back.dragged() { self.swipe } else { 0.0 }, 900.0, 0.8);
                if back.drag_stopped() {
                    if self.swipe.abs() > 90.0 {
                        platform::haptic(1);
                        m.send(json!({"do": if self.swipe < 0.0 { "next" } else { "prev" }}));
                    }
                    self.swipe = 0.0;
                }
                let c = Rect::from_center_size(area.center() + vec2(off * 0.6, 0.0), Vec2::splat(s * pulse));
                for k in 1..=6u8 {
                    // a soft shadow: a few faint ones over each other
                    ui.painter().rect_filled(c.translate(vec2(0.0, 8.0)).expand(f32::from(k) * 3.0), 28.0 + f32::from(k) * 3.0, Color32::from_black_alpha(if p.dark { 16 } else { 7 }));
                }
                cover(ui, m, &song.art, c, 28.0, "");
                if st.ad {
                    ui.painter().rect_filled(c, 28.0, Color32::from_black_alpha(165));
                    ui.painter().text(c.center() - vec2(0.0, 34.0), Align2::CENTER_CENTER, "Advertisement", semibold(20.0), Color32::WHITE);
                    ui.painter().text(c.center() - vec2(0.0, 8.0), Align2::CENTER_CENTER, "With YouTube Premium there are none", egui::FontId::proportional(13.0), Color32::from_white_alpha(190));
                    if st.skip {
                        let r = Rect::from_center_size(c.center() + vec2(0.0, 38.0), vec2(130.0, 46.0));
                        let b = ui.interact(r, back.id.with("skip-ad"), Sense::click());
                        ui.painter().rect_filled(r, 23.0, Color32::WHITE);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, "Skip ad", medium(15.0), Color32::BLACK);
                        if tap(&b) {
                            m.send(json!({"do": "skip"}));
                        }
                    }
                }
            }
            Panel::Queue => self.queue(ui, m, area),
            Panel::Lyrics => self.lyrics(ui, m, area, song),
        }
        // ---- title and heart
        let w = inner.width() - 56.0;
        let a = ui::ellipsis(ui, &song.title, semibold(22.0), p.text, w);
        let sub = if !st.error.is_empty() && !st.wanted { &st.error } else { &song.sub };
        let g = ui::ellipsis(ui, sub, egui::FontId::proportional(15.0), soft, w);
        let ah = a.size().y;
        ui.painter().galley(Pos2::new(inner.left(), title), a, p.text);
        ui.painter().galley(Pos2::new(inner.left(), title + ah + 1.0), g, soft);
        if !m.on_pc() {
            let like = m.queue_like(&song.id).unwrap_or(song.like);
            let h = b(ui, Pos2::new(inner.right() - 14.0, title + 24.0), "heart", 52.0);
            let s = ui::spring(ui.ctx(), id.with("heart"), if like { 1.0 } else { 0.85 }, 700.0, 0.4);
            ui::icon_at(ui, h.rect.center(), ic::HEART, 27.0 * s, if like { p.accent } else { p.text }, like);
            if tap(&h) {
                if m.phone.state.login {
                    m.local(json!({"do": "like", "id": song.id, "on": !like}));
                } else {
                    self.sheet = Some(Sheet::Account);
                }
            }
        }
        // ---- the line
        let track = Rect::from_min_max(Pos2::new(inner.left(), seek), Pos2::new(inner.right(), seek + 30.0));
        let r = ui.interact(track, back.id.with("seek"), Sense::click_and_drag());
        let real = if st.dur > 0.0 { (st.now() / st.dur) as f32 } else { 0.0 };
        if (r.dragged() || r.clicked() || r.is_pointer_button_down_on()) && !st.ad && st.dur > 0.0 {
            if let Some(q) = r.interact_pointer_pos() {
                self.seeking = Some(((q.x - track.left()) / track.width()).clamp(0.0, 1.0));
            }
        }
        if r.drag_stopped() || r.clicked() {
            if let Some(f) = self.seeking.take() {
                platform::haptic(1);
                m.seek(f64::from(f) * st.dur);
            }
        }
        let f = self.seeking.unwrap_or(real).clamp(0.0, 1.0);
        let fat = ui::spring(ui.ctx(), id.with("fat"), if self.seeking.is_some() { 12.0 } else { 6.0 }, 600.0, 0.7);
        let y = track.top() + 13.0;
        let x = track.left() + track.width() * f;
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(track.left(), y - fat / 2.0), Pos2::new(track.right(), y + fat / 2.0)), fat / 2.0, p.text.gamma_multiply(0.16));
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(track.left(), y - fat / 2.0), Pos2::new(x.max(track.left() + fat), y + fat / 2.0)), fat / 2.0, p.accent);
        ui.painter().circle_filled(Pos2::new(x.clamp(track.left() + 7.0, track.right() - 7.0), y), 5.0 + fat * 0.35, p.accent);
        let shown = self.seeking.map_or(st.now(), |f| f64::from(f) * st.dur);
        ui.painter().text(Pos2::new(track.left(), y + 20.0), Align2::LEFT_CENTER, clock(shown), egui::FontId::proportional(12.5), soft);
        ui.painter().text(Pos2::new(track.right(), y + 20.0), Align2::RIGHT_CENTER, clock(st.dur), egui::FontId::proportional(12.5), soft);
        // ---- the buttons
        let cx = inner.center().x;
        let gap = (inner.width() / 5.0).min(78.0);
        let sh = b(ui, Pos2::new(cx - gap * 2.0, ctl), "shuffle", 56.0);
        ui::icon_at(ui, sh.rect.center(), ic::SHUFFLE, 24.0, if st.shuffle { p.accent } else { soft }, st.shuffle);
        if tap(&sh) {
            m.send(json!({"do": "shuffle", "on": !st.shuffle}));
        }
        let pv = b(ui, Pos2::new(cx - gap, ctl), "prev", 60.0);
        ui::icon_at(ui, pv.rect.center(), ic::PREV, 32.0, p.text, true);
        if tap(&pv) {
            m.send(json!({"do": "prev"}));
        }
        let pl = b(ui, Pos2::new(cx, ctl), "play", 80.0);
        let s = ui::spring(ui.ctx(), id.with("play"), if pl.is_pointer_button_down_on() { 0.88 } else { 1.0 }, 800.0, 0.55);
        // a circle that plays, a rounded square that waits
        let round = ui::spring(ui.ctx(), id.with("round"), if st.wanted { 24.0 } else { 38.0 }, 400.0, 0.7);
        ui.painter().rect_filled(Rect::from_center_size(pl.rect.center(), Vec2::splat(76.0 * s)), round * s, p.accent);
        if st.wanted && !st.playing && !st.ad {
            ring(ui, pl.rect.center(), 16.0, p.on_accent);
        } else {
            ui::icon_at(ui, pl.rect.center(), if st.wanted { ic::PAUSE } else { ic::PLAY }, 34.0, p.on_accent, true);
        }
        if tap(&pl) {
            if st.need_login && !st.wanted {
                self.sheet = Some(Sheet::Account);
            } else {
                m.toggle();
            }
        }
        let nx = b(ui, Pos2::new(cx + gap, ctl), "next", 60.0);
        ui::icon_at(ui, nx.rect.center(), ic::NEXT, 32.0, p.text, true);
        if tap(&nx) {
            m.send(json!({"do": "next"}));
        }
        if !m.on_pc() {
            let rp = b(ui, Pos2::new(cx + gap * 2.0, ctl), "repeat", 56.0);
            ui::icon_at(ui, rp.rect.center(), if st.repeat == 2 { ic::REPEAT_ONE } else { ic::REPEAT }, 24.0, if st.repeat > 0 { p.accent } else { soft }, st.repeat > 0);
            if tap(&rp) {
                m.send(json!({"do": "repeat", "mode": (st.repeat + 1) % 3}));
            }
        }
        // ---- the tools
        let timer = st.sleep != 0;
        let mut list = vec![(ic::DEVICES, "Play on", m.on_pc(), 0), (ic::LYRICS, "Lyrics", self.panel == Panel::Lyrics, 1), (ic::QUEUE, "Queue", self.panel == Panel::Queue, 2)];
        if !m.on_pc() {
            list.push((ic::TIMER, "Timer", timer, 3));
        }
        let w = inner.width() / list.len() as f32;
        for (i, (glyph, name, on, n)) in list.into_iter().enumerate() {
            let c = Pos2::new(inner.left() + w * (i as f32 + 0.5), tools);
            let r = ui.interact(Rect::from_center_size(c, vec2(w, 52.0)), back.id.with(("tool", n)), Sense::click());
            let col = if on { p.accent } else { soft };
            ui::icon_at(ui, c - vec2(0.0, 9.0), glyph, 22.0, col, on);
            ui.painter().text(c + vec2(0.0, 13.0), Align2::CENTER_CENTER, name, egui::FontId::proportional(11.5), col);
            if tap(&r) {
                match n {
                    0 => self.sheet = Some(Sheet::Devices),
                    1 => self.panel = if self.panel == Panel::Lyrics { Panel::Cover } else { Panel::Lyrics },
                    2 => self.panel = if self.panel == Panel::Queue { Panel::Cover } else { Panel::Queue },
                    _ => self.sheet = Some(Sheet::Timer),
                }
            }
        }
        if st.playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn queue(&mut self, ui: &mut Ui, m: &mut Music, area: Rect) {
        let q = m.side().queue.clone();
        let now = m.state().index.max(0) as usize;
        let (mut jump, mut menu) = (None, None);
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            let id = egui::Id::unique("queue-at");
            let moved = ui.ctx().data_mut(|d| {
                let old = d.get_temp::<usize>(id);
                d.insert_temp(id, now);
                old != Some(now)
            });
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut s = egui::ScrollArea::vertical().id_salt("queue").auto_shrink([false, false]);
            if moved {
                s = s.vertical_scroll_offset((now as f32 * ROW - area.height() * 0.3).max(0.0));
            }
            s.show_rows(ui, ROW, q.len(), |ui, rows| {
                for i in rows {
                    let (hit, more) = track_row(ui, m, &q[i], i == now);
                    if more {
                        menu = Some(i);
                    } else if hit {
                        jump = Some(i);
                    }
                }
            });
        });
        if let Some(i) = menu {
            self.sheet = Some(Sheet::Song(q[i].clone(), Some(i)));
        } else if let Some(i) = jump {
            if i == now {
                m.toggle();
            } else {
                m.send(json!({"do": "jump", "index": i}));
            }
        }
    }

    fn lyrics(&mut self, ui: &mut Ui, m: &mut Music, area: Rect, song: &Track) {
        let p = pal();
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            if !platform::has_music() {
                return;
            }
            let (text, source) = match m.list("lyrics", &song.id, "") {
                Load::Ready(l) => (l.text.clone(), l.source.clone()),
                Load::Pending(_) => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(area.height() / 2.0 - 20.0);
                        ui::spinner(ui, 30.0);
                    });
                    return;
                }
                Load::Failed { .. } => (String::new(), String::new()),
            };
            if text.is_empty() {
                ui.add_space(area.height() * 0.25);
                ui::empty_state(ui, ic::LYRICS, "No lyrics for this song", "", p.muted);
                return;
            }
            egui::ScrollArea::vertical().id_salt(("lyrics", &song.id)).auto_shrink([false, false]).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(text).font(medium(20.0)).line_height(Some(33.0)).color(p.text)).wrap());
                ui.add_space(14.0);
                ui.label(RichText::new(source).size(12.5).color(p.muted));
                ui.add_space(10.0);
            });
        });
    }

    // ------------------------------------------------------------ the sheets

    pub fn sheets(&mut self, ctx: &egui::Context, m: &mut Music, pcs: &Pcs, bottom: f32) {
        let p = pal();
        let Some(sheet) = self.sheet.take() else { return };
        let mut keep = true;
        let mut then = None;
        match &sheet {
            Sheet::Song(t, place) => {
                let like = m.queue_like(&t.id).unwrap_or(t.like);
                let now = m.state().song.as_ref().is_some_and(|s| s.id == t.id);
                keep &= !ui::sheet(ctx, "song", bottom, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                        cover(ui, m, &t.art, r, 12.0, &t.kind);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.add_space(6.0);
                            ui.add(egui::Label::new(RichText::new(&t.title).font(semibold(17.0)).color(p.text)).truncate());
                            ui.add(egui::Label::new(RichText::new(&t.sub).size(13.5).color(p.muted)).truncate());
                        });
                    });
                    ui.add_space(8.0);
                    let mut hit = |ui: &mut Ui, g: &str, s: &str, on: bool| {
                        let h = ui::sheet_item(ui, g, s, p.text, on);
                        keep &= !h;
                        h
                    };
                    if !m.on_pc() {
                        if !now && hit(ui, ic::NEXT, "Play next", false) {
                            m.local(json!({"do": "add", "items": [t], "next": true}));
                            m.say = Some("It plays next".into());
                        }
                        if place.is_none() && !now && hit(ui, ic::QUEUE, "Add to the queue", false) {
                            m.local(json!({"do": "add", "items": [t]}));
                            m.say = Some("Added to the queue".into());
                        }
                        if let Some(i) = place.filter(|_| !now) {
                            if hit(ui, ic::CLOSE, "Remove from the queue", false) {
                                m.local(json!({"do": "remove", "index": i}));
                            }
                        }
                    }
                    if hit(ui, ic::RADIO, "Songs like this", false) {
                        m.play(std::slice::from_ref(t), &t.id, Some(false));
                        self.big = true;
                    }
                    if m.phone.state.login {
                        if hit(ui, ic::HEART, if like { "Take away the like" } else { "Like" }, like) {
                            m.local(json!({"do": "like", "id": t.id, "on": !like}));
                            m.forget("liked");
                        }
                        if hit(ui, ic::LIST_PLUS, "Add to a playlist", false) {
                            then = Some(Sheet::AddTo(t.clone(), String::new()));
                        }
                    }
                    if !t.artist.is_empty() && hit(ui, ic::USER, "To the artist", false) {
                        self.stack.push(Track { kind: "artist".into(), id: t.artist.clone(), title: String::new(), ..Default::default() });
                        self.big = false;
                        self.go = true;
                    }
                });
            }
            Sheet::Devices => {
                keep &= !ui::sheet(ctx, "devices", bottom, |ui| {
                    ui.label(RichText::new("Play on").font(semibold(20.0)).color(p.text));
                    ui.add_space(6.0);
                    if platform::has_music() && ui::sheet_item(ui, ic::PHONE, "This phone", p.text, !m.on_pc()) {
                        m.use_player(None);
                        keep = false;
                    }
                    for (pc, online) in &pcs.list {
                        let here = m.pc.as_ref().is_some_and(|r| r.id == pc.id);
                        let name = if *online || here { pc.name.clone() } else { format!("{}  ·  offline", pc.name) };
                        if ui::sheet_item(ui, ic::MONITOR, &name, if *online { p.text } else { p.muted }, here) && (*online || here) {
                            m.use_player(Some((pc, pcs.phone_id)));
                            keep = false;
                        }
                    }
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new("What plays moves along and goes on from the same second.").size(13.0).color(p.muted)).wrap());
                });
            }
            Sheet::Timer => {
                let s = m.state().sleep;
                keep &= !ui::sheet(ctx, "timer", bottom, |ui| {
                    ui.label(RichText::new("Stop the music").font(semibold(20.0)).color(p.text));
                    if s > 0 {
                        let left = (s - std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)) / 60_000 + 1;
                        ui.label(RichText::new(format!("In {} min", left.max(1))).size(14.0).color(p.accent));
                    }
                    ui.add_space(6.0);
                    for (n, text) in [(15, "In 15 minutes"), (30, "In 30 minutes"), (45, "In 45 minutes"), (60, "In an hour"), (-1, "After this song"), (0, "Not")] {
                        if (n != 0 || s != 0) && ui::sheet_item(ui, if n == 0 { ic::CLOSE } else { ic::TIMER }, text, p.text, n == -1 && s == -1) {
                            m.local(json!({"do": "sleep", "minutes": n}));
                            keep = false;
                        }
                    }
                });
            }
            Sheet::AddTo(t, name) => {
                let mut name = name.clone();
                let lists: Vec<Track> = match m.list("library", "", "") {
                    Load::Ready(l) => l.items.iter().filter(|i| i.kind == "playlist" && !i.id.ends_with("LM") && !i.id.ends_with("SE")).cloned().collect(),
                    _ => vec![],
                };
                keep &= !ui::sheet(ctx, "add-to", bottom, |ui| {
                    ui.label(RichText::new("Add to a playlist").font(semibold(20.0)).color(p.text));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let w = ui.available_width();
                        ui::field(ui, &mut name, "A new playlist", w - 100.0);
                        if tap(&ui::button(ui, Kind::Tonal, None, "Make", 88.0)) && !name.trim().is_empty() {
                            m.local(json!({"do": "create", "name": name.trim(), "id": t.id}));
                            m.forget("library");
                            keep = false;
                        }
                    });
                    for l in &lists {
                        if ui::sheet_item(ui, ic::PLAYLIST, &l.title, p.text, false) {
                            m.local(json!({"do": "add_to", "list": l.id, "id": t.id, "name": l.title}));
                            m.forget("open");
                            keep = false;
                        }
                    }
                });
                if keep {
                    then = Some(Sheet::AddTo(t.clone(), name));
                    keep = false;
                }
            }
            Sheet::Account => {
                let login = m.phone.state.login;
                keep &= !ui::sheet(ctx, "account", bottom, |ui| {
                    ui.label(RichText::new("YouTube Music").font(semibold(20.0)).color(p.text));
                    ui.add(egui::Label::new(RichText::new(if login { "You are signed in. The login is only on this phone." } else { "Sign in with your Google account, on Google's own page: this app does not see your password. Without YouTube Premium there are ads, like in YouTube's own app." }).size(14.0).color(p.muted)).wrap());
                    ui.add_space(8.0);
                    if login {
                        let e = m.phone.state.endless;
                        if ui::sheet_item(ui, ic::RADIO, if e { "Go on with similar songs: on" } else { "Go on with similar songs: off" }, p.text, e) {
                            m.local(json!({"do": "endless", "on": !e}));
                        }
                        if ui::sheet_item(ui, ic::SIGN_OUT, "Sign out", p.bad, false) {
                            m.sign_out();
                            keep = false;
                        }
                    } else if tap(&ui::button(ui, Kind::Filled, None, "Sign in", ui.available_width())) {
                        platform::music_login(false);
                        keep = false;
                    }
                });
            }
        }
        if then.is_some() {
            self.sheet = then;
        } else if keep && self.sheet.is_none() {
            self.sheet = Some(sheet);
        }
    }
}

fn ring(ui: &Ui, c: Pos2, r: f32, color: Color32) {
    let t = ui.input(|i| i.time) as f32 * 5.0;
    let pts: Vec<Pos2> = (0..=20).map(|i| c + Vec2::angled(t + i as f32 * 0.2) * r).collect();
    ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(3.0, color)));
    ui.ctx().request_repaint();
}
