# Shortcuts

`Super` is the Windows key. Everything here is a default: change, remove or add shortcuts in
*Settings → Shortcuts* (click a shortcut, press the keys you want) or as `[[bind]]` entries in `oxide.toml`.
Shortcuts that use `Super`, and the media keys, keep working while a popup (launcher, quick settings, …) is open.

On layouts where the number row needs Shift (AZERTY, for example) `Super+1…9` still works: the digit shortcuts
follow the key's **position** on the keyboard.

## Programs

| Keys | Action |
|---|---|
| `Super+Q` | Terminal (the first of `$TERMINAL`, kitty, foot, alacritty, wezterm, ghostty, … that is installed) |
| `Super+E` | Files (a terminal file manager such as yazi or ranger when installed, else your desktop's) |
| `Super+R`, `Alt+Space`, `Super+D` | App launcher |
| `Super+,` | Settings |
| `Super+A` | Assistant (press again to close; while the chat is open but unfocused it takes the cursor back) |
| `Super+Z` | Quick settings |
| `Super+O` | Options for the focused window |
| `Super+P` | Your phone's screen in a window (scrcpy) |
| `Super+Tab` | Overview: all workspaces, drag windows between them ([more](WORKFLOW.md)) |
| `Super+/` | The shortcut sheet: every shortcut of your config, searchable (type part of what it does or of its keys) |
| hold `Super` | HUD with time, workspaces and shortcuts (when the bar is hidden) |
| `Super+Shift+V` | Clipboard history |
| `Super+N`, `Super+Shift+X` | Lock the screen |
| `Super+Shift+N` | Notifications (arrows choose, `Enter` opens one, `Tab` reaches its buttons, `Delete` removes it) |
| `Print` | Screenshot of an area (to the clipboard; needs `grim`, `slurp` and `wl-clipboard`; `Escape` cancels) |
| `Shift+Print` | Screenshot panel: area, window or whole screen; copy, save to `~/Pictures/Screenshots` or annotate; after 3 or 10 seconds; or record a video (`Shift+Print` again stops it, or cancels the countdown) |

## Windows

| Keys | Action |
|---|---|
| `Super+C` | Close |
| `Super+V` | Float / tile |
| `Super+F` | Fullscreen |
| `Super+Arrows` or `Super+I/J/K/L` | Focus up / left / down / right |
| `Super+Ctrl+I/J/K/L` | Move the window |
| `Super+G` | Make the window a tab group: one tile, one window shown, tabs above it (again: ungroup) ([more](GROUPS.md)) |
| `Super+Alt+I/J/K/L` | Put the window above / left / below / right into this tab group |
| `Super+]`, `Super+[` | Next / previous tab of the group |
| `Super+Shift+G` | Take the window out of its tab group |
| `` Super+` `` | Next window of the same app (on any workspace) |
| `Super+Space` | Switch dwindle ↔ master layout (for this workspace) |
| `Super+-`, `Super+=` | Shrink / grow the main area |
| `Super+Left drag` | Move (the window floats) |
| `Super+Right drag` | Resize |

## Workspaces and screens

| Keys | Action |
|---|---|
| `Super+1…9` | Go to workspace |
| `Super+Shift+1…9` | Send the window to a workspace |
| `Super+Shift+L` / `Super+Shift+J` | Next / previous workspace |
| `Super+Shift+Alt+L` / `Super+Shift+Alt+J` | Send the window to the next / previous workspace |
| `Super+scroll` | Next / previous workspace |
| `Alt+Tab` | Show / hide the scratchpad workspace |
| `Super+Shift+S` | Send the window to the scratchpad |
| `Super+Shift+Left/Right` | Focus the screen on the left / right |
| `Super+Ctrl+Left/Right` | Send the window to the screen on the left / right |
| `Super+Alt+=`, `Super+Alt+-` | Screen magnifier: zoom in / out around the pointer, up to 8x ([more](ACCESSIBILITY.md#screen-magnifier)) |
| `Super+Ctrl+scroll` | Zoom in / out |
| `Super+0` | Turn the zoom off |

The screen under the mouse pointer is the active one: new windows open there.

## Keyboard helpers

`Alt+I/J/K/L` act as the arrow keys in every app (add `Shift` to select, `Ctrl` to jump by word with J/L).

## Media and hardware keys

Volume up/down/mute (PipeWire `wpctl`, falling back to PulseAudio `pactl`), microphone mute, brightness
up/down (`brightnessctl`), play/pause/next/previous (`playerctl`).

## Session

| Keys | Action |
|---|---|
| `Super+Shift+R` | Reload the config |
| `Super+M` | Quit Oxide |
| `Ctrl+Alt+F1…F12` | Switch virtual terminal |

## Writing your own

In `oxide.toml`:

```toml
[[bind]]
mods = "SUPER+SHIFT"        # SUPER, CTRL, ALT, SHIFT joined with +
key  = "b"                  # an xkb key name: b, Return, F5, XF86AudioMute …
[bind.action]
type = "exec"               # run a command
arg  = "firefox"
```

Several actions on one key: give `action` a list. They run in order; a file with one action keeps the single form.

```toml
[[bind]]
mods = "SUPER+SHIFT"
key = "b"
action = [{ type = "workspace", arg = 3 }, { type = "exec", arg = "firefox" }]
desc = "Browser on workspace 3"
```

`desc = "Browser"` (optional) is the text the shortcut sheet (`Super+/`) shows; without it a description is made from
the action. The sheet reads the binds each time it opens, so a new `[[bind]]` shows up as soon as the file is saved.

Actions: `exec` (command), `close`, `toggle_floating`, `toggle_fullscreen`, `focus_dir` / `move_dir` (`left`, `right`,
`up`, `down`), `workspace` (number), `move_to_workspace`, `workspace_rel`, `workspace_existing`,
`move_to_workspace_rel`, `toggle_special`, `move_to_special`, `focus_monitor`, `move_to_monitor`, `cycle_layout`,
`grow_master`, `shrink_master`, `reload_config`, `send_key` (press another key for the app, e.g. `alt+Left`),
`show_shortcuts` (the shortcut sheet), `cycle_windows` / `cycle_app_windows` (±1), `focus_window` (a window uid), `quit`.
`enter_mode` (a mode's name) / `exit_mode`: see below.
Mouse binds are `[[mouse_bind]]` with `button` (`left`, `right`, `middle`) and `action` (`move_window`,
`resize_window`).

## Binding modes

A mode (a "submap") gives keys a second meaning for a while: enter it with a shortcut, then plain keys do the mode's
things, every other key is held back from the apps (modifiers still pass, and the normal shortcuts keep working), and
`Escape` (or the mode's `exit` keys) leaves it. The bar shows the mode's name while it is active. None is set up by
default; this one makes `Super+Shift+M` a resize mode where the arrow keys change the main area:

```toml
[[bind]]
mods = "SUPER+SHIFT"
key = "m"
action = { type = "enter_mode", arg = "resize" }
desc = "Resize mode"

[[mode]]
name = "resize"
exit = ["Escape", "Return"]

[[mode.binds]]
mods = ""
key = "Left"
action = { type = "shrink_master" }

[[mode.binds]]
mods = ""
key = "Right"
action = { type = "grow_master" }

[[mode.binds]]
mods = ""
key = "space"
action = [{ type = "cycle_layout" }, { type = "exit_mode" }]
desc = "Next layout and leave"
```

The shortcut sheet (`Super+/`) lists a mode's keys under "Mode: resize".

