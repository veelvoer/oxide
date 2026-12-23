# Third-party bars and shells (waybar, DankMaterialShell, Noctalia, ironbar)

Oxide ships its own shell, but you can run any Wayland bar or desktop shell that uses the common wlroots/ext
protocols instead (or next to it). This page lists what Oxide offers them and what still does not work.

## Protocols a bar can use

| Protocol | What a bar does with it | Bar module |
|---|---|---|
| `zwlr_layer_shell_v1` | put the bar, docks, launchers and notifications on the screen | all |
| `ext_workspace_manager_v1` (ext-workspace-v1) | list workspaces per monitor, show the active and urgent ones, switch by click | waybar `ext/workspaces`, ironbar `workspaces`, DMS, Noctalia |
| `zwlr_foreign_toplevel_manager_v1` (v3) | list windows; activate, close, minimize, maximize, fullscreen them | waybar `wlr/taskbar`, ironbar `focused`/`launcher`, sfwbar, nwg-panel, DMS, Noctalia |
| `ext_foreign_toplevel_list_v1` | read-only window list | newer task bars, `lswt` |
| `zwlr_screencopy_manager_v1` | window/screen previews, screenshot tools (`grim`) | — |
| `zwlr_data_control_manager_v1` | clipboard history (`cliphist`, `wl-paste --watch`) | clipboard modules |
| `ext_idle_notifier_v1`, idle-inhibit | idle daemons, "caffeine" toggles | `idle_inhibitor` |
| `ext_session_lock_v1` | lock screens (`swaylock`, `hyprlock`, shell lock screens) | — |

The controlling ones (layer-shell, both window lists, ext-workspace, screencopy, data-control, session-lock) are hidden
from sandboxed (Flatpak / security-context) clients.

### How Oxide maps onto them

* **Workspaces.** Oxide's workspaces are numbers shared by all monitors (as in Hyprland). Each monitor is one workspace
  group. A workspace belongs to the monitor that shows it, else to the monitor that last showed it, else to the focused
  one. A workspace exists while it holds windows or is on a screen; its id and name are its number, its coordinate is
  that number too. State: `active` = shown on a monitor, `urgent` = a window on it asked for attention. The scratchpad
  workspace and macro scratchpads are not listed.
  * `activate` switches to the workspace, on the monitor of the bar that was clicked (a workspace already shown
    somewhere just gets the focus there).
  * `create_workspace` with a number goes to that workspace (Oxide makes workspaces by going to them). Names that are not
    numbers are ignored.
  * `deactivate`, `assign` and `remove` are not offered (the capabilities say so): workspaces come and go with their
    windows.
* **Windows.** One handle per window with title, app id, the monitors it is shown on, and the states
  `activated` (has the focus), `maximized` (floats over the whole usable area), `minimized` (sent to the scratchpad and
  not shown), `fullscreen`.
  * `activate`: goes to the window's workspace and focuses it; a minimized window comes back to the current workspace.
  * `close`, `set/unset_fullscreen`, `set_minimized` (to the scratchpad), `unset_minimized` (back to the current
    workspace).
  * `set_maximized` floats the window over the usable area (not under the bar); `unset_maximized` puts it back the way it
    was before (tiled or floating where it was).

## Using waybar

Turn off the bundled bar so they do not overlap: *Settings → Advanced → Shells*, or in `~/.config/oxide/oxide.toml`:

```toml
[shell]
enabled = false            # no bundled shell (bar, launcher, notifications); or keep it and only run waybar next to it

exec_once = ["waybar"]
```

`~/.config/waybar/config.jsonc`:

```jsonc
{
  "layer": "top",
  "position": "top",
  "height": 30,
  "modules-left": ["ext/workspaces", "wlr/taskbar"],
  "modules-center": ["clock"],
  "modules-right": ["idle_inhibitor", "pulseaudio", "network", "battery", "tray"],

  "ext/workspaces": {
    "format": "{name}",
    "on-click": "activate"
  },

  "wlr/taskbar": {
    "format": "{icon}",
    "icon-size": 18,
    "tooltip-format": "{title}",
    "on-click": "activate",
    "on-click-middle": "close",
    "on-click-right": "minimize-raise",
    "ignore-list": []
  },

  "clock": { "format": "{:%a %d %b  %H:%M}" },
  "tray": { "spacing": 8 }
}
```

Waybar's `hyprland/*` and `sway/*` modules do not work (they talk to those compositors' own sockets). For the
current layout or keyboard layout use a `custom` module that reads `oxide-ctl` output (see [IPC.md](IPC.md)).

## DankMaterialShell, Noctalia, ironbar

These are Quickshell- or GTK-based shells that detect the compositor. On Oxide they fall back to the generic protocols
above: workspaces and the task bar work through ext-workspace and wlr-foreign-toplevel-management. Quickshell-based
ones can be installed as an Oxide shell (*Settings → Advanced → Shells*, see [SHELLS.md](SHELLS.md)) so Oxide starts
and restarts them; others go in `exec_once`.

## What does not work yet

* Compositor-specific features of these shells (niri/Hyprland IPC: per-workspace window previews from the compositor,
  keyboard-layout and submap/mode widgets, overview toggles) — they need Oxide's own IPC.
* Moving a workspace to another monitor from the bar (`assign`), removing workspaces, and named (non-number) workspaces.
* `set_fullscreen` on a chosen output: the window goes fullscreen on its own monitor.
* `set_rectangle` (where the task bar button is, for minimize animations) is accepted and ignored.
* The `parent` event (dialogs grouped under their window) is not sent; every window is listed on its own.
* A bar that binds a monitor's `wl_output` after a window was announced does not get that window's `output_enter` until
  the window moves; bars that filter by output (`"all-outputs": false`) may miss it until then.
* No ext-image-copy-capture yet (window thumbnails of newer shells); wlr-screencopy only captures outputs.
