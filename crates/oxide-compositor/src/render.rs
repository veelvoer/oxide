//! Backend-independent construction of the element list for one output.
use std::{sync::Mutex, time::Duration};

use oxide_config::parse_color;
use smithay::{
    backend::renderer::{
        element::{
            memory::MemoryRenderBufferRenderElement,
            solid::SolidColorRenderElement,
            texture::TextureRenderElement,
            surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
            utils::{CropRenderElement, Relocate, RelocateRenderElement, RescaleRenderElement},
            AsRenderElements, Element, Id, Kind,
        },
        gles::{element::PixelShaderElement, GlesRenderer, GlesTexture},
        Renderer, Texture,
    },
    desktop::{layer_map_for_output, Window},
    input::pointer::{CursorImageAttributes, CursorImageStatus},
    output::Output,
    render_elements,
    utils::{IsAlive, Logical, Physical, Point, Rectangle, Scale, Transform},
    wayland::{compositor::with_states, shell::wlr_layer::Layer},
};

use crate::{
    anim::{popin_scale, progress},
    shaders::{uniform_2f, uniform_4f, uniform_f, ClippedSurface, ClippedTexture},
    state::Oxide,
};

static CLEAR_RGB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x0011111a);

/// Background where nothing is drawn (before the shell's wallpaper is up, or when it restarts): the theme's color.
pub fn clear() -> [f32; 4] {
    let v = CLEAR_RGB.load(std::sync::atomic::Ordering::Relaxed);
    [((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0, 1.0]
}

pub fn set_clear(hex: &str) {
    if let Some(c) = oxide_config::parse_color(hex) {
        let b = |x: f32| (x * 255.0).round() as u32;
        CLEAR_RGB.store((b(c[0]) << 16) | (b(c[1]) << 8) | b(c[2]), std::sync::atomic::Ordering::Relaxed);
    }
}

render_elements! {
    pub OxideElement<=GlesRenderer>;
    Solid = SolidColorRenderElement,
    Cursor = MemoryRenderBufferRenderElement<GlesRenderer>,
    Surface = WaylandSurfaceRenderElement<GlesRenderer>,
    Clipped = ClippedSurface,
    Rescaled = RelocateRenderElement<RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>>,
    RescaledClip = RelocateRenderElement<RescaleRenderElement<ClippedSurface>>,
    Moved = RelocateRenderElement<Surf>,
    MovedClip = RelocateRenderElement<ClippedSurface>,
    ClippedTex = ClippedTexture,
    Tex = TextureRenderElement<GlesTexture>,
    Pixel = PixelShaderElement,
}

render_elements! {
    /// What a backend draws for one output: the element list as built, or all of it magnified (screen zoom).
    pub OutputElement<=GlesRenderer>;
    Plain = OxideElement,
    Zoomed = CropRenderElement<RescaleRenderElement<OxideElement>>,
}

/// An element of another output, scaled and moved into place on the screen that mirrors it.
pub type MirrorElement = CropRenderElement<RelocateRenderElement<RescaleRenderElement<OutputElement>>>;

type Surf = WaylandSurfaceRenderElement<GlesRenderer>;

/// Blur is drawn under windows that are translucent (or that a rule asks for).
fn wants_blur(base_alpha: f32, rule: Option<bool>) -> bool {
    match rule {
        Some(b) => b,
        None => base_alpha < 0.999,
    }
}

fn premul(c: [f32; 4], a: f32) -> [f32; 4] {
    let a = c[3] * a;
    [c[0] * a, c[1] * a, c[2] * a, a]
}

impl Oxide {
    /// Elements for `output`, topmost first, with the screen magnifier applied.
    ///
    /// The zoom is a transform of the finished list rather than an offscreen pass: every element (cursor included) is
    /// wrapped in a `RescaleRenderElement` that scales its geometry, damage and opaque regions by the factor around
    /// the focus point (the pointer, see `oxide_config::zoom`), then cropped to the output. The backends keep drawing
    /// an ordinary element list, so winit, DRM (planes, the cursor plane falling back to the primary one when the
    /// magnified cursor is too big) and screencopy all work unchanged, there is no extra full-screen copy per frame,
    /// and the damage tracker still sees per-element ids: a change inside a window damages only its magnified area,
    /// and a pan or zoom change moves every element, which damages the whole output (as it must).
    pub fn build_elements(&mut self, renderer: &mut GlesRenderer, output: &Output) -> Vec<OutputElement> {
        let els = self.build_elements_unzoomed(renderer, output);
        let z = self.zoom_of(output);
        let geo = self.space.output_geometry(output);
        let (Some(geo), true, false) = (geo, oxide_config::zoom::is_on(z), self.sampling_bg) else {
            return els.into_iter().map(OutputElement::from).collect();
        };
        let scale = Scale::from(output.current_scale().fractional_scale());
        let p = self.pointer.current_location() - geo.loc.to_f64();
        let f = oxide_config::zoom::focus((p.x, p.y), (geo.size.w as f64, geo.size.h as f64));
        let origin: Point<i32, Physical> = Point::<f64, Logical>::from(f).to_physical(scale).to_i32_round();
        let crop: Rectangle<i32, Physical> = Rectangle::new((0, 0).into(), geo.size.to_physical_precise_round(scale));
        els.into_iter()
            .filter_map(|e| CropRenderElement::from_element(RescaleRenderElement::from_element(e, origin, z), scale, crop))
            .map(OutputElement::from)
            .collect()
    }

    /// What the mirroring screen `mirror` draws: the finished picture of `source`, fitted without distortion.
    ///
    /// The same kind of transform as the zoom. The elements ask for their geometry with the scale of the output they
    /// are drawn on, so the mirror takes over the source's scale (no client sees it: a mirror has no wl_output).
    pub fn mirror_elements(&mut self, renderer: &mut GlesRenderer, source: &Output, mirror: &Output) -> Vec<MirrorElement> {
        let (Some(src), Some(dst)) = (source.current_mode(), mirror.current_mode()) else { return vec![] };
        let factor = source.current_scale().fractional_scale();
        if (mirror.current_scale().fractional_scale() - factor).abs() > f64::EPSILON {
            mirror.change_current_state(None, None, Some(smithay::output::Scale::Fractional(factor)), None);
        }
        let scale = Scale::from(factor);
        let (f, x, y, w, h) = oxide_config::displays::letterbox((src.size.w, src.size.h), (dst.size.w, dst.size.h));
        // windows reach past the edge of the source; they must not reach into the bars
        let picture: Rectangle<i32, Physical> = Rectangle::new((x, y).into(), (w, h).into());
        self.build_elements(renderer, source)
            .into_iter()
            .filter_map(|e| {
                let e = RescaleRenderElement::from_element(e, (0, 0).into(), f);
                CropRenderElement::from_element(RelocateRenderElement::from_element(e, (x, y), Relocate::Relative), scale, picture)
            })
            .collect()
    }

    /// Elements for `output`, topmost first: cursor, upper layers, windows, lower layers.
    fn build_elements_unzoomed(&mut self, renderer: &mut GlesRenderer, output: &Output) -> Vec<OxideElement> {
        // animations advance to the moment of this frame, so a frame never repeats the last one (the timer alone beats against the screen)
        if self.animations_running() {
            self.tick_animations();
        }
        // telemetry borders that pulse keep frames coming (only while one does)
        if self.telemetry_animating() {
            self.dirty = true;
        }
        if !self.shaders_tried {
            self.shaders_tried = true;
            self.shaders = crate::shaders::Shaders::compile(renderer);
        }
        let mut out: Vec<OxideElement> = vec![];
        let Some(geo) = self.space.output_geometry(output) else { return out };
        let scale = Scale::from(output.current_scale().fractional_scale());

        if self.sampling_bg {
            let layer_map = layer_map_for_output(output);
            let mut els: Vec<OxideElement> = layer_map
                .layers()
                .rev()
                .filter(|l| l.layer() == Layer::Background)
                .filter_map(|l| layer_map.layer_geometry(l).map(|g| (g.loc, l)))
                .flat_map(|(loc, l)| AsRenderElements::<GlesRenderer>::render_elements::<Surf>(l, renderer, loc.to_physical_precise_round(scale), scale, 1.0))
                .map(OxideElement::from)
                .collect();
            self.wallpaper_elements(renderer, output, geo, &mut els);
            return els;
        }

        self.cursor_elements(renderer, output, geo, scale, &mut out);

        // night light: a warm tint over everything (not the cursor), fading in and out
        if self.night_level > 0.003 {
            if let Some(sh) = self.shaders.as_ref() {
                let a = 0.18 * self.night_level;
                out.push(
                    PixelShaderElement::new(
                        sh.fill.clone(),
                        Rectangle::new((0, 0).into(), geo.size),
                        None,
                        1.0,
                        vec![crate::shaders::uniform_f("radius", 0.0), crate::shaders::uniform_f("border", 0.0), crate::shaders::uniform_4f("color", [1.0 * a, 0.52 * a, 0.12 * a, a])],
                        Kind::Unspecified,
                    )
                    .into(),
                );
            }
        }

        if self.locked() {
            // only the lock surface (or black) is visible while locked
            if let Some(ls) = self.lock_surface_for(output) {
                let els: Vec<Surf> =
                    render_elements_from_surface_tree(renderer, ls.wl_surface(), (0, 0), scale, 1.0, Kind::Unspecified);
                out.extend(els.into_iter().map(OxideElement::from));
            }
            return out;
        }

        // the overview replaces windows and the bar; the wallpaper stays behind it
        if let Some(mi) = self.monitors.iter().position(|m| &m.output == output).filter(|&mi| self.overview_active_on(mi)) {
            self.overview_elements(renderer, mi, scale, &mut out);
            let layer_map = layer_map_for_output(output);
            out.extend(
                layer_map
                    .layers()
                    .rev()
                    .filter(|l| matches!(l.layer(), Layer::Background | Layer::Bottom))
                    .filter_map(|l| layer_map.layer_geometry(l).map(|g| (g.loc, l)))
                    .flat_map(|(loc, l)| AsRenderElements::<GlesRenderer>::render_elements::<Surf>(l, renderer, loc.to_physical_precise_round(scale), scale, 1.0))
                    .map(OxideElement::from),
            );
            self.wallpaper_elements(renderer, output, geo, &mut out);
            return out;
        }

        // the candidate window of an input method (typing Chinese, Japanese ...): over everything but the cursor
        for (surface, loc) in self.im_popup_places() {
            let p: Point<i32, Physical> = Point::from(((loc.x - geo.loc.x) as f64 * scale.x, (loc.y - geo.loc.y) as f64 * scale.y)).to_i32_round();
            let els: Vec<Surf> = render_elements_from_surface_tree(renderer, &surface, p, scale, 1.0, Kind::Unspecified);
            out.extend(els.into_iter().map(OxideElement::from));
        }
        let layer_map = layer_map_for_output(output);
        let fullscreen = self.fullscreen_on(output);
        let layer_els = |renderer: &mut GlesRenderer, upper: bool| -> Vec<OxideElement> {
            layer_map
                .layers()
                .rev()
                .filter(|l| matches!(l.layer(), Layer::Overlay | Layer::Top) == upper)
                // the bar lives on the top layer: it steps aside for a fullscreen window (popups stay)
                .filter(|l| !(fullscreen.is_some() && l.layer() == Layer::Top))
                .filter_map(|l| layer_map.layer_geometry(l).map(|g| (g.loc, l)))
                .flat_map(|(loc, l)| {
                    AsRenderElements::<GlesRenderer>::render_elements::<Surf>(
                        l,
                        renderer,
                        loc.to_physical_precise_round(scale),
                        scale,
                        1.0,
                    )
                })
                .map(OxideElement::from)
                .collect()
        };
        out.extend(layer_els(renderer, true));
        drop(layer_map);

        // X11 menus and tooltips sit above ordinary windows
        for w in self.or_windows.iter().rev() {
            let Some(x) = w.x11_surface() else { continue };
            let loc = x.geometry().loc - w.geometry().loc - geo.loc;
            let els: Vec<Surf> = w.render_elements(renderer, loc.to_physical_precise_round(scale), scale, 1.0);
            out.extend(els.into_iter().map(OxideElement::from));
        }

        let layer_map = layer_map_for_output(output);
        let lower: Vec<OxideElement> = layer_map
            .layers()
            .rev()
            .filter(|l| matches!(l.layer(), Layer::Background | Layer::Bottom))
            .filter_map(|l| layer_map.layer_geometry(l).map(|g| (g.loc, l)))
            .flat_map(|(loc, l)| {
                AsRenderElements::<GlesRenderer>::render_elements::<Surf>(
                    l,
                    renderer,
                    loc.to_physical_precise_round(scale),
                    scale,
                    1.0,
                )
            })
            .map(OxideElement::from)
            .collect();
        let list = self.render_list(output);
        self.closing_elements(renderer, output, geo, scale, &mut out);
        let blur_tex = self.update_blur(renderer, output, &lower);
        // a scratchpad group sits above a dimmed workspace
        let overlay = self.monitors.iter().find(|m| &m.output == output).and_then(|m| m.overlay);
        let mut scrim_done = overlay.is_none();
        // where a dragged window would land (floating mode)
        if let (Some(r), Some(sh)) = (self.snap_preview, self.shaders.as_ref()) {
            if geo.overlaps(r) {
                let ac = oxide_config::parse_color(&oxide_config::theme::palette(&self.config.theme).accent).unwrap_or([0.5, 0.6, 1.0, 1.0]);
                let radius = (self.config.decoration.rounding.max(0) as f32 + 2.0) * scale.x as f32;
                for (border, a) in [(0.0f32, 0.16f32), (2.5 * scale.x as f32, 0.9)] {
                    out.push(PixelShaderElement::new(sh.fill.clone(), r, None, 1.0, vec![crate::shaders::uniform_f("radius", radius), crate::shaders::uniform_f("border", border), crate::shaders::uniform_4f("color", [ac[0] * a, ac[1] * a, ac[2] * a, a])], Kind::Unspecified).into());
                }
            }
        }
        for (wi, dx) in list.into_iter().rev() {
            if !scrim_done && Some(self.wins[wi].ws) != overlay {
                scrim_done = true;
                self.scrim.update(geo.size, [0.0, 0.0, 0.0, 0.38]);
                out.push(SolidColorRenderElement::from_buffer(&self.scrim, (0, 0), scale, 1.0, Kind::Unspecified).into());
            }
            // a tabbed group's strip of tabs sits above its shown member
            self.tab_bar_elements(wi, dx, geo, scale, &mut out);
            self.window_elements(renderer, wi, dx, geo, scale, blur_tex.as_ref(), &mut out);
        }
        if !scrim_done {
            self.scrim.update(geo.size, [0.0, 0.0, 0.0, 0.38]);
            out.push(SolidColorRenderElement::from_buffer(&self.scrim, (0, 0), scale, 1.0, Kind::Unspecified).into());
        }
        let _ = fullscreen;

        out.extend(lower);
        self.wallpaper_elements(renderer, output, geo, &mut out);
        out
    }

    /// Oxide's own wallpaper, the lowest thing on the output (while the bundled shell runs; the other shells bring their own).
    pub fn wallpaper_elements(&mut self, renderer: &mut GlesRenderer, output: &Output, geo: Rectangle<i32, Logical>, out: &mut Vec<OxideElement>) {
        if !self.native_wallpaper() {
            return;
        }
        let Some(mode) = output.current_mode() else { return };
        let bg = oxide_config::parse_color(&oxide_config::theme::palette(&self.config.theme).bg).map_or([17, 17, 26], |c| [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8]);
        let w = self.wallpaper.get_or_insert_with(crate::wallpaper::Wallpaper::new);
        w.instant = !self.config.animations.enabled;
        w.elements(renderer, &output.name(), (mode.size.w as u32, mode.size.h as u32), (geo.size.w, geo.size.h), bg, out);
        if w.fading() {
            self.dirty = true;
        }
    }

    /// The bundled shell draws no wallpaper of its own: the compositor does.
    pub fn native_wallpaper(&self) -> bool {
        self.config.default_shell_active()
    }

    pub fn wallpaper_watch_start(&mut self) {
        let _ = self.loop_handle.insert_source(smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_millis(250)), |_, _, state| {
            if state.native_wallpaper() {
                if let Some(w) = state.wallpaper.as_mut() {
                    if w.poll() {
                        state.dirty = true;
                    }
                }
            }
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(std::time::Duration::from_millis(250))
        });
    }

    /// Refresh the blurred background of `output` if any visible window wants blur.
    fn update_blur(&mut self, renderer: &mut GlesRenderer, output: &Output, lower: &[OxideElement]) -> Option<GlesTexture> {
        let name = output.name();
        let dec = self.config.decoration.clone();
        let bsh = self.shaders.as_ref()?.blur.clone();
        let need = dec.blur.enabled
            && bsh.is_some()
            && self.wins.iter().any(|w| {
                let shown = self.monitors.iter().any(|m| &m.output == output && m.ws == w.ws);
                let base = if self.focus.as_ref() == Some(&w.window) { dec.active_opacity } else { dec.inactive_opacity };
                shown && wants_blur(base * w.opacity.unwrap_or(1.0), w.blur)
            });
        if !need {
            self.blurs.remove(&name);
            return None;
        }
        let bsh = bsh?;
        let size = output.current_mode()?.size;
        let scale = output.current_scale().fractional_scale();
        let passes = dec.blur.passes.clamp(1, 6);
        let stale = self.blurs.get(&name).map_or(true, |b| b.size != size || b.passes != passes);
        if stale {
            let b = crate::blur::Blur::new(renderer, size, passes, scale)?;
            self.blurs.insert(name.clone(), b);
        }
        let offset = (dec.blur.size as f32 / 2.0).max(1.0);
        let blur = self.blurs.get_mut(&name)?;
        if blur.update(renderer, lower, &bsh.down, &bsh.up, offset, clear()) {
            for w in &mut self.wins {
                w.blur_id = Id::new();
            }
        }
        Some(blur.texture())
    }

    pub fn fullscreen_on(&self, output: &Output) -> Option<usize> {
        let m = self.monitors.iter().find(|m| &m.output == output)?;
        self.wins.iter().position(|w| w.fullscreen && w.ws == m.ws && w.visible)
    }

    /// Windows to draw on `output`, bottom to top, with their horizontal slide offset in logical px.
    fn render_list(&self, output: &Output) -> Vec<(usize, i32)> {
        let Some(mi) = self.monitors.iter().position(|m| &m.output == output) else { return vec![] };
        let width = self.space.output_geometry(output).map_or(0, |g| g.size.w);
        let slide = self.ws_anim.as_ref().filter(|a| a.mon == mi).map(|a| {
            let now: Duration = self.clock.now().into();
            let anims = &self.config.animations;
            let (p, _) = progress(anims, &anims.workspaces, now.saturating_sub(a.start).as_secs_f64() / a.slow());
            (a.dir, p, a.stops.clone())
        });
        let mut list = vec![];
        // the workspaces scroll past like the pages of a strip: workspace k of the trip is at (k - position) screens from here
        // (position runs from 0 to the number of steps; it may overshoot with springs)
        let mut new_off = 0;
        if let Some((dir, e, stops)) = &slide {
            let steps = (stops.len().max(2) - 1) as f64;
            let pos = e * steps;
            for (k, ws) in stops.iter().enumerate().take(stops.len() - 1) {
                let off = (*dir as f64 * (k as f64 - pos) * width as f64) as i32;
                // far off the screen: not drawn
                if off.abs() > width + 40 {
                    continue;
                }
                for (i, w) in self.wins.iter().enumerate() {
                    if w.ws == *ws && !w.visible && w.cur.w > 0.0 && !self.tabs.hidden(w.uid) {
                        list.push((i, off));
                    }
                }
            }
            new_off = (*dir as f64 * (steps - pos) * width as f64) as i32;
        }
        if slide.is_none() {
            if let Some(i) = self.fullscreen_on(output) {
                return vec![(i, 0)];
            }
        }
        for w in self.space.elements_for_output(output) {
            // a window that has not drawn at its size yet is mapped (it needs its output and frame callbacks to
            // draw at all) but not shown
            if let Some(i) = self.win_idx(w).filter(|&i| self.wins[i].held.is_none()) {
                list.push((i, new_off));
            }
        }
        list
    }

    fn cursor_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        geo: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        out: &mut Vec<OxideElement>,
    ) {
        let pos = self.pointer.current_location();
        if self.hide_cursor || self.pad_cursor_hidden || !geo.to_f64().contains(pos) {
            return;
        }
        if let CursorImageStatus::Surface(s) = &self.cursor_status {
            if !s.alive() {
                self.cursor_status = CursorImageStatus::default_named();
            }
        }
        let rel = pos - geo.loc.to_f64();
        self.cursor_only(renderer, output, scale, rel, out);
        // what is being dragged, under the pointer's arrow
        if let Some(icon) = self.dnd_icon.as_ref().filter(|s| s.alive()) {
            let loc = rel.to_physical(scale).to_i32_round();
            let els: Vec<Surf> = render_elements_from_surface_tree(renderer, icon, loc, scale, 1.0, Kind::Unspecified);
            out.extend(els.into_iter().map(OxideElement::from));
        }
    }

    fn cursor_only(&mut self, renderer: &mut GlesRenderer, output: &Output, scale: Scale<f64>, rel: Point<f64, Logical>, out: &mut Vec<OxideElement>) {
        match &self.cursor_status {
            CursorImageStatus::Hidden => {}
            CursorImageStatus::Named(icon) => {
                let now: Duration = self.clock.now().into();
                let s = output.current_scale().integer_scale().max(1) as u32;
                let frame = self.cursor.get(icon.name(), s, now);
                let hot = Point::from((frame.hotspot.0 as f64 / s as f64, frame.hotspot.1 as f64 / s as f64));
                let loc: Point<f64, Physical> = (rel - hot).to_physical(scale);
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer, loc, &frame.buffer, None, None, None, Kind::Cursor,
                ) {
                    out.push(e.into());
                }
            }
            CursorImageStatus::Surface(surface) => {
                let hotspot = with_states(surface, |s| {
                    s.data_map
                        .get::<Mutex<CursorImageAttributes>>()
                        .map(|a| a.lock().unwrap().hotspot)
                        .unwrap_or_default()
                });
                let loc = (rel - hotspot.to_f64()).to_physical(scale).to_i32_round();
                let els: Vec<Surf> = render_elements_from_surface_tree(renderer, surface, loc, scale, 1.0, Kind::Cursor);
                out.extend(els.into_iter().map(OxideElement::from));
            }
        }
    }

    /// Border gradient uniforms for the given mix (0 = inactive color, 1 = active gradient).
    fn border_uniforms(&self, mix: f32, fade: f32, radius: i32, b: i32, sig: Option<(crate::telemetry::Sig, std::time::Instant)>) -> Vec<smithay::backend::renderer::gles::Uniform<'static>> {
        let g = &self.config.general;
        // telemetry: which effect, its color, and the clock it runs on
        let (mode, phase, gcol, heat, hcol) = if self.config.decoration.telemetry {
            use crate::telemetry::Sig;
            let pal = oxide_config::theme::palette(&self.config.theme);
            let c = |h: &str| parse_color(h).unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let now = std::time::Instant::now();
            let clock: Duration = self.clock.now().into();
            // "Animate things: off": the same colors, held still (error at full strength, busy and call steady glows)
            let still = !self.config.animations.enabled;
            let (mode, col, phase) = match sig {
                Some((Sig::Error, _)) if still => (1.0, c(&pal.bad), std::f32::consts::PI / 10.0),
                Some((Sig::Busy, _)) if still => (3.0, c(&pal.accent_soft), std::f32::consts::PI / 3.2),
                Some((Sig::Call, _)) if still => (3.0, c(&pal.good), std::f32::consts::PI / 3.2),
                Some((Sig::Error, _)) => (1.0, c(&pal.bad), clock.as_secs_f32()),
                Some((Sig::Busy, _)) => (2.0, c(&pal.accent_soft), clock.as_secs_f32()),
                Some((Sig::Call, _)) => (3.0, c(&pal.good), clock.as_secs_f32()),
                Some((Sig::Ok, t)) => (4.0, c(&pal.good), now.duration_since(t).as_secs_f32()),
                _ => (0.0, [0.0; 4], 0.0),
            };
            let heat = ((self.cpu_load - 0.55) / 0.45).clamp(0.0, 1.0) * 0.6;
            (mode, phase, premul(col, fade), heat, premul(c(&pal.warn), fade))
        } else {
            (0.0, 0.0, [0.0; 4], 0.0, [0.0; 4])
        };
        let fix = |c: [f32; 4]| premul(c, fade);
        let cols: Vec<[f32; 4]> =
            g.active_border.iter().filter_map(|s| parse_color(s)).take(4).collect();
        let cols = if cols.is_empty() { vec![[1.0; 4]] } else { cols };
        let last = *cols.last().unwrap();
        let col = |i: usize| fix(*cols.get(i).unwrap_or(&last));
        vec![
            uniform_f("radius", radius as f32),
            uniform_f("border", b as f32),
            uniform_f("mixv", mix),
            uniform_f("angle", g.border_angle.to_radians()),
            uniform_f("ncols", cols.len() as f32),
            uniform_4f("c0", col(0)),
            uniform_4f("c1", col(1)),
            uniform_4f("c2", col(2)),
            uniform_4f("c3", col(3)),
            uniform_4f("inactive", fix(parse_color(&g.inactive_border).unwrap_or([0.3, 0.3, 0.4, 0.7]))),
            uniform_f("mode", mode),
            uniform_f("phase", phase),
            uniform_4f("gcol", gcol),
            uniform_f("heat", heat),
            uniform_4f("hcol", hcol),
        ]
    }

    /// Everything belonging to one window, topmost first: dim, surfaces, border, blur, shadow.
    fn window_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        wi: usize,
        dx: i32,
        ogeo: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        blur_tex: Option<&GlesTexture>,
        out: &mut Vec<OxideElement>,
    ) {
        let cfg = self.config.clone();
        let dec = &cfg.decoration;
        let focused = self.focus.as_ref() == Some(&self.wins[wi].window);
        let border_uniforms = {
            let w = &self.wins[wi];
            self.border_uniforms(w.border_mix, w.fade, if w.fullscreen { 0 } else { dec.rounding.max(0) }, if w.fullscreen { 0 } else { w.border }, w.signal)
        };
        let w = &mut self.wins[wi];
        let fullscreen = w.fullscreen;

        // `cur` is where the window is drawn now; `target` is where the client believes it is
        let outer = w.cur.rounded();
        let target = w.rect;
        let b = if fullscreen { 0 } else { w.border };
        let outer_loc: Point<i32, Logical> = (outer.loc.x + dx - ogeo.loc.x, outer.loc.y - ogeo.loc.y).into();
        let inner_loc: Point<i32, Logical> = (outer_loc.x + b, outer_loc.y + b).into();
        let inner_size: smithay::utils::Size<i32, Logical> = ((outer.size.w - 2 * b).max(1), (outer.size.h - 2 * b).max(1)).into();
        let radius = if fullscreen { 0 } else { dec.rounding.max(0) };

        let base = if focused { dec.active_opacity } else { dec.inactive_opacity };
        let alpha = (w.fade * base * w.opacity.unwrap_or(1.0)).clamp(0.0, 1.0);

        // dim overlay for unfocused windows
        if !focused && dec.dim_inactive > 0.0 && !fullscreen {
            w.dim.update((inner_size.w, inner_size.h), [0.0, 0.0, 0.0, dec.dim_inactive]);
            let loc: Point<i32, Physical> = inner_loc.to_physical_precise_round(scale);
            out.push(SolidColorRenderElement::from_buffer(&w.dim, loc, scale, w.fade, Kind::Unspecified).into());
        }

        // surfaces: rendered at their final place, then moved/stretched to the animated rect
        let window: Window = w.window.clone();
        let geo_off = window.geometry().loc;
        let t_inner_loc: Point<i32, Logical> = (target.loc.x + b - ogeo.loc.x, target.loc.y + b - ogeo.loc.y).into();
        let t_inner_size = ((target.size.w - 2 * b).max(1) as f64, (target.size.h - 2 * b).max(1) as f64);
        let render_loc: Point<i32, Physical> = (t_inner_loc - geo_off).to_physical_precise_round(scale);
        let origin: Point<i32, Physical> = t_inner_loc.to_physical_precise_round(scale);
        let shift: Point<i32, Physical> = (inner_loc - t_inner_loc).to_physical_precise_round(scale);
        let (sx, sy) = (inner_size.w as f64 / t_inner_size.0, inner_size.h as f64 / t_inner_size.1);
        let transformed = shift.x != 0 || shift.y != 0 || (sx - 1.0).abs() > 1e-4 || (sy - 1.0).abs() > 1e-4;
        // A window that grows (a neighbour closed): its content is at its final size already, so it is revealed (cropped to the
        // growing frame, the text keeps its size) instead of being shrunk into the frame and zooming out from a corner.
        let reveal = w.open.is_none() && transformed && sx <= 1.0 + 1e-4 && sy <= 1.0 + 1e-4 && (sx < 1.0 - 1e-4 || sy < 1.0 - 1e-4);
        let els: Vec<Surf> = window.render_elements(renderer, render_loc, scale, alpha);
        let root_id = crate::wm::surface_of(&window).map(|s| Id::from_wayland_resource(&s));
        let wg = window.geometry();
        let geo = (wg.loc.x as f32, wg.loc.y as f32, wg.size.w as f32, wg.size.h as f32);
        let inner_radius = (radius - b).max(0) as f32;
        let geo_reveal = (wg.loc.x as f32, wg.loc.y as f32, inner_size.w.min(wg.size.w) as f32, inner_size.h.min(wg.size.h) as f32);
        for e in els {
            let clip = match (&self.shaders, root_id.as_ref()) {
                (Some(sh), Some(rid)) if radius > 0 && e.id() == rid => Some(sh.clip.clone()),
                _ => None,
            };
            let wrap = |e| RelocateRenderElement::from_element(RescaleRenderElement::from_element(e, origin, Scale::from((sx, sy))), shift, Relocate::Relative);
            if reveal {
                match clip {
                    Some(p) => out.push(RelocateRenderElement::from_element(ClippedSurface::new(e, p, inner_radius, geo_reveal), shift, Relocate::Relative).into()),
                    None => out.push(RelocateRenderElement::from_element(e, shift, Relocate::Relative).into()),
                }
                continue;
            }
            match (clip, transformed) {
                (Some(p), false) => out.push(ClippedSurface::new(e, p, inner_radius, geo).into()),
                (Some(p), true) => out.push(wrap(ClippedSurface::new(e, p, inner_radius, geo)).into()),
                (None, false) => out.push(e.into()),
                (None, true) => out.push(RelocateRenderElement::from_element(RescaleRenderElement::from_element(e, origin, Scale::from((sx, sy))), shift, Relocate::Relative).into()),
            }
        }

        if fullscreen {
            return;
        }

        // border (gradient, fades between inactive and active color)
        if b > 0 {
            match &self.shaders {
                Some(sh) => {
                    let area = Rectangle::new(outer_loc, outer.size);
                    let key = (area, border_uniforms.iter().map(|u| format!("{:?}", u.value)).collect::<Vec<_>>());
                    match &mut w.border_el {
                        Some((el, k)) => {
                            el.resize(area, None);
                            if *k != key {
                                el.update_uniforms(border_uniforms);
                                *k = key;
                            }
                        }
                        None => {
                            let el = PixelShaderElement::new(sh.border.clone(), area, None, 1.0, border_uniforms, Kind::Unspecified);
                            w.border_el = Some((el, key));
                        }
                    }
                    if let Some((el, _)) = &w.border_el {
                        out.push(el.clone().into());
                    }
                }
                None => {
                    // shader failed to compile: plain four-strip border
                    let color = parse_color(if focused { cfg.general.active_border.first().map_or("#ffffff", |s| s.as_str()) } else { &cfg.general.inactive_border }).unwrap_or([1.0; 4]);
                    let (rw, rh) = (outer.size.w, outer.size.h);
                    let sizes = [(rw, b), (rw, b), (b, (rh - 2 * b).max(0)), (b, (rh - 2 * b).max(0))];
                    let locs = [
                        (outer_loc.x, outer_loc.y),
                        (outer_loc.x, outer_loc.y + rh - b),
                        (outer_loc.x, outer_loc.y + b),
                        (outer_loc.x + rw - b, outer_loc.y + b),
                    ];
                    for ((buf, size), (x, y)) in w.borders.iter_mut().zip(sizes).zip(locs) {
                        buf.update(size, color);
                        let loc: Point<i32, Physical> = Point::<i32, Logical>::from((x, y)).to_physical_precise_round(scale);
                        out.push(SolidColorRenderElement::from_buffer(buf, loc, scale, w.fade, Kind::Unspecified).into());
                    }
                }
            }
        }

        // blurred background (xray): sits under the window, over the shadow
        if let (Some(tex), Some(bsh)) = (blur_tex, self.shaders.as_ref().and_then(|s| s.blur.clone())) {
            let base_alpha = if focused { dec.active_opacity } else { dec.inactive_opacity } * w.opacity.unwrap_or(1.0);
            if wants_blur(base_alpha, w.blur) {
                let phys: Rectangle<i32, Physical> =
                    Rectangle::<i32, Logical>::new(inner_loc, inner_size).to_physical_precise_round(scale);
                let ts = tex.size();
                let full = ogeo.size.to_f64().to_physical(scale);
                let (rx, ry) = (ts.w as f64 / full.w, ts.h as f64 / full.h);
                let src_px = Rectangle::<f64, Logical>::new(
                    (phys.loc.x as f64 * rx, phys.loc.y as f64 * ry).into(),
                    (phys.size.w as f64 * rx, phys.size.h as f64 * ry).into(),
                );
                let uv_origin = ((src_px.loc.x / ts.w as f64) as f32, (src_px.loc.y / ts.h as f64) as f32);
                let uv_size = ((src_px.size.w / ts.w as f64) as f32, (src_px.size.h / ts.h as f64) as f32);
                let el = TextureRenderElement::from_static_texture(
                    w.blur_id.clone(),
                    renderer.context_id(),
                    phys.loc.to_f64(),
                    tex.clone(),
                    1,
                    Transform::Normal,
                    Some(w.fade),
                    Some(src_px),
                    Some(inner_size),
                    None,
                    Kind::Unspecified,
                );
                out.push(ClippedTexture::new(el, bsh.clip_sub.clone(), inner_radius, uv_origin, uv_size).into());
            }
        }

        // shadow
        if dec.shadow.enabled {
            if let Some(sh) = &self.shaders {
                let range = dec.shadow.range as i32;
                let area = Rectangle::new(
                    (outer_loc.x - range, outer_loc.y - range).into(),
                    (outer.size.w + 2 * range, outer.size.h + 2 * range).into(),
                );
                let col = premul(parse_color(&dec.shadow.color).unwrap_or([0.0, 0.0, 0.0, 0.5]), w.fade);
                let uniforms = vec![
                    uniform_2f("win_size", outer.size.w as f32, outer.size.h as f32),
                    uniform_f("radius", radius as f32),
                    uniform_f("range", range as f32),
                    uniform_4f("color", col),
                ];
                let key = (area, uniforms.iter().map(|u| format!("{:?}", u.value)).collect::<Vec<_>>());
                match &mut w.shadow_el {
                    Some((el, k)) => {
                        el.resize(area, None);
                        if *k != key {
                            el.update_uniforms(uniforms);
                            *k = key;
                        }
                    }
                    None => {
                        let el = PixelShaderElement::new(sh.shadow.clone(), area, None, 1.0, uniforms, Kind::Unspecified);
                        w.shadow_el = Some((el, key));
                    }
                }
                if let Some((el, _)) = &w.shadow_el {
                    out.push(el.clone().into());
                }
            }
        }
    }

    /// Windows that were just closed: fade and shrink their last frame.
    fn closing_elements(&mut self, renderer: &mut GlesRenderer, output: &Output, ogeo: Rectangle<i32, Logical>, scale: Scale<f64>, out: &mut Vec<OxideElement>) {
        let Some(sh) = self.shaders.clone() else { return };
        let Some(ws) = self.monitors.iter().find(|m| &m.output == output).map(|m| m.ws) else { return };
        let now: Duration = self.clock.now().into();
        let anims = self.config.animations.clone();
        let dec = self.config.decoration.clone();
        for c in &self.closing {
            if c.ws != ws {
                continue;
            }
            let e = now.saturating_sub(c.start).as_secs_f64();
            let (p, _) = progress(&anims, &anims.windows_out, e);
            let (f, _) = progress(&anims, &anims.fade_out, e);
            let fade = (1.0 - f).clamp(0.0, 1.0) as f32;
            let sc = popin_scale(&anims.windows_out.style).map_or(1.0, |s0| 1.0 - (1.0 - s0) * p);
            let outer = c.rect.scaled(sc).rounded();
            let b = c.border;
            let outer_loc: Point<i32, Logical> = (outer.loc.x - ogeo.loc.x, outer.loc.y - ogeo.loc.y).into();
            let inner_loc: Point<i32, Logical> = (outer_loc.x + b, outer_loc.y + b).into();
            let inner_size: smithay::utils::Size<i32, Logical> = ((outer.size.w - 2 * b).max(1), (outer.size.h - 2 * b).max(1)).into();
            let inner_radius = (c.radius - b).max(0) as f32;

            let phys_loc: Point<i32, Physical> = inner_loc.to_physical_precise_round(scale);
            let el = TextureRenderElement::from_static_texture(
                c.id.clone(),
                renderer.context_id(),
                phys_loc.to_f64(),
                c.texture.clone(),
                1,
                Transform::Normal,
                Some(fade * dec.inactive_opacity.max(0.3)),
                None,
                Some(inner_size),
                None,
                Kind::Unspecified,
            );
            if let Some(bsh) = &sh.blur {
                out.push(ClippedTexture::new(el, bsh.clip_sub.clone(), inner_radius, (0.0, 0.0), (1.0, 1.0)).into());
            }
            if b > 0 {
                let area = Rectangle::new(outer_loc, outer.size);
                let u = self.border_uniforms(c.border_mix, fade, c.radius, b, None);
                out.push(PixelShaderElement::new(sh.border.clone(), area, None, 1.0, u, Kind::Unspecified).into());
            }
            if dec.shadow.enabled {
                let range = dec.shadow.range as i32;
                let area = Rectangle::new(
                    (outer_loc.x - range, outer_loc.y - range).into(),
                    (outer.size.w + 2 * range, outer.size.h + 2 * range).into(),
                );
                let col = premul(parse_color(&dec.shadow.color).unwrap_or([0.0, 0.0, 0.0, 0.5]), fade);
                let u = vec![
                    uniform_2f("win_size", outer.size.w as f32, outer.size.h as f32),
                    uniform_f("radius", c.radius as f32),
                    uniform_f("range", range as f32),
                    uniform_4f("color", col),
                ];
                out.push(PixelShaderElement::new(sh.shadow.clone(), area, None, 1.0, u, Kind::Unspecified).into());
            }
        }
    }
}
