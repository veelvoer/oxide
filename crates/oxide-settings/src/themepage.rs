//! Theme: one palette for the shell, the settings app and the terminal.
use eframe::egui::{self, vec2, Align2, FontId, Rect, RichText, Sense, Stroke, Ui};
use oxide_config::theme;

use crate::{theme::*, widgets::*, App};

fn title(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn page(app: &mut App, ui: &mut Ui) {
    page_header(ui, "", "Theme", "Colors for the bar, launcher, panels and your terminal.");
    let before = app.cfg.theme.clone();

    section_label(ui, "Style");
    let old_style = app.cfg.theme.style.clone();
    style_cards(ui, &app.cfg.theme.clone(), &mut app.cfg.theme.style);
    if app.cfg.theme.style != old_style {
        // windows follow the style: big soft corners and springy motion for Expressive
        if app.cfg.theme.style == "expressive" {
            app.cfg.theme.roundness = app.cfg.theme.roundness.max(14);
            app.cfg.decoration.rounding = app.cfg.decoration.rounding.max(20);
            // room to breathe between windows and around the screen
            app.cfg.general.gaps_in = app.cfg.general.gaps_in.max(10);
            app.cfg.general.gaps_out = app.cfg.general.gaps_out.max(14);
            app.cfg.animations = oxide_config::Animations::expressive();
        } else {
            app.cfg.decoration.rounding = (app.cfg.theme.roundness as f32 * 1.5).round() as i32;
            app.cfg.animations = oxide_config::Animations::default();
        }
    }

    card(ui, "Appearance", |ui| {
        choice_row(
            ui,
            "Mode",
            "Light or dark for the shell, this app, your terminal and GTK and Qt apps.",
            false,
            &mut app.cfg.theme.mode,
            &[("dark".to_string(), "Dark"), ("light".to_string(), "Light")],
        );
        let mut r = app.cfg.theme.roundness as i64;
        let old = r;
        slider_row(ui, "Roundness", "Corner radius of the bar, panels, windows and this app. 0 is square.", false, &mut r, 0..=20, "");
        if r != old {
            app.cfg.theme.roundness = r as u32;
            // windows follow: 8 matches the default window rounding of 12
            app.cfg.decoration.rounding = (r as f32 * 1.5).round() as i32;
        }
        let mut gaps = app.cfg.general.gaps_in as i64;
        let g_old = gaps;
        slider_row(ui, "Gap between windows", "", true, &mut gaps, 0..=24, " px");
        if gaps != g_old {
            app.cfg.general.gaps_in = gaps as i32;
        }
    });

    card(ui, "Palette", |ui| {
        ui.add_space(12.0);
        let mut presets = if app.cfg.theme.mode == "light" { theme::light_presets() } else { theme::presets() };
        // first: the palette taken from your wallpaper (it follows when the wallpaper changes, also with your own shell)
        presets.insert(0, theme::palette(&oxide_config::theme::ThemeCfg { preset: "auto".into(), mode: app.cfg.theme.mode.clone(), ..Default::default() }));
        let w = ((ui.available_width() - 12.0 * 3.0) / 4.0).floor();
        egui::Grid::new("theme-presets").spacing(vec2(12.0, 12.0)).show(ui, |ui| {
            for (i, p) in presets.iter().enumerate() {
                // the first card is the wallpaper palette (its name is "oxide" until a wallpaper has been read)
                let key: &str = if i == 0 { "auto" } else { &p.name };
                let sel = app.cfg.theme.preset == key;
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 74.0), Sense::click());
                let bg = parse_hex(&p.bg);
                let resp = if i == 0 { resp.on_hover_text("Colors taken from your wallpaper. They change when the wallpaper does.") } else { resp };
                ui.painter().rect(
                    rect,
                    radius(6),
                    bg,
                    Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { ACCENT() } else if resp.hovered() { MUTED() } else { BORDER() }),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(rect.left_top() + vec2(10.0, 10.0), Align2::LEFT_TOP, if i == 0 { "From wallpaper".to_string() } else { title(&p.name) }, FontId::new(13.0, medium()), parse_hex(&p.text));
                if sel {
                    let c = rect.right_top() + vec2(-18.0, 18.0);
                    ui.painter().circle_filled(c, 9.0, ACCENT());
                    let t = Stroke::new(1.8, ON_ACCENT());
                    ui.painter().line_segment([c + vec2(-3.6, 0.2), c + vec2(-1.1, 2.8)], t);
                    ui.painter().line_segment([c + vec2(-1.1, 2.8), c + vec2(3.8, -2.6)], t);
                }
                let colors = [&p.surface, &p.accent, &p.ansi[1], &p.ansi[2], &p.ansi[3], &p.ansi[4], &p.ansi[5], &p.ansi[6]];
                for (k, c) in colors.iter().enumerate() {
                    let r = Rect::from_min_size(rect.left_bottom() + vec2(10.0 + k as f32 * 18.0, -26.0), vec2(14.0, 14.0));
                    ui.painter().rect(r, radius(3), parse_hex(c), Stroke::NONE, egui::StrokeKind::Inside);
                }
                if resp.clicked() {
                    app.cfg.theme.preset = key.to_string();
                    app.cfg.theme.accent = None;
                    // a palette picked by hand replaces what high contrast would have gone back to
                    app.cfg.theme.contrast_return = None;
                }
                if (i + 1) % 4 == 0 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(12.0);
    });

    card(ui, "Accent", |ui| {
        let current = theme::palette(&app.cfg.theme).accent;
        let mut custom = app.cfg.theme.accent.is_some();
        let mut hex = app.cfg.theme.accent.clone().unwrap_or(current);
        toggle_row(ui, "Custom accent color", "Replace the palette's accent color.", !custom, &mut custom);
        if custom {
            color_row(ui, "Color", "", true, &mut hex, false);
            app.cfg.theme.accent = Some(hex);
        } else {
            app.cfg.theme.accent = None;
        }
    });

    accessibility_card(app, ui);

    if app.cfg.default_shell_active() {
        background_card(ui);
        card(ui, "Lock screen", |ui| {
            row(ui, "Arrange the lock screen", "The blurred desktop with the clock, date, greeting, password field and widgets: shown full screen, drag them where you want them.", true, |ui| {
                if primary_button(ui, "Arrange...").clicked() {
                    let _ = std::process::Command::new("oxide-ctl").args(["ipc", "shell", "editLock"]).spawn();
                }
            });
        });
    } else {
        card(ui, "Background", |ui| {
            row_full(ui, None, "Wallpaper", "Your own shell draws the wallpaper. Pick \"From wallpaper\" above and the colors follow it.", "", true, |_| {});
        });
    }

    card(ui, "Apps", |ui| {
        toggle_row(
            ui,
            "Terminal follows theme",
            "Writes kitty-theme.conf and includes it from kitty.conf. Open kitty windows update right away.",
            false,
            &mut app.cfg.theme.kitty,
        );
        row_full(ui, None, "Window borders", "Set the focused and unfocused border colors from this palette.", "", true, |ui| {
            if ghost_button(ui, "Match theme").clicked() {
                let p = theme::palette(&app.cfg.theme);
                app.cfg.general.active_border = p.border.clone();
                app.cfg.general.inactive_border = p.border_inactive.clone();
            }
        });
    });

    let dragging = ui.input(|i| i.pointer.any_down());
    if app.cfg.theme != before {
        app.theme_pending = true;
        let t = &app.cfg.theme;
        if t.preset != before.preset || t.mode != before.mode || t.accent != before.accent {
            // a new look carries the window borders along
            let p = theme::palette(t);
            app.cfg.general.active_border = p.border;
            app.cfg.general.inactive_border = p.border_inactive;
        }
    }
    if app.theme_pending && !dragging {
        app.theme_pending = false;
        if let Err(e) = theme::write_all(&app.cfg.theme) {
            app.say(format!("Could not write theme files: {e}"));
        }
    }
    ui.add_space(8.0);
    ui.label(RichText::new("The shell reads the theme live. Other apps keep their own themes.").color(MUTED()).size(12.0));
}

/// High contrast, text size and reduced motion in one place.
fn accessibility_card(app: &mut App, ui: &mut Ui) {
    card(ui, "Accessibility", |ui| {
        let mut hc = app.cfg.theme.high_contrast();
        toggle_row(
            ui,
            "High contrast",
            "Black and white with one strong accent, so all text is easy to read. Turning it off brings back your previous palette.",
            false,
            &mut hc,
        );
        if hc != app.cfg.theme.high_contrast() {
            app.cfg.theme.set_high_contrast(hc);
            if hc {
                // the palette's own accent is the one that is checked for contrast
                app.cfg.theme.accent = None;
            }
        }
        // percent on the slider, a factor in the config
        let mut pct = (theme::clamp_text_scale(app.cfg.theme.text_scale) * 100.0).round() as i64;
        let old = pct;
        slider_row(ui, "Text size", "Makes the text in the bar, launcher and panels bigger or smaller. 100 % is normal.", false, &mut pct, 80..=160, " %");
        if pct != old {
            app.cfg.theme.text_scale = theme::clamp_text_scale(pct as f64 / 100.0);
        }
        // the same switch as Animations > Enabled, inverted
        let mut reduce = !app.cfg.animations.enabled;
        toggle_row(
            ui,
            "Reduce motion",
            "Windows, panels and workspaces change without moving or zooming. The same switch as Animations, in reverse.",
            false,
            &mut reduce,
        );
        app.cfg.animations.enabled = !reduce;
        let a = &mut app.cfg.accessibility;
        toggle_row(
            ui,
            "Sticky keys",
            "Press Shift, Ctrl, Alt or Super and let go: it stays on for the next key, so shortcuts need one finger. Press it twice to keep it on, a third time to turn it off. The bar shows which ones are on.",
            false,
            &mut a.sticky_keys,
        );
        let mut slow = a.slow_keys_ms as i64;
        slider_row(ui, "Slow keys", "A key counts only after it is held this long, so brushing a key types nothing. 0 is off.", false, &mut slow, 0..=1000, " ms");
        a.slow_keys_ms = slow.clamp(0, 1000) as u32;
        let mut bounce = a.bounce_keys_ms as i64;
        slider_row(ui, "Bounce keys", "A key pressed again this soon after it was let go is ignored, for hands that tremble. 0 is off.", false, &mut bounce, 0..=1000, " ms");
        a.bounce_keys_ms = bounce.clamp(0, 1000) as u32;
        let mut step = oxide_config::zoom::clamp_step(a.zoom_step);
        slider_row(
            ui,
            "Zoom step",
            "How much the screen magnifier zooms per press of Super+Alt+= / Super+Alt+- (or per notch of Super+Ctrl+scroll). It follows the pointer, up to 8x; Super+0 turns it off.",
            false,
            &mut step,
            0.1..=2.0,
            "x",
        );
        a.zoom_step = (step * 10.0).round() / 10.0;
        toggle_row(
            ui,
            "Middle-click paste",
            "Clicking the middle mouse button (or the wheel) pastes the text you last selected. Off: apps started from now on do not get it at all, apps already open no longer receive it.",
            true,
            &mut a.middle_click_paste,
        );
    });
}

fn wallpaper_path() -> std::path::PathBuf {
    oxide_config::Config::path().with_file_name("wallpaper.json")
}

/// Desktop background: one of the bundled photos, the themed logo, your own picture or one color.
/// Written to wallpaper.json, which the shell watches.
fn background_card(ui: &mut Ui) {
    // (only reached when the bundled shell runs)
    let mut v: serde_json::Value = std::fs::read_to_string(wallpaper_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    let before = v.clone();
    card(ui, "Background", |ui| {
        let mut mode = v["mode"].as_str().unwrap_or("photo").to_string();
        if mode == "scene1" || mode == "scene2" {
            mode = "photo".into();
        }
        choice_row(
            ui,
            "Desktop background",
            "Photos are real pictures. Logo is the Oxide tiles in your palette.",
            mode == "photo",
            &mut mode,
            &[("photo".to_string(), "Photo"), ("theme".to_string(), "Logo"), ("image".to_string(), "Picture"), ("slideshow".to_string(), "Slideshow"), ("color".to_string(), "Color")],
        );
        v["mode"] = serde_json::json!(mode);
        if mode == "photo" {
            let mut cur = v["photo"].as_str().unwrap_or("dolomites").to_string();
            photo_grid(ui, &mut cur);
            v["photo"] = serde_json::json!(cur);
        } else if mode == "image" {
            let mut path = v["path"].as_str().unwrap_or("").to_string();
            text_row(ui, "Picture", "Full path to a jpg or png.", false, &mut path, "/home/you/Pictures/wall.jpg");
            v["path"] = serde_json::json!(path);
            let mut fit = v["fit"].as_str().unwrap_or("fill").to_string();
            choice_row(ui, "Fit", "", true, &mut fit, &[("fill".to_string(), "Fill"), ("fit".to_string(), "Fit"), ("center".to_string(), "Center")]);
            v["fit"] = serde_json::json!(fit);
        } else if mode == "slideshow" {
            let mut folder = v["folder"].as_str().unwrap_or("").to_string();
            text_row(ui, "Folder", "The jpg and png pictures in it take turns.", false, &mut folder, "/home/you/Pictures/walls");
            v["folder"] = serde_json::json!(folder);
            let mut every = v["interval"].as_u64().unwrap_or(600).to_string();
            choice_row(ui, "Change every", "", false, &mut every, &[("60".to_string(), "1 min"), ("600".to_string(), "10 min"), ("3600".to_string(), "1 hour"), ("21600".to_string(), "6 hours")]);
            v["interval"] = serde_json::json!(every.parse::<u64>().unwrap_or(600));
            let mut shuffle = v["shuffle"].as_bool().unwrap_or(false);
            toggle_row(ui, "Shuffle", "", false, &mut shuffle);
            v["shuffle"] = serde_json::json!(shuffle);
            let mut fit = v["fit"].as_str().unwrap_or("fill").to_string();
            choice_row(ui, "Fit", "", true, &mut fit, &[("fill".to_string(), "Fill"), ("fit".to_string(), "Fit"), ("center".to_string(), "Center")]);
            v["fit"] = serde_json::json!(fit);
        } else if mode == "color" {
            let mut c = v["color"].as_str().unwrap_or("#1b1917").to_string();
            color_row(ui, "Color", "", true, &mut c, false);
            v["color"] = serde_json::json!(c);
        }
    });
    if v != before {
        let _ = std::fs::write(wallpaper_path(), serde_json::to_string_pretty(&v).unwrap_or_default());
    }
}

/// Thumbnails of the photos; the chosen one gets the accent outline.
fn photo_grid(ui: &mut Ui, current: &mut String) {
    let names = oxide_config::wallpaper_names();
    if names.is_empty() {
        crate::pages::note(ui, "No photos found. Run the installer again, or drop jpg files into ~/.local/share/oxide/wallpapers.");
        return;
    }
    let dirs = oxide_config::wallpaper_dirs();
    let find = |n: &str, sub: &str| -> Option<std::path::PathBuf> {
        for d in &dirs {
            for ext in ["jpg", "jpeg", "png"] {
                let p = d.join(sub).join(format!("{n}.{ext}"));
                if p.exists() {
                    return Some(p);
                }
            }
        }
        None
    };
    ui.add_space(6.0);
    let cols = 4usize;
    let gap = 10.0;
    let w = ((ui.available_width() - 28.0 - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let h = (w * 9.0 / 16.0).round();
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        ui.vertical(|ui| {
            for row in names.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for n in row {
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                        let selected = n == current;
                        let hov = tween(ui.ctx(), resp.id.with("hov"), if resp.hovered() { 1.0 } else { 0.0 }, 0.12);
                        let sel = tween(ui.ctx(), resp.id.with("sel"), if selected { 1.0 } else { 0.0 }, 0.16);
                        let uri = find(n, "thumbs").or_else(|| find(n, "")).map(|p| format!("file://{}", p.display()));
                        let r = radius(6);
                        if let Some(uri) = uri {
                            egui::Image::new(uri).fit_to_exact_size(rect.size()).corner_radius(r).paint_at(ui, rect);
                        } else {
                            ui.painter().rect_filled(rect, r, FIELD());
                        }
                        ui.painter().rect_filled(rect, r, egui::Color32::from_black_alpha((60.0 * (1.0 - hov) * (1.0 - sel)) as u8));
                        ui.painter().rect_stroke(rect, r, Stroke::new(1.0 + 1.5 * sel, lerp_color(BORDER(), ACCENT(), sel)), egui::StrokeKind::Inside);
                        let label = title(&n.replace('-', " "));
                        ui.painter().text(rect.left_bottom() + vec2(8.0, -7.0), Align2::LEFT_BOTTOM, label, FontId::proportional(12.0), egui::Color32::WHITE);
                        if resp.clicked() {
                            *current = n.clone();
                        }
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    }
                });
                ui.add_space(gap);
            }
        });
    });
}

/// The two styles as picture cards, each drawn in its own colors: a little bar, a card and a button.
fn style_cards(ui: &mut Ui, theme: &oxide_config::theme::ThemeCfg, style: &mut String) {
    use eframe::egui::{vec2, Pos2, Rect, Sense, Stroke};
    let gap = 12.0;
    let w = ((ui.available_width() - 12.0 - gap) / 2.0).floor();
    let h = 190.0;
    let hex = |s: &str| crate::widgets::parse_hex(s);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (key, name, help) in [
            ("oxide", "Oxide", "Flat and calm, crisp corners."),
            ("expressive", "Material Expressive", "Tonal colors, big round shapes, springy motion."),
        ] {
            let pal = oxide_config::theme::palette(&oxide_config::theme::ThemeCfg { style: key.into(), ..theme.clone() });
            let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
            if resp.clicked() {
                *style = key.to_string();
            }
            let resp = resp.on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
            let sel = tween(ui.ctx(), resp.id, (style.as_str() == key) as u8 as f32, 0.18);
            let hov = tween(ui.ctx(), resp.id.with("h"), resp.hovered() as u8 as f32, 0.12);
            let p = ui.painter();
            let r = if expressive() { egui::CornerRadius::same(20) } else { radius(8) };
            p.rect_filled(rect, r, lerp_color(lerp_color(CARD(), CARD_HOVER(), hov), lerp_color(CARD(), ACCENT(), 0.10), sel));
            p.rect_stroke(rect, r, Stroke::new(1.0 + sel, lerp_color(BORDER(), ACCENT(), sel)), eframe::egui::StrokeKind::Inside);
            // the preview: a desktop in the style's own colors
            let pic = Rect::from_min_max(rect.min + vec2(14.0, 14.0), Pos2::new(rect.right() - 14.0, rect.top() + 112.0));
            let round = key == "expressive";
            let rr = |v: f32| if round { v } else { (v * 0.35).round() };
            p.rect_filled(pic, rr(14.0), hex(&pal.bg));
            // bar: one strip, or floating pills
            if round {
                let y = pic.top() + 8.0;
                for (x0, x1, c) in [(0.04, 0.30, &pal.surface_high), (0.38, 0.62, &pal.container), (0.70, 0.96, &pal.surface_high)] {
                    let b = Rect::from_min_max(Pos2::new(eframe::egui::lerp(pic.left()..=pic.right(), x0), y), Pos2::new(eframe::egui::lerp(pic.left()..=pic.right(), x1), y + 14.0));
                    p.rect_filled(b, 7.0, hex(c));
                }
                p.circle_filled(Pos2::new(eframe::egui::lerp(pic.left()..=pic.right(), 0.08), y + 7.0), 3.5, hex(&pal.accent));
                p.rect_filled(Rect::from_min_size(Pos2::new(eframe::egui::lerp(pic.left()..=pic.right(), 0.12), y + 4.0), vec2(14.0, 6.0)), 3.0, hex(&pal.accent));
            } else {
                let b = Rect::from_min_max(pic.min, Pos2::new(pic.right(), pic.top() + 14.0));
                p.rect_filled(b, eframe::egui::CornerRadius { nw: rr(14.0) as u8, ne: rr(14.0) as u8, sw: 0, se: 0 }, hex(&pal.surface));
                p.rect_filled(Rect::from_min_size(b.min + vec2(8.0, 4.0), vec2(6.0, 6.0)), 1.0, hex(&pal.accent));
            }
            // a window with a card, a switch and a button inside
            let win = Rect::from_min_max(Pos2::new(pic.left() + 10.0, pic.top() + 30.0), Pos2::new(pic.right() - 10.0, pic.bottom() - 8.0));
            p.rect_filled(win, rr(16.0), hex(&pal.surface));
            let line = |y: f32, wfrac: f32, c: &str| {
                p.rect_filled(Rect::from_min_size(Pos2::new(win.left() + 10.0, win.top() + y), vec2((win.width() - 20.0) * wfrac, 5.0)), 2.5, hex(c));
            };
            line(12.0, 0.45, &pal.text);
            line(24.0, 0.7, &pal.muted);
            let btn = Rect::from_min_size(Pos2::new(win.left() + 10.0, win.bottom() - 24.0), vec2(56.0, 16.0));
            p.rect_filled(btn, rr(8.0), hex(&pal.accent));
            let tonal = Rect::from_min_size(Pos2::new(btn.right() + 6.0, btn.top()), vec2(46.0, 16.0));
            p.rect_filled(tonal, rr(8.0), hex(&pal.container));
            let sw = Rect::from_min_size(Pos2::new(win.right() - 40.0, win.top() + 10.0), vec2(28.0, 14.0));
            p.rect_filled(sw, rr(7.0), hex(&pal.accent));
            p.circle_filled(Pos2::new(sw.right() - 7.0, sw.center().y), if round { 5.0 } else { 4.0 }, hex(&pal.ink));
            p.text(Pos2::new(rect.left() + 16.0, rect.top() + 126.0), eframe::egui::Align2::LEFT_TOP, name, eframe::egui::FontId::new(14.0, crate::theme::medium()), TEXT());
            p.galley(Pos2::new(rect.left() + 16.0, rect.top() + 148.0), crate::widgets::wrapped_galley(ui, help, eframe::egui::FontId::proportional(12.5), MUTED(), rect.width() - 28.0, 2), MUTED());
        }
    });
}
