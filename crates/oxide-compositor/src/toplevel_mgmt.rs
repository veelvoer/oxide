//! wlr-foreign-toplevel-management (v3): the task bars of other shells (waybar's `wlr/taskbar`, DankMaterialShell,
//! Noctalia, ironbar, sfwbar, nwg-panel) list the windows and activate, close, minimize, maximize or fullscreen them.
//! ext-foreign-toplevel-list (protocols.rs) only lists; this one also controls.
//!
//! Nothing here is pushed by the window manager: `sync` runs after every dispatch (from `sync_toplevels`), compares what
//! each window looks like now with what was last told and sends the difference. Requests go through `window_op`, the same
//! path the shell and the assistant use. Hidden from sandboxed clients (`state::trusted`).
use std::collections::HashMap;

use oxide_config::SPECIAL_WS;
use smithay::{
    output::Output,
    reexports::wayland_server::{backend::ClientId, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource},
    utils::{Logical, Rectangle},
};
use wayland_protocols_wlr::foreign_toplevel::v1::server::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

use crate::state::Oxide;

const VERSION: u32 = 3;

/// What a window looked like when the task bars were last told.
#[derive(Clone, PartialEq, Default)]
struct Snap {
    title: String,
    app_id: String,
    /// zwlr_foreign_toplevel_handle_v1::State values
    states: Vec<u32>,
    /// the outputs it is shown on
    outputs: Vec<Output>,
}

struct Entry {
    handles: Vec<ZwlrForeignToplevelHandleV1>,
    sent: Snap,
}

#[derive(Default)]
pub struct ToplevelMgmt {
    managers: Vec<ZwlrForeignToplevelManagerV1>,
    /// bound since the last sync: they get every window first
    fresh: Vec<ZwlrForeignToplevelManagerV1>,
    /// by window uid
    wins: HashMap<u64, Entry>,
    /// floating state and geometry before a task bar maximized the window (given back on unmaximize)
    saved: HashMap<u64, (bool, Option<Rectangle<i32, Logical>>)>,
}

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<Oxide, ZwlrForeignToplevelManagerV1, _>(VERSION, ());
}

/// The usable area of the monitor that shows workspace `ws` (not under the bar); as `window_op("maximize")` uses it.
fn usable_area(st: &Oxide, ws: u32) -> Option<Rectangle<i32, Logical>> {
    let m = st.monitors.get(st.shown_on(ws).unwrap_or(st.focused_mon))?;
    let og = st.space.output_geometry(&m.output)?;
    let zone = smithay::desktop::layer_map_for_output(&m.output).non_exclusive_zone();
    Some(Rectangle::new(og.loc + zone.loc, zone.size))
}

fn snapshot(st: &Oxide, i: usize) -> Snap {
    use zwlr_foreign_toplevel_handle_v1::State;
    let w = &st.wins[i];
    let (app_id, title) = crate::wm::window_info(&w.window);
    let shown = st.shown_on(w.ws).is_some();
    let mut states = Vec::new();
    if w.floating && !w.fullscreen && w.float_geo.is_some() && w.float_geo == usable_area(st, w.ws) {
        states.push(State::Maximized as u32);
    }
    if w.ws == SPECIAL_WS && !shown {
        states.push(State::Minimized as u32);
    }
    if st.focus.as_ref() == Some(&w.window) {
        states.push(State::Activated as u32);
    }
    if w.fullscreen {
        states.push(State::Fullscreen as u32);
    }
    let outputs = st.monitors.iter().filter(|m| m.ws == w.ws || m.overlay == Some(w.ws)).map(|m| m.output.clone()).collect();
    Snap { title, app_id, states, outputs }
}

fn state_bytes(states: &[u32]) -> Vec<u8> {
    states.iter().flat_map(|s| s.to_ne_bytes()).collect()
}

fn send_outputs(h: &ZwlrForeignToplevelHandleV1, outputs: &[Output], enter: bool) {
    let Some(client) = h.client() else { return };
    for o in outputs {
        for wo in o.client_outputs(&client) {
            if enter {
                h.output_enter(&wo);
            } else {
                h.output_leave(&wo);
            }
        }
    }
}

fn send_full(h: &ZwlrForeignToplevelHandleV1, s: &Snap) {
    h.title(s.title.clone());
    h.app_id(s.app_id.clone());
    send_outputs(h, &s.outputs, true);
    h.state(state_bytes(&s.states));
    h.done();
}

fn new_handle(dh: &DisplayHandle, mgr: &ZwlrForeignToplevelManagerV1, uid: u64) -> Option<ZwlrForeignToplevelHandleV1> {
    let client = dh.get_client(mgr.id()).ok()?;
    let h = client.create_resource::<ZwlrForeignToplevelHandleV1, u64, Oxide>(dh, mgr.version(), uid).ok()?;
    mgr.toplevel(&h);
    Some(h)
}

/// Bring every bound task bar up to date with the windows (called after every dispatch).
pub fn sync(st: &mut Oxide) {
    if st.toplevel_mgmt.managers.is_empty() && st.toplevel_mgmt.fresh.is_empty() {
        st.toplevel_mgmt.wins.clear();
        return;
    }
    let dh = st.display_handle.clone();
    let now: Vec<(u64, Snap)> = (0..st.wins.len())
        .map(|i| (st.wins[i].uid, snapshot(st, i)))
        // like the ext list: a window that has not said who it is yet is not announced
        .filter(|(uid, s)| !(s.title.is_empty() && s.app_id.is_empty()) || st.toplevel_mgmt.wins.contains_key(uid))
        .collect();
    let tm = &mut st.toplevel_mgmt;

    // closed windows
    tm.wins.retain(|uid, e| {
        let alive = now.iter().any(|(u, _)| u == uid);
        if !alive {
            for h in &e.handles {
                h.closed();
            }
        }
        alive
    });
    tm.saved.retain(|uid, _| now.iter().any(|(u, _)| u == uid));

    // task bars that just bound get the windows already known
    let fresh = std::mem::take(&mut tm.fresh);
    for mgr in &fresh {
        for (uid, e) in tm.wins.iter_mut() {
            if let Some(h) = new_handle(&dh, mgr, *uid) {
                send_full(&h, &e.sent);
                e.handles.push(h);
            }
        }
    }
    tm.managers.extend(fresh);

    for (uid, snap) in now {
        match tm.wins.get_mut(&uid) {
            None => {
                let mut handles = Vec::new();
                for mgr in &tm.managers {
                    if let Some(h) = new_handle(&dh, mgr, uid) {
                        send_full(&h, &snap);
                        handles.push(h);
                    }
                }
                tm.wins.insert(uid, Entry { handles, sent: snap });
            }
            Some(e) if e.sent != snap => {
                let left: Vec<Output> = e.sent.outputs.iter().filter(|o| !snap.outputs.contains(o)).cloned().collect();
                let entered: Vec<Output> = snap.outputs.iter().filter(|o| !e.sent.outputs.contains(o)).cloned().collect();
                for h in &e.handles {
                    if e.sent.title != snap.title {
                        h.title(snap.title.clone());
                    }
                    if e.sent.app_id != snap.app_id {
                        h.app_id(snap.app_id.clone());
                    }
                    send_outputs(h, &left, false);
                    send_outputs(h, &entered, true);
                    if e.sent.states != snap.states {
                        h.state(state_bytes(&snap.states));
                    }
                    h.done();
                }
                e.sent = snap;
            }
            Some(_) => {}
        }
    }
}

impl GlobalDispatch<ZwlrForeignToplevelManagerV1, ()> for Oxide {
    fn bind(
        state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrForeignToplevelManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let mgr = data_init.init(resource, ());
        // the windows are sent in the next sync (right after this dispatch)
        state.toplevel_mgmt.fresh.push(mgr);
    }

    /// sandboxed (security-context) clients cannot see or control other programs' windows
    fn can_view(client: Client, _global_data: &()) -> bool {
        crate::state::trusted(&client)
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Oxide {
    fn request(
        state: &mut Self,
        _client: &Client,
        mgr: &ZwlrForeignToplevelManagerV1,
        request: zwlr_foreign_toplevel_manager_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Request::Stop = request {
            let tm = &mut state.toplevel_mgmt;
            tm.managers.retain(|m| m != mgr);
            tm.fresh.retain(|m| m != mgr);
            mgr.finished();
        }
    }

    fn destroyed(state: &mut Self, _client: ClientId, mgr: &ZwlrForeignToplevelManagerV1, _data: &()) {
        let tm = &mut state.toplevel_mgmt;
        tm.managers.retain(|m| m != mgr);
        tm.fresh.retain(|m| m != mgr);
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, u64> for Oxide {
    fn request(
        state: &mut Self,
        _client: &Client,
        _handle: &ZwlrForeignToplevelHandleV1,
        request: zwlr_foreign_toplevel_handle_v1::Request,
        uid: &u64,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Request;
        let uid = *uid;
        let Some(i) = state.wins.iter().position(|w| w.uid == uid) else { return };
        let minimized = state.wins[i].ws == SPECIAL_WS && state.shown_on(SPECIAL_WS).is_none();
        let r = match request {
            // a minimized window comes back to the current workspace; any other is gone to (its workspace is switched to)
            Request::Activate { .. } => state.window_op(uid, if minimized { "restore" } else { "focus" }, None, None),
            Request::Close => state.window_op(uid, "close", None, None),
            Request::SetMinimized => state.window_op(uid, "minimize", None, None),
            Request::UnsetMinimized => {
                if minimized {
                    state.window_op(uid, "restore", None, None)
                } else {
                    Ok(())
                }
            }
            Request::SetFullscreen { .. } => state.window_op(uid, "fullscreen", None, None),
            Request::UnsetFullscreen => state.window_op(uid, "unfullscreen", None, None),
            Request::SetMaximized => {
                let before = (state.wins[i].floating, state.wins[i].float_geo);
                state.toplevel_mgmt.saved.entry(uid).or_insert(before);
                state.window_op(uid, "maximize", None, None)
            }
            Request::UnsetMaximized => {
                // back to how it was before; a window maximized some other way floats at its default place
                let (floating, geo) = state.toplevel_mgmt.saved.remove(&uid).unwrap_or((true, None));
                state.wins[i].floating = floating;
                state.wins[i].float_geo = geo;
                state.arrange();
                state.dirty = true;
                Ok(())
            }
            // where a task bar button is (for minimize animations): not used
            Request::SetRectangle { .. } => Ok(()),
            Request::Destroy => Ok(()),
            _ => Ok(()),
        };
        if let Err(e) = r {
            tracing::debug!("foreign toplevel request: {e}");
        }
    }

    fn destroyed(state: &mut Self, _client: ClientId, handle: &ZwlrForeignToplevelHandleV1, uid: &u64) {
        if let Some(e) = state.toplevel_mgmt.wins.get_mut(uid) {
            e.handles.retain(|h| h != handle);
        }
    }
}
