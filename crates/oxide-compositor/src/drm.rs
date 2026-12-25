//! Native backend: DRM/KMS output, libinput, libseat session (run from a TTY).
use std::{collections::HashMap, time::Duration};

use oxide_config::Config;
use smithay::{
    backend::{
        allocator::{
            format::FormatSet,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
            Fourcc,
        },
        drm::{
            compositor::FrameFlags,
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
            DrmDevice, DrmDeviceFd, DrmEvent, DrmNode,
        },
        egl::{context::ContextPriority, EGLContext, EGLDevice, EGLDisplay},
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{gles::GlesRenderer, ImportDma, ImportMemWl},
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{primary_gpu, UdevBackend, UdevEvent},
    },
    output::{Mode as WlMode, Output, PhysicalProperties},
    reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            EventLoop,
        },
        drm::control::{connector, crtc, Device as ControlDevice, ModeFlags, ModeTypeFlags},
        input::{DeviceCapability, Libinput},
        rustix::fs::OFlags,
        wayland_server::Display,
    },
    utils::{DeviceFd, Transform},
    wayland::dmabuf::DmabufFeedbackBuilder,
};
use oxide_config::displays::{self, pick_mode, roles, DisplayMode, Edid, Role};
use oxide_ipc::DisplayInfo;
use smithay_drm_extras::drm_scanner::DrmScanner;
use tracing::{debug, error, info, warn};

use crate::{
    render::{OutputElement, clear},
    state::Oxide,
};

const FORMATS: &[Fourcc] = &[Fourcc::Abgr2101010, Fourcc::Argb2101010, Fourcc::Abgr8888, Fourcc::Argb8888];

type OxDrmOutput =
    DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;
type OxManager =
    DrmOutputManager<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

/// A connected screen, whether it is in use or not.
struct Conn {
    handle: connector::Handle,
    crtc: crtc::Handle,
    name: String,
    edid: Edid,
    /// millimetres
    size: (i32, i32),
    subpixel: connector::SubPixel,
    modes: Vec<smithay::reexports::drm::control::Mode>,
    /// `modes` in the form the config and IPC use, in the same order
    list: Vec<DisplayMode>,
}

/// A screen that is lit.
struct OutData {
    output: Output,
    /// Shows the picture of the output with this name (then it is not one of `Oxide::monitors`).
    mirror_of: Option<String>,
    drm_output: OxDrmOutput,
    /// A frame was queued and the vblank has not arrived yet.
    in_flight: bool,
    /// Something changed while a frame was in flight.
    redraw: bool,
}

pub struct DrmData {
    pub session: LibSeatSession,
    node: DrmNode,
    pub renderer: GlesRenderer,
    manager: OxManager,
    scanner: DrmScanner,
    conns: Vec<Conn>,
    outputs: HashMap<crtc::Handle, OutData>,
    pub libinput: Libinput,
    pub devices: Vec<smithay::reexports::input::Device>,
}

pub fn run(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let mut event_loop: EventLoop<Oxide> = EventLoop::try_new()?;
    let display: Display<Oxide> = Display::new()?;
    let dh = display.handle();

    let (session, notifier) = LibSeatSession::new().map_err(|e| format!("cannot open session (seatd/logind): {e}"))?;
    let seat_name = session.seat();

    let gpu_path = std::env::var("OXIDE_DRM_DEVICE")
        .ok()
        .map(std::path::PathBuf::from)
        .or_else(|| primary_gpu(&seat_name).ok().flatten())
        .ok_or("no GPU found")?;
    let node = DrmNode::from_path(&gpu_path)?;
    info!("using GPU {}", gpu_path.display());

    let fd = session
        .clone()
        .open(&gpu_path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK)
        .map_err(|e| format!("cannot open {}: {e}", gpu_path.display()))?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, drm_notifier) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd)?;
    let egl = unsafe { EGLDisplay::new(gbm.clone())? };
    let egl_device = EGLDevice::device_for_display(&egl)?;
    let render_node = egl_device.try_get_render_node().ok().flatten().unwrap_or(node);
    let context = EGLContext::new_with_priority(&egl, ContextPriority::High)?;
    let renderer = unsafe { GlesRenderer::new(context)? };

    let allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let exporter = GbmFramebufferExporter::new(gbm.clone(), Some(render_node).into());
    let render_formats: FormatSet = renderer.egl_context().dmabuf_render_formats().iter().copied().collect();
    let manager = DrmOutputManager::new(drm, allocator, exporter, Some(gbm), FORMATS.iter().copied(), render_formats);

    let mut libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    libinput.udev_assign_seat(&seat_name).map_err(|_| "libinput seat assignment failed")?;

    let mut state = Oxide::new(display, event_loop.handle(), event_loop.get_signal(), config);

    // dmabuf
    let formats = renderer.dmabuf_formats();
    match DmabufFeedbackBuilder::new(render_node.dev_id(), formats.clone()).build() {
        Ok(fb) => {
            state.dmabuf_state.create_global_with_default_feedback::<Oxide>(&dh, &fb);
        }
        Err(_) => {
            state.dmabuf_state.create_global::<Oxide>(&dh, formats);
        }
    }
    state.shm_state.update_formats(renderer.shm_formats());

    state.drm = Some(DrmData {
        session,
        node,
        renderer,
        manager,
        scanner: DrmScanner::new(),
        conns: vec![],
        outputs: HashMap::new(),
        libinput: libinput.clone(),
        devices: vec![],
    });

    // libinput events
    let backend = LibinputInputBackend::new(libinput);
    event_loop.handle().insert_source(backend, |mut event, _, state| {
        if let InputEvent::DeviceAdded { device } = &mut event {
            if device.has_capability(DeviceCapability::Keyboard) {
                if let Some(led) = state.seat.get_keyboard().map(|k| k.led_state()) {
                    device.led_update(led.into());
                }
            }
            info!(name = device.name(), "input device added");
            if let Some(d) = state.drm.as_mut() {
                d.devices.push(device.clone());
            }
            state.configure_input_device(device);
            // a keyboard that is plugged in shows the lights as they are now
            if let Some(kb) = state.seat.get_keyboard() {
                device.led_update(kb.led_state().into());
            }
        } else if let InputEvent::DeviceRemoved { device } = &event {
            if let Some(d) = state.drm.as_mut() {
                d.devices.retain(|x| x != device);
            }
        }
        state.process_input_event(event);
    })?;

    // vblank
    event_loop.handle().insert_source(drm_notifier, move |event, _, state| match event {
        DrmEvent::VBlank(crtc) => state.drm_frame_done(crtc),
        DrmEvent::Error(e) => error!("drm error: {e}"),
    })?;

    // session (VT switching)
    event_loop.handle().insert_source(notifier, |event, _, state| {
        let Some(d) = state.drm.as_mut() else { return };
        match event {
            SessionEvent::PauseSession => {
                info!("session paused");
                d.libinput.suspend();
                d.manager.pause();
            }
            SessionEvent::ActivateSession => {
                info!("session resumed");
                if d.libinput.resume().is_err() {
                    error!("failed to resume libinput");
                }
                if let Err(e) = d.manager.activate(false) {
                    error!("failed to reactivate drm: {e}");
                }
                // a flip queued before the pause will never complete
                for o in d.outputs.values_mut() {
                    o.in_flight = false;
                }
                // screens or settings that changed while another VT was shown
                state.sync_outputs();
                state.queue_redraw(true);
            }
        }
    })?;

    // hotplug
    let udev = UdevBackend::new(&seat_name)?;
    event_loop.handle().insert_source(udev, move |event, _, state| match event {
        UdevEvent::Changed { device_id } if device_id == node.dev_id() => state.drm_scan_connectors(),
        UdevEvent::Added { path, .. } => debug!("ignoring additional gpu {}", path.display()),
        _ => {}
    })?;

    crate::ipc::init(&event_loop.handle());
    std::env::set_var("WAYLAND_DISPLAY", &state.socket_name);
    state.drm_scan_connectors();
    state.startup();

    event_loop.run(None::<Duration>, &mut state, |state| {
        state.after_dispatch();
        if state.dirty {
            state.dirty = false;
            state.queue_redraw(false);
        }
    })?;
    // quit or logout: the windows are still there, save where they are (desktop.restore_session)
    state.session_save(true);
    state.stop_shell();
    Ok(())
}

impl DrmData {
    pub fn connected_names(&self) -> Vec<String> {
        self.conns.iter().map(|c| c.name.clone()).collect()
    }

    /// Every connected screen for IPC (place and scale are filled in by the caller).
    pub fn displays_info(&self) -> Vec<DisplayInfo> {
        self.conns
            .iter()
            .map(|c| {
                let o = self.outputs.get(&c.crtc);
                let same = |a: &DisplayMode, b: &DisplayMode| (a.width, a.height, a.refresh) == (b.width, b.height, b.refresh);
                let mut modes: Vec<DisplayMode> = vec![];
                for m in &c.list {
                    // the same size and rate with other timings is one choice
                    match modes.iter_mut().find(|x| same(x, m)) {
                        Some(x) => x.preferred |= m.preferred,
                        None => modes.push(*m),
                    }
                }
                let current = o.and_then(|o| o.output.current_mode()).map(|m| crate::displays::wire_mode(m, false));
                DisplayInfo {
                    name: c.name.clone(),
                    make: c.edid.make.clone(),
                    model: c.edid.model.clone(),
                    width_mm: c.size.0,
                    height_mm: c.size.1,
                    current: current.map(|m| modes.iter().find(|x| same(x, &m)).copied().unwrap_or(m)),
                    modes,
                    enabled: o.is_some(),
                    mirror_of: o.and_then(|o| o.mirror_of.clone()),
                    ..Default::default()
                }
            })
            .collect()
    }
}

/// The names in the screen's EDID (empty: it has none or it cannot be read).
fn read_edid(dev: &impl ControlDevice, connector: connector::Handle) -> Edid {
    let read = || {
        for (handle, value) in dev.get_properties(connector).ok()? {
            let Ok(info) = dev.get_property(handle) else { continue };
            if info.name().to_str() == Ok("EDID") {
                let blob = info.value_type().convert_value(value).as_blob()?;
                return displays::parse_edid(&dev.get_property_blob(blob).ok()?);
            }
        }
        None
    };
    read().unwrap_or_default()
}

impl Oxide {
    /// Bring the screens in line with the config: light, mirror or turn off each connected one, then set the modes
    /// (position and scale are handled in `apply_monitors`). Nothing happens while another VT is shown.
    pub fn drm_sync(&mut self) {
        let Some(mut d) = self.drm.take() else { return };
        if d.manager.device().is_active() {
            self.sync_roles(&mut d);
            self.sync_modes(&mut d);
        }
        self.drm = Some(d);
    }

    fn sync_roles(&mut self, d: &mut DrmData) {
        let roles = roles(&d.connected_names(), &self.config.monitors);
        let mut failed = vec![];
        // the desktop's screens first, so there is always one to show the windows on
        for i in (0..roles.len()).filter(|&i| roles[i] == Role::On) {
            if !self.light_output(d, i, None) {
                failed.push(i);
            }
        }
        for (i, role) in roles.iter().enumerate() {
            let Role::Mirror(source) = role else { continue };
            // a source that did not start has no picture: use the screen normally
            let source = self.monitor_output(source).map(|o| o.name());
            if !self.light_output(d, i, source) {
                failed.push(i);
            }
        }
        for i in (0..roles.len()).filter(|&i| roles[i] == Role::Off) {
            let crtc = d.conns[i].crtc;
            // if nothing else could be started, what is lit stays lit
            let last = self.monitors.len() == 1 && d.outputs.get(&crtc).is_some_and(|o| o.mirror_of.is_none());
            if !last && self.drop_output(d, crtc) {
                info!(name = d.conns[i].name, "output turned off");
            }
        }
        // turning one off can free the bandwidth another one lacked
        for i in failed {
            let source = if let Role::Mirror(s) = &roles[i] { self.monitor_output(s).map(|o| o.name()) } else { None };
            self.light_output(d, i, source);
        }
        // the chosen screen does not work: any other one is better than none
        for i in 0..d.conns.len() {
            if !self.monitors.is_empty() {
                break;
            }
            self.light_output(d, i, None);
        }
    }

    /// Stop using a screen (it is unplugged or turned off). False when it was not in use.
    fn drop_output(&mut self, d: &mut DrmData, crtc: crtc::Handle) -> bool {
        // dropping the DrmOutput turns the crtc off
        let Some(o) = d.outputs.remove(&crtc) else { return false };
        if o.mirror_of.is_none() {
            self.remove_monitor(&o.output);
        }
        true
    }

    fn sync_modes(&mut self, d: &mut DrmData) {
        for c in &d.conns {
            let Some(o) = d.outputs.get_mut(&c.crtc) else { continue };
            let cfg = self.config.monitors.iter().find(|m| m.name == c.name);
            let Some(idx) = pick_mode(&c.list, cfg) else { continue };
            let mode = c.modes[idx];
            if o.output.current_mode() == Some(WlMode::from(mode)) {
                continue;
            }
            match o.drm_output.use_mode(mode, &mut d.renderer, &DrmOutputRenderElements::<_, OutputElement>::default()) {
                Ok(()) => {
                    info!(name = c.name, mode = ?(mode.size(), mode.vrefresh()), "output mode changed");
                    o.output.change_current_state(Some(WlMode::from(mode)), None, None, None);
                    o.redraw = true;
                }
                Err(e) => warn!("cannot switch {} mode: {e:?}", c.name),
            }
        }
    }

    pub fn drm_scan_connectors(&mut self) {
        let Some(mut d) = self.drm.take() else { return };
        if let Err(e) = d.scanner.scan_connectors(d.manager.device()) {
            warn!("connector scan failed: {e}");
            self.drm = Some(d);
            return;
        }
        // compared with what we know, not with the scan's events: those leave out a screen that stayed connected but
        // offers other modes now, and one that had to wait for a free crtc
        let mut found: Vec<(connector::Info, Option<crtc::Handle>)> =
            d.scanner.connectors().values().map(|c| (c.clone(), d.scanner.crtc_for_connector(&c.handle()))).collect();
        // the unplugged ones first: what they used may be given to a new one
        found.sort_by_key(|(c, _)| (c.state() == connector::State::Connected, u32::from(c.handle())));
        for (info, crtc) in found {
            match (info.state(), crtc) {
                (connector::State::Disconnected, _) => {
                    if let Some(i) = d.conns.iter().position(|c| c.handle == info.handle()) {
                        let c = d.conns.remove(i);
                        info!("output {} disconnected", c.name);
                        self.drop_output(&mut d, c.crtc);
                    }
                }
                (connector::State::Connected, Some(crtc)) => self.connector_seen(&mut d, info, crtc),
                _ => {}
            }
        }
        self.drm = Some(d);
        self.sync_outputs();
        self.apply_monitors();
        self.arrange();
        self.queue_redraw(true);
    }

    /// Note a connected screen, or what changed about one we know.
    fn connector_seen(&mut self, d: &mut DrmData, info: connector::Info, crtc: crtc::Handle) {
        let name = format!("{}-{}", info.interface().as_str(), info.interface_id());
        let mut modes = info.modes().to_vec();
        // interlaced modes only when there is nothing else (in a list they look like the progressive ones)
        if modes.iter().any(|m| !m.flags().contains(ModeFlags::INTERLACE)) {
            modes.retain(|m| !m.flags().contains(ModeFlags::INTERLACE));
        }
        if modes.is_empty() {
            return;
        }
        let list = modes.iter().map(|m| crate::displays::wire_mode(WlMode::from(*m), m.mode_type().contains(ModeTypeFlags::PREFERRED))).collect();
        let edid = read_edid(d.manager.device(), info.handle());
        let (w, h) = info.size().unwrap_or((0, 0));
        let conn = Conn { handle: info.handle(), crtc, name, edid, size: (w as i32, h as i32), subpixel: info.subpixel(), modes, list };
        match d.conns.iter().position(|c| c.handle == conn.handle) {
            Some(i) => {
                let old = &d.conns[i];
                // another screen on the same connector (swapped between two scans): start over, clients get a new output
                let swapped = old.edid != conn.edid && old.edid != Edid::default() && conn.edid != Edid::default();
                if swapped || old.crtc != conn.crtc {
                    let crtc = old.crtc;
                    self.drop_output(d, crtc);
                }
                d.conns[i] = conn;
            }
            None => {
                info!(name = conn.name, make = conn.edid.make, model = conn.edid.model, "connector connected");
                d.conns.push(conn);
            }
        }
    }

    /// Make sure screen `i` is lit, as part of the desktop or as a mirror. False when it cannot be started.
    fn light_output(&mut self, d: &mut DrmData, i: usize, mirror_of: Option<String>) -> bool {
        let c = &d.conns[i];
        if let Some(o) = d.outputs.get_mut(&c.crtc) {
            let was = std::mem::replace(&mut o.mirror_of, mirror_of);
            o.redraw = true;
            match (was.is_some(), o.mirror_of.is_some()) {
                (false, true) => self.remove_monitor(&o.output),
                (true, false) => self.enable_output(&o.output),
                _ => {}
            }
            return true;
        }
        let name = c.name.clone();
        let cfg = self.config.monitors.iter().find(|m| m.name == name);
        let Some(idx) = pick_mode(&c.list, cfg) else { return false };
        let drm_mode = c.modes[idx];
        let known = |s: &str| if s.is_empty() { "Unknown".to_string() } else { s.to_string() };
        let output = Output::new(
            name.clone(),
            PhysicalProperties { size: c.size.into(), subpixel: c.subpixel.into(), make: known(&c.edid.make), model: known(&c.edid.model) },
        );
        let preferred = c.list.iter().position(|m| m.preferred).unwrap_or(0);
        output.set_preferred(WlMode::from(c.modes[preferred]));
        output.change_current_state(Some(WlMode::from(drm_mode)), Some(Transform::Normal), None, None);

        let (crtc, handle) = (c.crtc, c.handle);
        let planes = d.manager.device().planes(&crtc).ok();
        let drm_output = match d.manager.initialize_output::<_, OutputElement>(
            crtc,
            drm_mode,
            &[handle],
            &output,
            planes,
            &mut d.renderer,
            &DrmOutputRenderElements::default(),
        ) {
            Ok(o) => o,
            Err(e) => {
                warn!("cannot initialize output {name}: {e}");
                return false;
            }
        };
        info!(%name, mode = ?(drm_mode.size(), drm_mode.vrefresh()), ?mirror_of, "output initialized");
        // the wl_output global only once the output works: a failed one must not leave a dead global behind
        if mirror_of.is_none() {
            self.enable_output(&output);
            self.apply_monitors();
        }
        d.outputs.insert(crtc, OutData { output, mirror_of, drm_output, in_flight: false, redraw: true });
        true
    }

    /// Render every output that needs it. `force` ignores the dirty state.
    pub fn queue_redraw(&mut self, force: bool) {
        let _ = force;
        let Some(d) = self.drm.as_mut() else { return };
        // another VT is shown: nothing can be drawn, resuming draws everything again
        let active = d.manager.device().is_active();
        let mut ready = vec![];
        for (crtc, o) in d.outputs.iter_mut() {
            o.redraw = true;
            if active && !o.in_flight {
                ready.push(*crtc);
            }
        }
        for crtc in ready {
            self.render_crtc(crtc);
        }
    }

    pub fn drm_frame_done(&mut self, crtc: crtc::Handle) {
        let Some(d) = self.drm.as_mut() else { return };
        let Some(o) = d.outputs.get_mut(&crtc) else { return };
        if let Err(e) = o.drm_output.frame_submitted() {
            warn!("frame_submitted: {e:?}");
        }
        o.in_flight = false;
        if o.redraw && d.manager.device().is_active() {
            self.render_crtc(crtc);
        }
    }

    fn render_crtc(&mut self, crtc: crtc::Handle) {
        let Some(mut d) = self.drm.take() else { return };
        if let Some(o) = d.outputs.get_mut(&crtc) {
            o.redraw = false;
            let output = o.output.clone();
            let mut defer_frames = false;
            let res = match &o.mirror_of {
                None => {
                    let elements = self.build_elements(&mut d.renderer, &output);
                    o.drm_output.render_frame(&mut d.renderer, &elements, clear(), FrameFlags::DEFAULT).map(|r| r.is_empty)
                }
                Some(source) => {
                    let source = self.monitor_output(source);
                    let elements = source.map(|s| self.mirror_elements(&mut d.renderer, &s, &output)).unwrap_or_default();
                    // black bars where the picture does not reach
                    o.drm_output.render_frame(&mut d.renderer, &elements, [0.0, 0.0, 0.0, 1.0], FrameFlags::DEFAULT).map(|r| r.is_empty)
                }
            };
            match res {
                Ok(empty) => {
                    if !empty {
                        match o.drm_output.queue_frame(()) {
                            Ok(()) => o.in_flight = true,
                            Err(e) => warn!("queue_frame failed: {e:?}"),
                        }
                    } else {
                        defer_frames = true;
                    }
                }
                Err(e) => {
                    warn!("render_frame failed: {e:?}");
                    // retry in a moment; one timer for all screens (each retry draws them all: a timer per failure would
                    // double them every time)
                    o.redraw = true;
                    defer_frames = true;
                    if !std::mem::replace(&mut self.redraw_retry, true) {
                        let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_millis(100)), move |_, _, s| {
                            s.redraw_retry = false;
                            s.queue_redraw(true);
                            TimeoutAction::Drop
                        });
                    }
                }
            }
            if o.mirror_of.is_some() {
                // windows are paced by the screen they are on, not by its mirror
            } else if defer_frames {
                // nothing changed on screen, so no vblank event comes: answer the frame callbacks about one refresh later
                // instead of at once (a client that commits on every callback would otherwise spin the event loop)
                let mhz = output.current_mode().map_or(60_000, |m| m.refresh).max(1_000) as u64;
                let period = Duration::from_micros(1_000_000_000 / mhz);
                let out = output.clone();
                let _ = self.loop_handle.insert_source(Timer::from_duration(period), move |_, _, s| {
                    s.send_frames(&out);
                    TimeoutAction::Drop
                });
            } else {
                self.send_frames(&output);
            }
        }
        self.drm = Some(d);
    }

    /// Apply libinput settings (tap, scroll, acceleration) to one device.
    pub fn configure_input_device(&self, device: &mut smithay::reexports::input::Device) {
        let c = &self.config.input;
        use smithay::reexports::input::AccelProfile;
        if device.config_tap_finger_count() > 0 {
            let _ = device.config_tap_set_enabled(c.tap_to_click);
        }
        if device.config_scroll_has_natural_scroll() {
            // a touchpad and a mouse are set apart: natural scrolling feels right on one and wrong on the other
            let touchpad = device.config_tap_finger_count() > 0;
            let _ = device.config_scroll_set_natural_scroll_enabled(if touchpad { c.natural_scroll } else { c.mouse_natural_scroll });
        }
        if device.config_dwt_is_available() {
            let _ = device.config_dwt_set_enabled(c.disable_while_typing);
        }
        if device.config_accel_is_available() {
            let profile = if c.accel_profile == "flat" { AccelProfile::Flat } else { AccelProfile::Adaptive };
            let _ = device.config_accel_set_profile(profile);
            let _ = device.config_accel_set_speed(c.sensitivity.clamp(-1.0, 1.0));
        }
    }

    pub fn configure_all_inputs(&mut self) {
        let Some(d) = self.drm.as_ref() else { return };
        let mut devices = d.devices.clone();
        for dev in &mut devices {
            self.configure_input_device(dev);
        }
    }

    pub fn change_vt(&mut self, vt: i32) {
        if let Some(d) = self.drm.as_mut() {
            if let Err(e) = d.session.change_vt(vt) {
                error!("vt switch failed: {e}");
            }
        }
    }

    pub fn drm_renderer(&mut self) -> Option<&mut GlesRenderer> {
        self.drm.as_mut().map(|d| &mut d.renderer)
    }

    #[allow(dead_code)]
    fn _node(&self) -> Option<DrmNode> {
        self.drm.as_ref().map(|d| d.node)
    }
}
