//! ext-workspace-v1: the workspaces module of other shells' bars (waybar's `ext/workspaces`, DankMaterialShell, Noctalia,
//! ironbar) shows Oxide's workspaces and switches between them.
//!
//! Oxide's workspaces are numbers shared by all monitors (like Hyprland's): one exists while it holds windows or is on a
//! screen. Here every monitor is a workspace group; a workspace belongs to the monitor that shows it, else to the one that
//! last showed it, else to the focused one. The scratchpad (special) workspace and the macro scratchpads are not listed.
//!
//! As in toplevel_mgmt.rs nothing is pushed by the window manager: `sync` runs after every dispatch, compares with what each
//! client was last told and sends the difference, then `done`. Requests wait for `commit`, as the protocol says.
//! Hidden from sandboxed clients (`state::trusted`).
use std::collections::HashMap;

use oxide_config::SPECIAL_WS;
use smithay::{
    output::Output,
    reexports::{
        wayland_protocols::ext::workspace::v1::server::{
            ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1, GroupCapabilities},
            ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, WorkspaceCapabilities},
            ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
        },
        wayland_server::{
            backend::ClientId, protocol::wl_output::WlOutput, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New,
            Resource,
        },
    },
};

use crate::state::Oxide;

const VERSION: u32 = 1;

struct Group {
    output: Output,
    h: ExtWorkspaceGroupHandleV1,
    /// the client's wl_outputs it was told about (a bar may bind an output after the group was made)
    entered: Vec<WlOutput>,
}

struct Ws {
    id: u32,
    h: ExtWorkspaceHandleV1,
    /// ext_workspace_handle_v1::State bits
    state: u32,
    group: Option<Output>,
}

struct Mgr {
    res: ExtWorkspaceManagerV1,
    groups: Vec<Group>,
    wss: Vec<Ws>,
}

enum Pending {
    Activate(u32),
    /// output name, the name the bar asked for (Oxide makes a workspace by going to it: only numbers)
    Create(String, String),
}

#[derive(Default)]
pub struct ExtWorkspace {
    mgrs: Vec<Mgr>,
    /// requests waiting for their client's `commit`
    pending: Vec<(ClientId, Pending)>,
    /// workspace -> name of the output that last showed it
    last_out: HashMap<u32, String>,
}

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<Oxide, ExtWorkspaceManagerV1, _>(VERSION, ());
}

/// The workspaces as the bars should see them: (id, state bits, group output).
fn model(st: &mut Oxide) -> Vec<(u32, u32, Option<Output>)> {
    use ext_workspace_handle_v1::State;
    for m in &st.monitors {
        if m.ws < SPECIAL_WS {
            st.ext_workspace.last_out.insert(m.ws, m.output.name());
        }
    }
    let mut ids: Vec<u32> = st.wins.iter().map(|w| w.ws).chain(st.monitors.iter().map(|m| m.ws)).filter(|&id| id >= 1 && id < SPECIAL_WS).collect();
    ids.sort_unstable();
    ids.dedup();
    st.ext_workspace.last_out.retain(|id, _| ids.contains(id));
    ids.into_iter()
        .map(|id| {
            let mut bits = State::empty();
            if st.monitors.iter().any(|m| m.ws == id) {
                bits |= State::Active;
            }
            if st.wins.iter().any(|w| w.ws == id && w.urgent) {
                bits |= State::Urgent;
            }
            let group = st
                .monitors
                .iter()
                .find(|m| m.ws == id)
                .or_else(|| st.ext_workspace.last_out.get(&id).and_then(|n| st.monitors.iter().find(|m| &m.output.name() == n)))
                .or_else(|| st.monitors.get(st.focused_mon))
                .map(|m| m.output.clone());
            (id, bits.bits(), group)
        })
        .collect()
}

/// Bring every bound workspace client up to date (called after every dispatch).
pub fn sync(st: &mut Oxide) {
    if st.ext_workspace.mgrs.is_empty() {
        return;
    }
    let dh = st.display_handle.clone();
    let wanted = model(st);
    let outputs: Vec<Output> = st.monitors.iter().map(|m| m.output.clone()).collect();
    for mgr in st.ext_workspace.mgrs.iter_mut() {
        let Ok(client) = dh.get_client(mgr.res.id()) else { continue };
        let ver = mgr.res.version();
        let mut changed = false;

        // new monitors
        for o in &outputs {
            if mgr.groups.iter().any(|g| &g.output == o) {
                continue;
            }
            let Ok(h) = client.create_resource::<ExtWorkspaceGroupHandleV1, String, Oxide>(&dh, ver, o.name()) else { continue };
            mgr.res.workspace_group(&h);
            h.capabilities(GroupCapabilities::CreateWorkspace);
            mgr.groups.push(Group { output: o.clone(), h, entered: Vec::new() });
            changed = true;
        }
        for g in mgr.groups.iter_mut() {
            for wo in g.output.client_outputs(&client) {
                if !g.entered.contains(&wo) {
                    g.h.output_enter(&wo);
                    g.entered.push(wo);
                    changed = true;
                }
            }
        }
        let group_of = |groups: &[Group], o: &Option<Output>| o.as_ref().and_then(|o| groups.iter().find(|g| &g.output == o)).map(|g| g.h.clone());

        // workspaces that stopped existing
        let groups = &mgr.groups;
        mgr.wss.retain(|w| {
            if wanted.iter().any(|(id, _, _)| *id == w.id) {
                return true;
            }
            if let Some(g) = group_of(groups, &w.group) {
                g.workspace_leave(&w.h);
            }
            w.h.removed();
            changed = true;
            false
        });

        for (id, bits, group) in &wanted {
            match mgr.wss.iter_mut().find(|w| w.id == *id) {
                None => {
                    let Ok(h) = client.create_resource::<ExtWorkspaceHandleV1, u32, Oxide>(&dh, ver, *id) else { continue };
                    mgr.res.workspace(&h);
                    h.id(id.to_string());
                    h.name(id.to_string());
                    h.coordinates(id.to_ne_bytes().to_vec());
                    h.capabilities(WorkspaceCapabilities::Activate);
                    h.state(ext_workspace_handle_v1::State::from_bits_truncate(*bits));
                    if let Some(g) = group_of(&mgr.groups, group) {
                        g.workspace_enter(&h);
                    }
                    mgr.wss.push(Ws { id: *id, h, state: *bits, group: group.clone() });
                    changed = true;
                }
                Some(w) => {
                    if w.state != *bits {
                        w.h.state(ext_workspace_handle_v1::State::from_bits_truncate(*bits));
                        w.state = *bits;
                        changed = true;
                    }
                    if w.group != *group {
                        if let Some(g) = group_of(&mgr.groups, &w.group) {
                            g.workspace_leave(&w.h);
                        }
                        if let Some(g) = group_of(&mgr.groups, group) {
                            g.workspace_enter(&w.h);
                        }
                        w.group = group.clone();
                        changed = true;
                    }
                }
            }
        }

        // monitors that were unplugged (their workspaces have moved to another group above)
        mgr.groups.retain(|g| {
            if outputs.contains(&g.output) {
                return true;
            }
            for wo in &g.entered {
                if wo.is_alive() {
                    g.h.output_leave(wo);
                }
            }
            g.h.removed();
            changed = true;
            false
        });

        if changed {
            mgr.res.done();
        }
    }
}

/// Carry out what a client asked for, now that it committed.
fn apply(st: &mut Oxide, client: ClientId) {
    let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut st.ext_workspace.pending).into_iter().partition(|(c, _)| *c == client);
    st.ext_workspace.pending = rest;
    for (_, p) in mine {
        let (n, out) = match p {
            Pending::Activate(n) => (n, st.ext_workspace.last_out.get(&n).cloned()),
            Pending::Create(out, name) => match name.trim().parse::<u32>() {
                Ok(n) => (n, Some(out)),
                Err(_) => continue,
            },
        };
        if n == 0 || n >= SPECIAL_WS {
            continue;
        }
        // on the monitor whose bar was clicked (its group); one already on a screen is just focused there
        if st.shown_on(n).is_none() {
            if let Some(mi) = out.and_then(|o| st.monitors.iter().position(|m| m.output.name() == o)) {
                st.focused_mon = mi;
            }
        }
        st.switch_workspace(n);
        st.dirty = true;
    }
}

impl GlobalDispatch<ExtWorkspaceManagerV1, ()> for Oxide {
    fn bind(
        state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<ExtWorkspaceManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let res = data_init.init(resource, ());
        // the groups and workspaces are sent in the next sync (right after this dispatch)
        state.ext_workspace.mgrs.push(Mgr { res, groups: Vec::new(), wss: Vec::new() });
    }

    /// sandboxed (security-context) clients cannot switch workspaces
    fn can_view(client: Client, _global_data: &()) -> bool {
        crate::state::trusted(&client)
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for Oxide {
    fn request(
        state: &mut Self,
        client: &Client,
        res: &ExtWorkspaceManagerV1,
        request: ext_workspace_manager_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            ext_workspace_manager_v1::Request::Commit => apply(state, client.id()),
            ext_workspace_manager_v1::Request::Stop => {
                state.ext_workspace.mgrs.retain(|m| &m.res != res);
                res.finished();
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, client: ClientId, res: &ExtWorkspaceManagerV1, _data: &()) {
        state.ext_workspace.mgrs.retain(|m| &m.res != res);
        state.ext_workspace.pending.retain(|(c, _)| *c != client);
    }
}

impl Dispatch<ExtWorkspaceGroupHandleV1, String> for Oxide {
    fn request(
        state: &mut Self,
        client: &Client,
        _res: &ExtWorkspaceGroupHandleV1,
        request: ext_workspace_group_handle_v1::Request,
        output: &String,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let ext_workspace_group_handle_v1::Request::CreateWorkspace { workspace } = request {
            state.ext_workspace.pending.push((client.id(), Pending::Create(output.clone(), workspace)));
        }
    }
}

impl Dispatch<ExtWorkspaceHandleV1, u32> for Oxide {
    fn request(
        state: &mut Self,
        client: &Client,
        _res: &ExtWorkspaceHandleV1,
        request: ext_workspace_handle_v1::Request,
        id: &u32,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        // deactivate, assign and remove are not offered (capabilities): Oxide's workspaces come and go with their windows
        if let ext_workspace_handle_v1::Request::Activate = request {
            state.ext_workspace.pending.push((client.id(), Pending::Activate(*id)));
        }
    }
}
