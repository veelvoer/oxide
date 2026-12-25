use std::{collections::HashMap, sync::Arc, time::Duration};

use oxide_config::{Action, Config, LayoutKind};
use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            element::solid::SolidColorBuffer,
            gles::{element::PixelShaderElement, GlesRenderer},
        },
        winit::WinitGraphicsBackend,
    },
    desktop::{PopupManager, Space, Window},
    input::{
        keyboard::{Keysym, XkbConfig},
        pointer::{CursorImageStatus, PointerHandle},
        Seat, SeatState,
    },
    output::Output,
    reexports::{
        calloop::{generic::Generic, Interest, LoopHandle, LoopSignal, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle,
        },
    },
    utils::{Clock, Logical, Monotonic, Rectangle},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        dmabuf::DmabufState,
        output::OutputManagerState,
        selection::{data_device::DataDeviceState, primary_selection::PrimarySelectionState},
        shell::{wlr_layer::WlrLayerShellState, xdg::{decoration::XdgDecorationState, XdgShellState}},
        shm::ShmState,
        socket::ListeningSocketSource,
        viewporter::ViewporterState,
        cursor_shape::CursorShapeManagerState,
        fractional_scale::FractionalScaleManagerState,
        xdg_activation::XdgActivationState,
    },
};
use tracing::{info, warn};

use crate::{
    anim::{RectF, Tween},
    shaders::Shaders,
};

/// A program the console is starting.
#[derive(Debug, Clone, Copy)]
pub struct ConsoleLaunch {
    /// its windows are recognised until then
    pub until: std::time::Instant,
    pub game: bool,
    /// its first window has opened
    pub opened: bool,
}

pub struct Win {
    /// started from the console (or in the console session): fullscreen, and the Guide button opens the console
    pub from_console: bool,
    /// started from the console as an app, not a game: the controller drives it as keyboard and pointer
    pub pad_drives: bool,
    /// maximized: where it was before
    pub max_from: Option<Option<Rectangle<i32, Logical>>>,
    /// Lasts as long as the window does (see `WindowInfo::uid`).
    pub uid: u64,
    /// when it was mapped (an app that has just opened may take the focus; an old one may not)
    pub opened: std::time::Instant,
    /// whether the window floated by its own choice (floating mode makes everything float and gives this back when it ends)
    pub float_pref: bool,
    pub window: Window,
    pub ws: u32,
    pub floating: bool,
    pub fullscreen: bool,
    pub float_geo: Option<Rectangle<i32, Logical>>,
    /// floating mode: the window was taken out of its snapped place (Super+V) and lies where you put it; false: it is snapped
    pub free: bool,
    /// floating mode: where a snapped window sits: "left", "right", "max", "tl", "tr", "bl", "br" (None: the way new windows open)
    pub snap: Option<String>,
    /// a window that cannot change size (dialogs): floated at exactly this size, centred
    pub fixed: Option<(i32, i32)>,
    /// Target outer rect (including border) of the last layout pass.
    pub rect: Rectangle<i32, Logical>,
    /// Outer rect after the move/resize animation (before open scaling).
    pub base: RectF,
    /// Currently displayed outer rect (base plus the open pop-in).
    pub cur: RectF,
    pub mv: Option<Tween<RectF>>,
    /// Start time of the open (pop-in) animation.
    pub open: Option<Duration>,
    /// A tiled Chromium/Electron window gets its real size only after its first frame (see `apply_visual`); until
    /// it has drawn at that size it is not shown, so nothing jumps.
    pub size_deferred: bool,
    /// a floating window that chooses its own size: placed at that size after its first frame
    pub auto_float: bool,
    /// pinned: on every workspace (it moves along when you switch)
    pub sticky: bool,
    /// an app asked for attention and did not get the focus (shown on the bar; Super+U goes to it)
    pub urgent: bool,
    /// always on top: kept in front of the other windows of its workspace
    pub above: bool,
    /// how it is announced to task bars (ext-foreign-toplevel-list) and the title and app id last told
    pub foreign: Option<(smithay::wayland::foreign_toplevel_list::ForeignToplevelHandle, String, String)>,
    /// where a tiled window being moved is drawn (it follows the pointer); its tile is kept
    pub drag_geo: Option<Rectangle<i32, Logical>>,
    pub held: Option<std::time::Instant>,
    /// Opacity multiplier from the fade animation, 0..=1.
    pub fade: f32,
    pub fade_anim: Option<Tween<f32>>,
    /// 0 = inactive border color, 1 = active border gradient.
    pub border_mix: f32,
    pub border_anim: Option<Tween<f32>>,
    /// Border size and tiled state used by the last layout pass.
    pub border: i32,
    pub tiled: bool,
    /// Whether the window is on a workspace shown on some monitor.
    pub visible: bool,
    /// Opacity multiplier from window rules.
    pub opacity: Option<f32>,
    /// what the window is doing (telemetry), since when
    pub signal: Option<(crate::telemetry::Sig, std::time::Instant)>,
    /// Blur override from window rules.
    pub blur: Option<bool>,
    /// Identity of this window's blur element; renewed whenever the blurred texture changes.
    pub blur_id: smithay::backend::renderer::element::Id,
    /// top, bottom, left, right (used when corners are square)
    pub borders: [SolidColorBuffer; 4],
    pub dim: SolidColorBuffer,
    pub border_el: Option<(PixelShaderElement, ElKey)>,
    pub shadow_el: Option<(PixelShaderElement, ElKey)>,
    /// the tab strip above a tabbed group's shown member (one element per tab)
    pub tab_els: Vec<(PixelShaderElement, ElKey)>,
}

/// Cache key deciding when a shader element needs its uniforms refreshed.
pub type ElKey = (Rectangle<i32, Logical>, Vec<String>);

/// A window that was closed and is fading out from a snapshot of its last frame.
pub struct Closing {
    pub texture: smithay::backend::renderer::gles::GlesTexture,
    pub id: smithay::backend::renderer::element::Id,
    /// Outer rect (with border) where the window was.
    pub rect: RectF,
    pub border: i32,
    pub radius: i32,
    pub ws: u32,
    pub start: Duration,
    pub border_mix: f32,
}

pub struct WsAnim {
    pub mon: usize,
    pub old_ws: u32,
    pub dir: i32,
    pub start: Duration,
    /// the workspaces that scroll by, in order: where it was, the ones with windows in between, where it goes
    pub stops: Vec<u32>,
}

impl WsAnim {
    /// How long it takes, in screens of travel: a jump over three workspaces takes longer than a step to the next.
    pub fn slow(&self) -> f64 {
        1.0 + 0.8 * (self.stops.len().saturating_sub(2)) as f64
    }
}

pub struct Monitor {
    pub output: Output,
    pub ws: u32,
    /// Workspace to return to when the special workspace is hidden.
    pub prev_ws: u32,
    /// a macro scratchpad shown over this monitor's workspace (its workspace id)
    pub overlay: Option<u32>,
    /// screen magnifier factor drawn now (1.0 = off); `zoom_anim` moves it toward its target
    pub zoom: f64,
    pub zoom_anim: Option<Tween<f64>>,
}

pub struct CompiledBind {
    pub mods: u8,
    pub sym: Keysym,
    pub action: Action,
}

pub struct CompiledMouseBind {
    pub mods: u8,
    pub button: u32,
    pub action: oxide_config::MouseAction,
}

/// Interactive move/resize of a floating window with the pointer.
/// A program that follows the state over the socket (the shell, Settings, the assistant).
pub struct Sub {
    pub stream: std::os::unix::net::UnixStream,
    /// bytes still to be sent (a line that was half written, key calls)
    pub out: Vec<u8>,
    /// the newest state, waiting for a subscriber that is busy
    pub latest: Option<String>,
    /// the bundled shell: it also gets key-bind calls
    pub shell: bool,
    /// since when it has taken nothing
    pub stuck: Option<std::time::Instant>,
}

pub struct Drag {
    pub window: Window,
    pub resize: bool,
    pub button: u32,
    pub start_ptr: smithay::utils::Point<f64, Logical>,
    pub start_geo: Rectangle<i32, Logical>,
    /// resize from the left / top edge (pointer started in that half)
    pub left: bool,
    pub top: bool,
    /// the window was tiled when the drag began: it stays tiled (moved: swapped on release; resized: the split moves)
    pub tiled: bool,
    /// resizing by an edge or corner of the frame (floating mode): 1 left, 2 right, 4 top, 8 bottom; 0 = from the nearest corner
    pub edges: u8,
}

pub const MOD_LOGO: u8 = 1;
pub const MOD_CTRL: u8 = 2;
pub const MOD_ALT: u8 = 4;
pub const MOD_SHIFT: u8 = 8;

pub struct WinitData {
    pub backend: WinitGraphicsBackend<GlesRenderer>,
    pub damage_tracker: OutputDamageTracker,
}

#[allow(dead_code)] // protocol states must stay alive even though they are never read
pub struct Oxide {
    pub next_uid: u64,
    pub display_handle: DisplayHandle,
    pub loop_handle: LoopHandle<'static, Oxide>,
    pub loop_signal: LoopSignal,
    pub clock: Clock<Monotonic>,
    pub socket_name: String,
    pub dirty: bool,

    /// The configuration in force: the user's, adjusted for the performance profile (see power.rs).
    pub config: Config,
    /// The user's own configuration (what the file says).
    pub user_config: Config,
    pub profile_applied: String,
    pub last_input: std::time::Instant,
    pub lid_closed: bool,
    pub lid_pending: Option<(std::time::Instant, String)>,
    pub lid_inhibitor: Option<std::process::Child>,
    pub idle_suspended_at: Option<std::time::Instant>,
    /// A swipe on a touchpad in progress: (fingers, distance since the last workspace change).
    pub swipe: Option<(u32, f64)>,
    /// the shell and the autostart programs have been started
    pub startup_done: bool,
    pub binds: Vec<CompiledBind>,
    /// The binds of each binding mode (`[[mode]]`, by name), its exit keys included (as `ExitMode`).
    pub mode_binds: Vec<(String, Vec<CompiledBind>)>,
    /// The binding mode in force (None: the normal binds).
    pub active_mode: Option<String>,
    /// Keys whose press triggered a bind; their release is not forwarded.
    pub suppressed: Vec<Keysym>,
    /// Alt went down on its own and has not been passed on yet (it is, when a key or a click follows): (key code, time)
    pub alt_pending: Option<(smithay::input::keyboard::Keycode, u32)>,
    /// windows, most recently focused first (Alt+Tab goes through this)
    pub mru: Vec<smithay::desktop::Window>,
    /// Show desktop: the windows that were hidden and the workspace each came from
    /// set while the compositor itself moves the pointer (focus must not follow that move)
    pub no_ffm: bool,
    pub pad: crate::pad::PadState,
    /// the console interface (the controller-first shell screen) is open
    pub console_open: bool,
    /// the controller was used: the pointer is not drawn until the mouse moves (it only sat on top of the game)
    pub pad_cursor_hidden: bool,
    /// the console just closed: for a few seconds the program that is seen (a game) is given the focus
    pub console_closed_at: Option<std::time::Instant>,
    /// the "Oxide Console" session: the console is the desktop (programs open fullscreen, the Guide button always opens it)
    pub console_session: bool,
    /// since when no program is open while the console is closed (the console session then brings the console back)
    pub empty_since: Option<std::time::Instant>,
    /// a program started from the console is open (outside the console session): the console comes back when it closes
    pub console_mode: bool,
    /// a program the console is starting: until when its windows are recognised, and whether it is a game
    pub console_launch: Option<ConsoleLaunch>,
    /// a retry of a failed frame is waiting (see drm.rs)
    pub redraw_retry: bool,
    /// a timer that sends waiting state to busy subscribers is running (see ipc.rs)
    pub flush_armed: bool,
    /// the picture that follows the pointer while something is dragged from one program to another
    pub dnd_icon: Option<WlSurface>,
    /// windows that asked for fullscreen before they were there, and the workspace of the screen they want
    pub early_fullscreen: Vec<(WlSurface, Option<u32>)>,
    /// the workspace each screen showed when it went away (unplugged, switched off): it comes back with it
    pub monitor_ws: std::collections::HashMap<String, u32>,
    /// the Super overlay (bar, workspaces, hints) was asked for with a button and shows until then
    pub overlay_until: Option<std::time::Instant>,
    pub desk_hidden: Vec<(smithay::desktop::Window, u32)>,
    /// an Alt+Tab in progress: the windows in the order they are visited and where it is now (it ends when Alt is let go)
    pub cycle: Option<(Vec<smithay::desktop::Window>, usize)>,
    /// Alt was let go while the switcher was open (handled right after the key, outside the keyboard's lock)
    pub cycle_commit: bool,
    /// where the window being dragged would land if let go now (floating mode: snapped to an edge, half or quarter)
    pub snap_preview: Option<Rectangle<i32, Logical>>,
    /// the focus changed: the scrolling layout has to slide
    pub scroll_dirty: bool,
    pub snap_target: Option<String>,
    /// floating mode as last applied (to see when it is switched)
    pub floating_applied: bool,
    /// the resize cursor shown over an edge of a window's frame (floating mode)
    pub edge_cursor: Option<smithay::input::pointer::CursorIcon>,
    /// Shortcut recorder: None = off, Some(None) = waiting for a key, Some(Some(..)) = got one.
    pub capture: Option<Option<(String, String)>>,
    /// While true injected keys skip the key binds (used by the send-key action).
    pub bypass_binds: bool,
    /// set while rendering on the DRM backend (see screencopy)
    pub on_drm: bool,
    /// the nested test window holds several monitors (outputs are not flipped; screenshots read bottom-up like DRM)
    pub winit_multi: bool,
    /// the outputs of the nested window and what each is used for (the DRM backend keeps its own list)
    pub winit_outputs: Vec<(Output, oxide_config::displays::Role)>,
    /// display settings being tried, not confirmed yet, and how many times that was done
    pub display_test: Option<crate::displays::DisplayTest>,
    pub display_tests: u64,
    /// theme that follows the wallpaper: when the background layer last changed (first, last), the last wallpaper.json seen
    pub bg_dirty: Option<(std::time::Instant, std::time::Instant)>,
    pub auto_stamp: String,
    /// render only the background layer (to read the colors of whatever wallpaper the shell draws)
    pub sampling_bg: bool,
    /// the config file's last parse error (shown by the shell; the last good config stays active)
    pub config_error: Option<oxide_ipc::ConfigProblem>,
    pub whats_new: Option<oxide_ipc::WhatsNew>,
    pub config_mtime: Option<std::time::SystemTime>,
    /// Oxide's own wallpaper engine (drawn under everything while the bundled shell runs)
    pub wallpaper: Option<crate::wallpaper::Wallpaper>,
    /// Super is down with no other key pressed since (the ambient HUD shows)
    pub super_held: bool,
    /// Sticky, slow and bounce keys (`[accessibility]`), applied to the physical keyboard only.
    pub key_filter: oxide_config::a11y_keys::KeyFilter,
    /// `[accessibility] middle_click_paste`: the primary-selection global is shown to clients only while this is on.
    pub primary_ok: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub super_down: Option<std::time::Instant>,
    pub super_combo: bool,
    /// scratchpad apps that were started and are expected to map: (app id, group workspace, when)
    pub group_pending: Vec<(String, u32, std::time::Instant)>,
    /// a button press that dismissed a group: its release is swallowed too
    pub group_swallow: Option<u32>,
    /// split ratio and master factor when a tiled resize began (the drag is relative to them)
    pub drag_ratio_start: Option<(f32, f32)>,
    /// dims the workspace behind a shown scratchpad group
    pub scrim: SolidColorBuffer,
    /// the zoom-out overview (Super+Tab), when open
    pub overview: Option<crate::overview::Overview>,
    /// system CPU load 0..1 and the window processes the telemetry thread watches
    pub cpu_load: f32,
    pub telemetry_pids: crate::telemetry::PidSet,
    /// oxide-remoted, while Settings > Phone is on
    pub remote: Option<std::process::Child>,
    /// frame recorder (test aid): directory, frames left, frames written
    pub recorder: Option<(String, u32, u32)>,
    /// held send-key bind: (physical keycode, generation) so it repeats like a real key
    pub send_repeat: Option<(u32, u64)>,
    pub repeat_gen: u64,
    /// the recorder gives up after this, so a forgotten capture can never hold the keyboard
    pub capture_deadline: std::time::Instant,
    pub mouse_binds: Vec<CompiledMouseBind>,
    pub drag: Option<Drag>,
    pub xwm: Option<smithay::xwayland::X11Wm>,
    pub xwayland_shell_state: smithay::wayland::xwayland_shell::XWaylandShellState,
    /// X11 override-redirect windows (menus, tooltips): drawn on top, not tiled.
    pub or_windows: Vec<Window>,
    pub session_lock_state: smithay::wayland::session_lock::SessionLockManagerState,
    pub lock: crate::lock::LockState,
    pub idle_notifier_state: smithay::wayland::idle_notify::IdleNotifierState<Oxide>,
    pub idle_inhibit_state: smithay::wayland::idle_inhibit::IdleInhibitManagerState,
    pub idle_inhibitors: std::collections::HashSet<WlSurface>,
    pub shortcuts_inhibit_state: smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState,
    pub xdg_foreign_state: smithay::wayland::xdg_foreign::XdgForeignState,
    pub system_bell_state: smithay::wayland::xdg_system_bell::XdgSystemBellState,
    pub single_pixel_state: smithay::wayland::single_pixel_buffer::SinglePixelBufferState,
    pub content_type_state: smithay::wayland::content_type::ContentTypeState,
    pub foreign_toplevel_state: smithay::wayland::foreign_toplevel_list::ForeignToplevelListState,
    /// wlr-foreign-toplevel-management (task bars of other shells) and ext-workspace (their workspace modules)
    pub toplevel_mgmt: crate::toplevel_mgmt::ToplevelMgmt,
    pub ext_workspace: crate::ext_workspace::ExtWorkspace,
    /// hot corners: which corner the pointer rests in since when, and whether it already did its thing
    pub corner_since: Option<(u8, std::time::Instant)>,
    pub corner_fired: bool,
    /// where programs were the last time (loaded when first needed)
    pub places: Option<serde_json::Map<String, serde_json::Value>>,
    /// session restore: the places of the windows the relaunched programs will open (app id -> in order), until when
    pub session_pending: std::collections::HashMap<String, std::collections::VecDeque<(u32, Option<[i32; 4]>, bool)>>,
    pub session_pending_until: Option<std::time::Instant>,
    /// night light: how warm the screen is now (it fades) and how warm it should be
    pub night_level: f32,
    pub night_target: f32,
    pub security_context_state: smithay::wayland::security_context::SecurityContextState,
    pub pointer_gestures_state: smithay::wayland::pointer_gestures::PointerGesturesState,
    pub text_input_state: smithay::wayland::text_input::TextInputManagerState,
    pub input_method_state: smithay::wayland::input_method::InputMethodManagerState,
    pub virtual_keyboard_state: smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState,
    pub im_popups: Vec<smithay::wayland::input_method::PopupSurface>,
    /// Super+Escape: the user took the keys back from a program that asked for all of them
    pub inhibit_off: bool,
    /// Set while a screenshot without cursor is rendered.
    pub hide_cursor: bool,
    pub constraint_surface: Option<WlSurface>,
    pub blurs: HashMap<String, crate::blur::Blur>,
    pub ipc_subs: Vec<Sub>,
    /// the bundled shell's connection: it takes direct calls (see `shell_call`)
    pub last_state_json: String,
    pub scroll_accum: f64,
    pub shell: Option<crate::shell::ShellProc>,
    pub shell_crashes: u32,
    pub shell_active: (bool, String),
    pub shaders: Option<Shaders>,
    pub shaders_tried: bool,
    pub ws_anim: Option<WsAnim>,
    /// which scale each shown window had at the last arrange (a hash), to resend scales after a move between monitors
    pub scale_sig: u64,
    pub closing: Vec<Closing>,
    pub anim_timer: bool,

    pub space: Space<Window>,
    pub popups: PopupManager,
    pub wins: Vec<Win>,
    /// tabbed window groups (Super+G): several windows in one tile, one shown (see tabs.rs)
    pub tabs: oxide_layout::TabGroups,
    pub pending: Vec<Window>,
    pub monitors: Vec<Monitor>,
    pub focused_mon: usize,
    pub focus: Option<Window>,
    pub last_focus: HashMap<u32, Window>,
    pub ws_layout: HashMap<u32, LayoutKind>,
    /// Layer surface that currently holds keyboard focus (launchers etc).
    pub layer_focus: Option<WlSurface>,
    /// layer surfaces currently asking for keyboard focus
    pub kb_layers: Vec<WlSurface>,

    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Oxide>,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    pub data_control_state: smithay::wayland::selection::wlr_data_control::DataControlState,
    pub dmabuf_state: DmabufState,
    pub viewporter_state: ViewporterState,
    pub cursor_shape_state: CursorShapeManagerState,
    pub fractional_scale_state: FractionalScaleManagerState,
    pub xdg_activation_state: XdgActivationState,

    pub seat: Seat<Oxide>,
    pub pointer: PointerHandle<Oxide>,
    pub cursor_status: CursorImageStatus,

    pub winit: Option<WinitData>,
    pub drm: Option<crate::drm::DrmData>,
    pub cursor: crate::cursor::CursorLoader,
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    /// connected through a security context (a Flatpak, a sandbox): it does not see the privileged protocols (input methods,
    /// virtual keyboards, the security context itself, session lock, layer shell, wlr screencopy, wlr data control,
    /// the foreign toplevel list)
    pub sandboxed: bool,
}

/// Not a sandboxed client? (the filter of the privileged globals)
pub fn trusted(client: &smithay::reexports::wayland_server::Client) -> bool {
    client.get_data::<ClientState>().is_none_or(|c| !c.sandboxed)
}
impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, r: DisconnectReason) { tracing::warn!("client disconnected: {:?}", match r { DisconnectReason::ConnectionClosed => "closed", DisconnectReason::ProtocolError(_) => "protocol error" }); if let DisconnectReason::ProtocolError(e) = r { tracing::warn!("protocol error: {:?}", e); } }
}

fn xkb_config(c: &oxide_config::Input) -> XkbConfig<'_> {
    XkbConfig {
        layout: &c.kb_layout,
        variant: &c.kb_variant,
        options: (!c.kb_options.is_empty()).then(|| c.kb_options.clone()),
        ..Default::default()
    }
}

impl Oxide {
    pub fn new(
        display: Display<Oxide>,
        loop_handle: LoopHandle<'static, Oxide>,
        loop_signal: LoopSignal,
        config: Config,
    ) -> Self {
        let dh = display.handle();

        let source = ListeningSocketSource::new_auto().expect("cannot create wayland socket");
        let socket_name = source.socket_name().to_string_lossy().into_owned();
        loop_handle
            .insert_source(source, |stream, _, state| {
                if let Err(e) = state.display_handle.insert_client(stream, Arc::new(ClientState::default())) {
                    warn!("error adding wayland client: {e}");
                }
            })
            .expect("wayland socket source");
        info!(name = socket_name, "listening on wayland socket");

        loop_handle
            .insert_source(Generic::new(display, Interest::READ, Mode::Level), |_, display, state| {
                // Safety: the display is never dropped while the source lives.
                // a client that misbehaves must not take the session down: the error is logged and the loop goes on
                if let Err(e) = unsafe { display.get_mut().dispatch_clients(state) } {
                    tracing::error!("dispatching clients: {e}");
                }
                Ok(PostAction::Continue)
            })
            .expect("wayland display source");

        smithay::wayland::tablet_manager::TabletManagerState::new::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let mut seat = seat_state.new_wl_seat(&dh, "seat0");
        let pointer = seat.add_pointer();
        seat.add_keyboard(xkb_config(&config.input), config.input.repeat_delay, config.input.repeat_rate)
            .expect("keyboard init");

        smithay::wayland::relative_pointer::RelativePointerManagerState::new::<Self>(&dh);
        smithay::wayland::pointer_constraints::PointerConstraintsState::new::<Self>(&dh);
        // middle-click paste off: clients that connect meanwhile do not see the primary selection at all
        let primary_ok = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(config.accessibility.middle_click_paste));
        let primary_selection_state = {
            let ok = primary_ok.clone();
            PrimarySelectionState::new_with_filter::<Self, _>(&dh, move |_| ok.load(std::sync::atomic::Ordering::Relaxed))
        };
        let mut s = Self {
            display_handle: dh.clone(),
            loop_handle: loop_handle.clone(),
            loop_signal,
            clock: Clock::new(),
            socket_name,
            dirty: true,
            binds: vec![],
            mode_binds: vec![],
            active_mode: None,
            suppressed: vec![],
            alt_pending: None,
            mru: vec![],
            no_ffm: false,
            pad: Default::default(),
            console_open: std::env::var_os("OXIDE_CONSOLE").is_some(),
            pad_cursor_hidden: false,
            console_closed_at: None,
            console_session: std::env::var_os("OXIDE_CONSOLE").is_some(),
            empty_since: None,
            console_mode: false,
            console_launch: None,
            redraw_retry: false,
            flush_armed: false,
            dnd_icon: None,
            early_fullscreen: vec![],
            monitor_ws: Default::default(),
            overlay_until: None,
            desk_hidden: vec![],
            cycle: None,
            cycle_commit: false,
            snap_preview: None,
            scroll_dirty: false,
            snap_target: None,
            floating_applied: false,
            edge_cursor: None,
            capture: None,
            bypass_binds: false,
            on_drm: false,
            winit_multi: false,
            winit_outputs: vec![],
            display_test: None,
            display_tests: 0,
            bg_dirty: None,
            auto_stamp: String::new(),
            sampling_bg: false,
            config_error: None,
            whats_new: None,
            config_mtime: None,
            wallpaper: None,
            next_uid: 0,
            super_held: false,
            key_filter: oxide_config::a11y_keys::KeyFilter::new((&config.accessibility).into()),
            primary_ok,
            super_down: None,
            super_combo: false,
            group_pending: vec![],
            group_swallow: None,
            drag_ratio_start: None,
            scrim: SolidColorBuffer::default(),
            overview: None,
            cpu_load: 0.0,
            telemetry_pids: Default::default(),
            remote: None,
            recorder: None,
            send_repeat: None,
            repeat_gen: 0,
            capture_deadline: std::time::Instant::now(),
            mouse_binds: vec![],
            drag: None,
            xwm: None,
            xwayland_shell_state: smithay::wayland::xwayland_shell::XWaylandShellState::new::<Self>(&dh),
            or_windows: vec![],
            session_lock_state: smithay::wayland::session_lock::SessionLockManagerState::new::<Self, _>(&dh, trusted),
            lock: Default::default(),
            idle_notifier_state: smithay::wayland::idle_notify::IdleNotifierState::new(&dh, loop_handle.clone()),
            idle_inhibit_state: smithay::wayland::idle_inhibit::IdleInhibitManagerState::new::<Self>(&dh),
            idle_inhibitors: Default::default(),
            shortcuts_inhibit_state: smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState::new::<Self>(&dh),
            xdg_foreign_state: smithay::wayland::xdg_foreign::XdgForeignState::new::<Self>(&dh),
            system_bell_state: smithay::wayland::xdg_system_bell::XdgSystemBellState::new::<Self>(&dh),
            single_pixel_state: smithay::wayland::single_pixel_buffer::SinglePixelBufferState::new::<Self>(&dh),
            content_type_state: smithay::wayland::content_type::ContentTypeState::new::<Self>(&dh),
            inhibit_off: false,
            foreign_toplevel_state: smithay::wayland::foreign_toplevel_list::ForeignToplevelListState::new_with_filter::<Self>(&dh, trusted),
            toplevel_mgmt: Default::default(),
            ext_workspace: Default::default(),
            corner_since: None,
            corner_fired: false,
            places: None,
            session_pending: Default::default(),
            session_pending_until: None,
            night_level: 0.0,
            night_target: 0.0,
            security_context_state: smithay::wayland::security_context::SecurityContextState::new::<Self, _>(&dh, trusted),
            pointer_gestures_state: smithay::wayland::pointer_gestures::PointerGesturesState::new::<Self>(&dh),
            text_input_state: smithay::wayland::text_input::TextInputManagerState::new::<Self>(&dh),
            input_method_state: smithay::wayland::input_method::InputMethodManagerState::new::<Self, _>(&dh, trusted),
            virtual_keyboard_state: smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState::new::<Self, _>(&dh, trusted),
            im_popups: vec![],
            hide_cursor: false,
            ipc_subs: vec![],
            last_state_json: String::new(),
            scroll_accum: 0.0,
            blurs: HashMap::new(),
            constraint_surface: None,
            shell: None,
            shell_crashes: 0,
            shell_active: (false, String::new()),
            shaders: None,
            shaders_tried: false,
            ws_anim: None,
            scale_sig: 0,
            closing: vec![],
            anim_timer: false,
            config: Config::default(),
            user_config: Config::default(),
            profile_applied: String::new(),
            last_input: std::time::Instant::now(),
            lid_closed: false,
            lid_pending: None,
            lid_inhibitor: None,
            idle_suspended_at: None,
            swipe: None,
            startup_done: false,
            space: Space::default(),
            popups: PopupManager::default(),
            wins: vec![],
            tabs: oxide_layout::TabGroups::new(),
            pending: vec![],
            monitors: vec![],
            focused_mon: 0,
            focus: None,
            last_focus: HashMap::new(),
            ws_layout: HashMap::new(),
            layer_focus: None,
            kb_layers: Vec::new(),
            compositor_state: CompositorState::new::<Self>(&dh),
            xdg_shell_state: XdgShellState::new::<Self>(&dh),
            xdg_decoration_state: XdgDecorationState::new::<Self>(&dh),
            layer_shell_state: WlrLayerShellState::new_with_filter::<Self, _>(&dh, trusted),
            shm_state: ShmState::new::<Self>(&dh, vec![]),
            output_manager_state: OutputManagerState::new_with_xdg_output::<Self>(&dh),
            seat_state,
            data_device_state: DataDeviceState::new::<Self>(&dh),
            data_control_state: smithay::wayland::selection::wlr_data_control::DataControlState::new::<Self, _>(
                &dh,
                Some(&primary_selection_state),
                trusted,
            ),
            primary_selection_state,
            dmabuf_state: DmabufState::new(),
            viewporter_state: ViewporterState::new::<Self>(&dh),
            cursor_shape_state: CursorShapeManagerState::new::<Self>(&dh),
            fractional_scale_state: FractionalScaleManagerState::new::<Self>(&dh),
            xdg_activation_state: XdgActivationState::new::<Self>(&dh),
            seat,
            pointer,
            cursor_status: CursorImageStatus::default_named(),
            winit: None,
            drm: None,
            cursor: crate::cursor::CursorLoader::new(&config.general.cursor_theme, config.general.cursor_size),
        };
        // what is in the file is the user's config; the effective one (profile applied) is made from it. Leaving the user's
        // config at the defaults made the first power tick replace everything with defaults (borders, gaps, rounding)
        s.user_config = config.clone();
        s.config = config.clone();
        s.floating_applied = config.general.floating_mode;
        s.compile_binds();
        crate::screencopy::init(&dh);
        crate::toplevel_mgmt::init(&dh);
        crate::ext_workspace::init(&dh);
        s
    }

    pub fn compile_binds(&mut self) {
        use smithay::input::keyboard::xkb;
        let floating = self.config.general.floating_mode;
        self.binds = self
            .config
            .binds
            .iter()
            .filter_map(|b| {
                let mut b = b.clone();
                // floating mode is a normal window manager: Alt+Tab goes through the windows (like Windows) and there is no scratchpad
                if floating {
                    let keys = self.config.floating.keyboard_snap;
                    match (&b.action, b.mods.to_uppercase().as_str(), b.key.to_lowercase().as_str()) {
                        (Action::ToggleSpecial, "ALT", "tab") => b.action = Action::CycleWindows(1),
                        // tiling things do not exist here: the scratchpad, layouts, split sizes, swapping tiles
                        (Action::ToggleSpecial | Action::MoveToSpecial | Action::ToggleScratchpad(_) | Action::CycleLayout | Action::GrowMaster | Action::ShrinkMaster | Action::MoveDir(_), _, _) => return None,
                        (_, "SUPER", k @ ("left" | "right" | "up" | "down")) if keys => {
                            b.action = Action::SnapWindow(match k { "left" => "left", "right" => "right", "up" => "max", _ => "restore" }.into());
                        }
                        _ => {}
                    }
                }
                let mods = parse_mods(&b.mods);
                let sym = xkb::keysym_from_name(&b.key, xkb::KEYSYM_CASE_INSENSITIVE);
                if sym.raw() == 0 {
                    warn!("unknown key {:?} in bind", b.key);
                    return None;
                }
                Some(CompiledBind { mods, sym, action: b.action.clone() })
            })
            .collect();
        if floating {
            let tab = xkb::keysym_from_name("Tab", xkb::KEYSYM_CASE_INSENSITIVE);
            if !self.binds.iter().any(|b| b.sym == tab && b.mods == MOD_ALT | MOD_SHIFT) {
                self.binds.push(CompiledBind { mods: MOD_ALT | MOD_SHIFT, sym: tab, action: Action::CycleWindows(-1) });
            }
            // Super+Z: the snap layouts (a picture of the places a window can snap to)
            let z = xkb::keysym_from_name("z", xkb::KEYSYM_CASE_INSENSITIVE);
            if !self.binds.iter().any(|b| b.sym == z && b.mods == MOD_LOGO) {
                self.binds.push(CompiledBind { mods: MOD_LOGO, sym: z, action: Action::Exec("oxide-ctl ipc shell snapLayouts".into()) });
            }
            if self.config.floating.keyboard_snap {
                for (name, act) in [("Left", "left"), ("Right", "right"), ("Up", "max"), ("Down", "restore")] {
                    let sym = xkb::keysym_from_name(name, xkb::KEYSYM_CASE_INSENSITIVE);
                    if !self.binds.iter().any(|b| b.sym == sym && b.mods == MOD_LOGO) {
                        self.binds.push(CompiledBind { mods: MOD_LOGO, sym, action: Action::SnapWindow(act.into()) });
                    }
                }
            }
        }
        // binding modes: their own binds plus the keys that leave them
        let compile = |mods: &str, key: &str, action: Action| {
            let sym = xkb::keysym_from_name(key.trim(), xkb::KEYSYM_CASE_INSENSITIVE);
            if sym.raw() == 0 {
                warn!("unknown key {key:?} in a mode");
                return None;
            }
            Some(CompiledBind { mods: parse_mods(mods), sym, action })
        };
        self.mode_binds = self
            .config
            .modes
            .iter()
            .map(|m| {
                let mut v: Vec<CompiledBind> = m.binds.iter().filter_map(|b| compile(&b.mods, &b.key, b.action.clone())).collect();
                for e in &m.exit {
                    let (mods, key) = oxide_config::split_combo(e);
                    v.extend(compile(mods, key, Action::ExitMode));
                }
                (m.name.clone(), v)
            })
            .collect();
        // the mode in force was removed from the config: back to the normal binds
        if self.active_mode.as_ref().is_some_and(|n| !self.mode_binds.iter().any(|(m, _)| m == n)) {
            self.active_mode = None;
        }
        self.mouse_binds = self
            .config
            .mouse_binds
            .iter()
            .map(|b| CompiledMouseBind {
                mods: parse_mods(&b.mods),
                button: match b.button {
                    oxide_config::MouseButton::Left => 0x110,
                    oxide_config::MouseButton::Right => 0x111,
                    oxide_config::MouseButton::Middle => 0x112,
                },
                action: b.action,
            })
            .collect();
    }

    /// Install a new config and apply everything that can change live.
    pub fn apply_config(&mut self, config: Config) {
        // other display settings from somewhere else end a running test: those are what is wanted now
        if config.monitors != self.user_config.monitors {
            self.display_test = None;
        }
        // whatever changed the theme (Settings, the assistant, a preset, the file): the shell, kitty, fish and GTK follow
        let theme_changed = config.theme != self.user_config.theme || config.own != self.user_config.own;
        self.user_config = config;
        if theme_changed {
            let theme = self.user_config.theme.clone();
            std::thread::spawn(move || {
                let _ = oxide_config::theme::write_all(&theme);
            });
        }
        self.apply_profile();
        self.apply_window_mode();
        self.power_config_changed();
        self.sync_remote();
        crate::render::set_clear(&oxide_config::theme::palette(&self.config.theme).bg);
        oxide_config::defaults::apply_env(&self.config);
        {
            let c = self.config.clone();
            std::thread::spawn(move || oxide_config::defaults::ensure(&c));
        }
        self.compile_binds();
        let wanted = (self.config.shell.enabled, if self.config.own.shell { self.config.shell.active.clone() } else { "oxide".to_string() });
        if wanted != self.shell_active {
            self.shell_active = wanted;
            self.shell_crashes = 0;
            self.restart_shell();
        }
        let cfg = self.config.clone();
        if let Some(kb) = self.seat.get_keyboard() {
            if let Err(e) = kb.set_xkb_config(self, xkb_config(&cfg.input)) {
                warn!("failed to apply xkb config: {e:?}");
            }
            kb.change_repeat_info(cfg.input.repeat_rate, cfg.input.repeat_delay);
        }
        for (k, v) in &cfg.env {
            std::env::set_var(k, v);
        }
        self.cursor.reload(&cfg.general.cursor_theme, cfg.general.cursor_size);
        self.configure_all_inputs();
        self.apply_accessibility();
        self.sync_outputs();
        self.apply_monitors();
        self.arrange();
        self.update_borders();
    }

    pub fn spawn(&self, cmd: &str) {
        match std::process::Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .env("WAYLAND_DISPLAY", &self.socket_name)
            .spawn()
        {
            Ok(mut child) => {
                // reap the child without blocking the compositor
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(e) => warn!("failed to spawn {cmd:?}: {e}"),
        }
    }

}

impl Oxide {
    /// Register an output, placing it to the right of the existing ones.
    pub fn add_monitor(&mut self, output: Output, loc: (i32, i32)) {
        self.space.map_output(&output, loc);
        if self.monitors.is_empty() {
            if let Some(g) = self.space.output_geometry(&output) {
                self.pointer.set_location((g.loc.x as f64 + g.size.w as f64 / 2.0, g.loc.y as f64 + g.size.h as f64 / 2.0).into());
            }
        }
        let used: Vec<u32> = self.monitors.iter().map(|m| m.ws).collect();
        let before = self.monitor_ws.remove(&output.name()).filter(|w| !used.contains(w));
        let ws = before.or_else(|| (1..).find(|n| !used.contains(n))).unwrap_or(1);
        self.monitors.push(Monitor { output, ws, prev_ws: ws, overlay: None, zoom: 1.0, zoom_anim: None });
    }

    /// Run once the socket and ipc are up: env and autostart.
    /// Start or stop oxide-remoted to match the setting.
    pub fn sync_remote(&mut self) {
        let running = self.remote.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
        let want = self.config.remote.enabled && std::env::var_os("OXIDE_TEST").is_none();
        if want && !running {
            self.remote = std::process::Command::new("oxide-remoted")
                .env("WAYLAND_DISPLAY", &self.socket_name)
                .stdin(std::process::Stdio::null())
                .spawn()
                .map_err(|e| tracing::warn!("cannot start oxide-remoted: {e}"))
                .ok();
        } else if !want && running {
            if let Some(mut c) = self.remote.take() {
                // ask it to stop (it removes the router's port forwarding), then make sure
                std::thread::spawn(move || {
                    let sock = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("oxide-remote.sock");
                    if let Ok(mut s) = std::os::unix::net::UnixStream::connect(sock) {
                        use std::io::Write;
                        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(4)));
                        let _ = writeln!(s, "quit");
                        let _ = std::io::Read::read(&mut s, &mut [0u8; 64]);
                    }
                    let _ = c.kill();
                    let _ = c.wait();
                });
            }
        }
    }

    pub fn startup(&mut self) {
        self.auto_theme_start();
        self.config_watch_start();
        self.wallpaper_watch_start();
        self.desktop_start();
        self.telemetry_start();
        self.sync_remote();
        self.updates_start();
        self.power_start();
        // theme files and app colors: helper tools are involved, so never on the compositor thread
        crate::render::set_clear(&oxide_config::theme::palette(&self.config.theme).bg);
        // kitty windows started from now on read the standard (or the user's own) configuration
        oxide_config::defaults::apply_env(&self.config);
        let theme = self.config.theme.clone();
        std::thread::spawn(move || {
            let _ = oxide_config::theme::write_all(&theme);
        });
        std::env::set_var("XDG_SESSION_TYPE", "wayland");
        std::env::set_var("XDG_CURRENT_DESKTOP", "oxide");
        // LibreOffice draws its own title bar with the GTK backend; the Qt/KDE one follows the compositor's frame
        if std::env::var_os("SAL_USE_VCLPLUGIN").is_none() {
            let have = ["/usr/lib64/libreoffice/program/libvclplug_kf6lo.so", "/usr/lib/libreoffice/program/libvclplug_kf6lo.so"].iter().any(|p| std::path::Path::new(p).exists());
            if have {
                std::env::set_var("SAL_USE_VCLPLUGIN", "kf6");
            }
        }
        std::env::set_var("XCURSOR_THEME", &self.config.general.cursor_theme);
        std::env::set_var("XCURSOR_SIZE", self.config.general.cursor_size.to_string());
        for (k, v) in self.config.env.clone() {
            std::env::set_var(k, v);
        }
        // let portals and dbus-activated apps find this session
        self.spawn(
            "command -v dbus-update-activation-environment >/dev/null && \
             dbus-update-activation-environment --systemd WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XCURSOR_THEME XCURSOR_SIZE",
        );
        // portals (dark mode and file dialogs for Electron, Flutter and GTK apps) only start while a graphical
        // session target is active: Oxide brings one up, like other compositors do
        let wayland_socket = self.socket_name.clone();
        // (tests set OXIDE_TEST and must not touch the real session)
        if std::env::var_os("OXIDE_TEST").is_none() {
        std::thread::spawn(move || {
            if let Some(conf) = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))) {
                let unit = conf.join("systemd/user/oxide-session.target");
                let mut fresh = false;
                if !unit.exists() {
                    let _ = std::fs::create_dir_all(conf.join("systemd/user"));
                    fresh = std::fs::write(&unit, "[Unit]\nDescription=Oxide graphical session\nBindsTo=graphical-session.target\nWants=graphical-session-pre.target\nAfter=graphical-session-pre.target\n").is_ok();
                }
                // screen sharing and screenshots through xdg-desktop-portal-wlr (it uses Oxide's wlr-screencopy) when it
                // is installed, the rest through gtk/kde/gnome; and how the screen to share is chosen
                oxide_config::portals::write_configs(&conf);
                if fresh {
                    let _ = std::process::Command::new("systemctl").args(["--user", "daemon-reload"]).status();
                }
            }
            // the services must see the Wayland display: import it first, then start the target
            let _ = std::process::Command::new("sh")
                .arg("-c")
                .arg("timeout 10 dbus-update-activation-environment --systemd WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XCURSOR_THEME XCURSOR_SIZE 2>/dev/null; timeout 10 systemctl --user start oxide-session.target; timeout 10 systemctl --user try-restart xdg-desktop-portal-wlr.service 2>/dev/null")
                .env("WAYLAND_DISPLAY", &wayland_socket)
                .status();
        });
        }
        if self.config.general.xwayland {
            self.start_xwayland();
            // the shell and the autostart programs must start with DISPLAY in their environment (Steam, Wine, Unity... are X11
            // programs and open "a connection to X" from it): so they wait for XWayland, at most 3 seconds
            use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
            let _ = self.loop_handle.insert_source(Timer::from_duration(std::time::Duration::from_secs(3)), |_, _, state| {
                state.finish_startup();
                TimeoutAction::Drop
            });
        } else {
            self.finish_startup();
        }
    }

    /// The shell and the autostart programs start (once), when XWayland is ready and DISPLAY is set, or when it is not coming.
    pub fn finish_startup(&mut self) {
        if self.startup_done {
            return;
        }
        self.startup_done = true;
        self.shell_active = (self.config.shell.enabled, self.config.shell.active.clone());
        self.restart_shell();
        self.start_shell_watchdog();
        for cmd in self.config.exec_once.clone() {
            self.spawn(&cmd);
        }
        // the programs of the last session (desktop.restore_session), after the autostart ones
        self.session_restore();
        self.session_timer_start();
    }
}

impl Oxide {
    /// Forget an output (unplugged); windows stay on their workspace.
    pub fn remove_monitor(&mut self, output: &Output) {
        self.drop_output_global(output);
        self.space.unmap_output(output);
        // things that remember a monitor by its index: close them on the monitor that goes, shift the later ones
        if let Some(gone) = self.monitors.iter().position(|m| &m.output == output) {
            if self.overview.as_ref().is_some_and(|o| o.mon == gone) {
                self.overview = None;
            } else if let Some(o) = self.overview.as_mut().filter(|o| o.mon > gone) {
                o.mon -= 1;
            }
            if self.ws_anim.as_ref().is_some_and(|a| a.mon == gone) {
                self.ws_anim = None;
            } else if let Some(a) = self.ws_anim.as_mut().filter(|a| a.mon > gone) {
                a.mon -= 1;
            }
            if self.focused_mon > gone {
                self.focused_mon -= 1;
            }
        }
        if let Some(m) = self.monitors.iter().find(|m| &m.output == output) {
            self.monitor_ws.insert(output.name(), m.ws);
        }
        self.monitors.retain(|m| &m.output != output);
        if self.focused_mon >= self.monitors.len() {
            self.focused_mon = 0;
        }
        self.arrange();
    }

    /// Run `f` with the active backend's renderer (taken out of `self` so `f` may use `self`).
    pub fn with_renderer<R>(&mut self, f: impl FnOnce(&mut Self, &mut GlesRenderer) -> R) -> Option<R> {
        if let Some(mut w) = self.winit.take() {
            self.on_drm = self.winit_multi;
            let r = f(self, w.backend.renderer());
            self.winit = Some(w);
            return Some(r);
        }
        if let Some(mut d) = self.drm.take() {
            self.on_drm = true;
            let r = f(self, &mut d.renderer);
            self.drm = Some(d);
            return Some(r);
        }
        None
    }

    /// The renderer of whichever backend is active.
    pub fn renderer_mut(&mut self) -> Option<&mut GlesRenderer> {
        if self.winit.is_some() {
            return self.winit.as_mut().map(|w| w.backend.renderer());
        }
        self.drm_renderer()
    }
}

pub fn parse_mods(spec: &str) -> u8 {
    let mut mods = 0;
    for m in spec.split(|c| c == '+' || c == ' ').filter(|m| !m.is_empty()) {
        mods |= match m.to_ascii_uppercase().as_str() {
            "SUPER" | "LOGO" | "MOD4" | "WIN" => MOD_LOGO,
            "CTRL" | "CONTROL" => MOD_CTRL,
            "ALT" | "MOD1" => MOD_ALT,
            "SHIFT" => MOD_SHIFT,
            other => {
                warn!("unknown modifier {other:?}");
                0
            }
        };
    }
    mods
}

impl Oxide {
    /// Apply configured scale and position to the current outputs. Screens without a configured
    /// position are placed to the right of the ones before them.
    pub fn apply_monitors(&mut self) {
        let cfgs = self.config.monitors.clone();
        let mut next_x = 0;
        // in the order they are connected: a screen that was off for a while returns to its place, not to the end
        let order = self.connected_names();
        let mut monitors: Vec<&Monitor> = self.monitors.iter().collect();
        monitors.sort_by_key(|m| order.iter().position(|n| *n == m.output.name()));
        for m in monitors {
            let c = cfgs.iter().find(|c| c.name == m.output.name());
            // an output with no entry (or whose entry was removed) goes back to scale 1, it does not keep the last one
            let scale = c.map_or(1.0, |c| c.scale.clamp(0.25, 8.0));
            if (m.output.current_scale().fractional_scale() - scale).abs() > f64::EPSILON {
                m.output.change_current_state(None, None, Some(smithay::output::Scale::Fractional(scale)), None);
            }
            let pos = (c.and_then(|c| c.x).unwrap_or(next_x), c.and_then(|c| c.y).unwrap_or(0));
            m.output.change_current_state(None, None, None, Some(pos.into()));
            self.space.map_output(&m.output, pos);
            let width = self.space.output_geometry(&m.output).map_or(0, |g| g.size.w);
            next_x = next_x.max(pos.0 + width);
        }
        self.notify_scales();
        self.dirty = true;
    }

    /// Tell every surface which scale its output has now. Clients only learn the scale when their surface is created or enters
    /// an output; without this a surface made before the scale changed keeps drawing for the old one and is stretched
    /// (blurry or pixelated), and stays so when the scale is put back.
    pub fn notify_scales(&mut self) {
        use smithay::desktop::{layer_map_for_output, PopupManager};
        let mut jobs: Vec<(smithay::reexports::wayland_server::protocol::wl_surface::WlSurface, f64)> = vec![];
        for w in &self.wins {
            let mi = self.shown_on(w.ws).unwrap_or(self.focused_mon);
            let Some(m) = self.monitors.get(mi) else { continue };
            let sc = m.output.current_scale().fractional_scale();
            if let Some(root) = crate::wm::surface_of(&w.window) {
                for (popup, _) in PopupManager::popups_for_surface(&root) {
                    jobs.push((popup.wl_surface().clone(), sc));
                }
                jobs.push((root, sc));
            }
        }
        for m in &self.monitors {
            let sc = m.output.current_scale().fractional_scale();
            for l in layer_map_for_output(&m.output).layers() {
                jobs.push((l.wl_surface().clone(), sc));
            }
            if let Some(ls) = self.lock_surface_for(&m.output) {
                jobs.push((ls.wl_surface().clone(), sc));
            }
        }
        for (surface, sc) in jobs {
            crate::handlers::send_scale(&surface, sc);
        }
    }
}

impl Oxide {
    /// Work done after every event-loop dispatch: housekeeping, ipc push, flush.
    pub fn after_dispatch(&mut self) {
        self.popups.cleanup();
        if std::mem::take(&mut self.scroll_dirty) && self.monitors.iter().any(|m| self.layout_of(m.ws) == LayoutKind::Scrolling) {
            self.arrange();
        }
        self.sync_toplevels();
        self.space.refresh();
        self.broadcast_state();
        let _ = self.display_handle.flush_clients();
    }
}
