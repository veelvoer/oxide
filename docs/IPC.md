# IPC and scripting

Oxide listens on a Unix socket, `$XDG_RUNTIME_DIR/oxide.sock` (override with `OXIDE_SOCKET`). Without
`XDG_RUNTIME_DIR` it is `/tmp/oxide-<uid>/oxide.sock`; that directory is created with mode 0700 and is not used when it
is not a directory owned by you (then IPC is off: set `XDG_RUNTIME_DIR`). The protocol is newline-delimited JSON: send
one request, read one response (`subscribe` keeps the connection open and pushes a `state` response after every change).

Limits: a request line is at most 1 MiB (a longer one closes the connection), at most 32 subscribers at once (the
33rd gets an error), and a client that does not read its reply within half a second loses it. Reading requests never
blocks the compositor.

## oxide-ctl

| Command | Does |
|---|---|
| `oxide-ctl state` | windows, workspaces, screens and focus as JSON |
| `oxide-ctl window <uid> <op>` | one window by the uid in `state`: `focus`, `close`, `float`, `tile`, `fullscreen`, `unfullscreen`, `maximize`, `minimize`, `restore` |
| `oxide-ctl displays` | every connected screen, also the ones that are off: make, model, size and modes as JSON |
| `oxide-ctl subscribe` | prints a state line after every change |
| `oxide-ctl get-config` / `set <file.toml>` / `reload` | read the live config, replace it (not saved), re-read the file |
| `oxide-ctl dispatch '<action json>'` | run an action, e.g. `'{"type":"workspace","arg":3}'`, `'{"type":"toggle_floating"}'` |
| `oxide-ctl workspace <n>`, `exec <cmd>` | shortcuts for two common actions |
| `oxide-ctl rule <app> floating=true workspace=2 opacity=0.9 blur=true` | set window rules (`key=-` removes one) |
| `oxide-ctl terminal [cmd…]` | open an installed terminal (optionally running a command) |
| `oxide-ctl files` | open a file manager |
| `oxide-ctl launcher` / `lock` | toggle the launcher, lock the screen (with fallbacks when no shell runs) |
| `oxide-ctl ipc <target> <fn> [args]` | call a function of the active shell |
| `oxide-ctl theme list` / `theme apply <palette>` | list palettes, apply one |
| `oxide-ctl clip …` | clipboard history helpers used by the shell |
| `oxide-ctl restart-shell` | restart the shell |
| `oxide-ctl import <hyprland\|sway\|i3\|niri> [file] [--write [--yes]]` | convert a Hyprland (`.lua` or `.conf`), sway, i3 or niri config; `--write` lists what it would run and asks first (`import-hyprland` is the old name) |
| `oxide-ctl input move X Y \| click X Y [button] \| dclick X Y \| scroll DX DY \| key NAME [mods…] \| type TEXT` | synthesize input (used by automation and the assistant) |
| `oxide-ctl unlock` | emergency: drop a screen lock whose locker is gone (crashed or killed; also from another TTY). While the locker still runs it is refused with an error: kill the locker (or the shell) first |
| `oxide-ctl default-config` | print the complete default config |
| `oxide-ctl binds [--json]` | every shortcut with its description and group (`Windows`, `Workspaces`, `Apps`, `System`); from the running compositor, else from the file. The shortcut sheet (`Super+/`) reads the JSON form |
| `oxide-ctl doctor` | check the system for missing tools |
| `oxide-ctl quit` | quit Oxide |

## Requests

`{"cmd": "<name>", …}`, names in snake_case:

| cmd | fields | response |
|---|---|---|
| `get_config` | | `{"status":"config","config":{…}}` |
| `set_config` | `config` | `{"status":"ok"}` (live only; the settings app saves); an error, and nothing applied, when it would turn off the last screen that is on |
| `reload` | | ok |
| `dispatch` | `action` | ok |
| `get_state` | | `{"status":"state","state":{…}}` |
| `subscribe` | | a `state` response now and on every change |
| `input` | `input` (`{"kind":"click","x":10,"y":20,"button":"left"}`, `move`, `button`, `dclick`, `scroll`, `key`, `type`) | ok |
| `restart_shell` | | ok |
| `set_rule` | `app_id`, `rule` (`floating`, `workspace`, `opacity`, `blur`), `clear` (field names) | ok; saved and applied |
| `capture_key`, `take_capture`, `cancel_capture` | | the shortcut recorder of the settings app |
| `record` | `dir`, `frames` | test aid: saves rendered frames (see CONTRIBUTING) |
| `binds` | | `{"status":"binds","binds":[{"mods":"SUPER","key":"q","desc":"Open a terminal","category":"Apps"}, …]}` (the live config) |
| `displays` | | `{"status":"displays","displays":[…]}`, see [Displays](#displays) |
| `test_displays` | `monitors` (the `[[monitor]]` entries), `seconds` (5 to 120, default 15) | ok; applied, and undone after `seconds` unless `keep_displays` comes first. An error when it would turn off the last screen that is on |
| `keep_displays` | | ok (live only, the caller saves); an error when no test is running any more |
| `revert_displays` | | ok; ends the test and goes back at once |
| `force_unlock` | | ok when nothing is locked or the lock's client is gone (then the lock is dropped); an error while the locker is alive |

Errors come back as `{"status":"error","message":"…"}`.

### State

```json
{ "active_workspace": 1, "layout": "dwindle",
  "focused": {"app_id": "kitty", "title": "~"},
  "workspaces": [{"id": 1, "windows": 2, "visible": true, "special": false}],
  "windows": [{"app_id": "kitty", "title": "~", "workspace": 1, "floating": false, "fullscreen": false,
               "focused": true, "geometry": [4, 40, 950, 1000], "rule": null}],
  "outputs": [{"name": "DP-1", "width": 1920, "height": 1080, "x": 0, "y": 0, "scale": 1.0, "refresh": 144.0,
               "workspace": 1, "focused": true}],
  "mode": null, "sticky": ["shift"], "sticky_locked": [], "zoom": 1.0,
  "groups": [{"id": 1, "members": [7, 9], "active": 7, "workspace": 1, "tabs": [[4, 40, 473, 26], [481, 40, 473, 26]]}] }
```

`groups` are the tabbed window groups ([GROUPS.md](GROUPS.md)): window uids in tab order, the shown one, and where
each tab is drawn (global logical px; empty while the group is not on screen). The compositor draws the tabs without
text, so a shell overlay can put the titles (from `windows`) on these rects.

`locked` is true while the screen is locked, by whatever lock screen.

`zoom` is the screen magnifier factor of the focused output (1.0 = off, up to 8.0; the value it is going to while it
animates), see [ACCESSIBILITY.md](ACCESSIBILITY.md#screen-magnifier).

### Displays

`outputs` in the state are the screens that are part of the desktop. `displays` lists every connected one, also those
that are off or mirror another:

```json
{ "name": "DP-1", "make": "Dell", "model": "DELL U2720Q", "width_mm": 597, "height_mm": 336,
  "modes": [{"width": 3840, "height": 2160, "refresh": 59.997, "preferred": true}],
  "current": {"width": 3840, "height": 2160, "refresh": 59.997, "preferred": true},
  "enabled": true, "mirror_of": null, "x": 0, "y": 0, "scale": 1.5 }
```

`make` and `model` come from the screen's EDID (empty without one; a maker Oxide does not know is its three-letter id).
`modes` is empty in a nested window, `current` is null while the screen is off, and `x`, `y`, `scale` are 0 for a screen
that is off or a mirror. A `test_displays` ends early when other display settings are applied (`set_config`, the file).

## Actions

`{"type": "<name>", "arg": <value>}`: `exec` (string), `close`, `toggle_floating`, `toggle_fullscreen`, `focus_dir` /
`move_dir` / `focus_monitor` / `move_to_monitor` (`left|right|up|down`), `workspace` / `move_to_workspace` (number),
`workspace_rel` / `workspace_existing` / `move_to_workspace_rel` (±1), `toggle_special`, `move_to_special`,
`cycle_layout`, `grow_master`, `shrink_master`, `reload_config`, `send_key` (string), `show_shortcuts` (the shell's
shortcut sheet), `focus_window` (a window `uid` from the state: goes to its workspace and focuses it), `cycle_windows` /
`cycle_app_windows` (±1), `enter_mode` (a `[[mode]]` name) / `exit_mode`, `toggle_group`, `move_into_group`
(`left|right|up|down`), `group_next`, `group_prev`, `leave_group` (tabbed groups, [GROUPS.md](GROUPS.md)), `zoom_in`, `zoom_out`, `zoom_reset` (screen magnifier), `chain` (a
list of actions, run in order), `quit`.

## Examples

```sh
# a bar widget: current workspace number
oxide-ctl state | jq .state.active_workspace

# react to changes
oxide-ctl subscribe | jq --unbuffered -r '.state.focused.title // ""'

# make Firefox always open on workspace 2
oxide-ctl rule firefox workspace=2
```
