# Configuration reference

The file is `~/.config/oxide/oxide.toml` (`$XDG_CONFIG_HOME/oxide/oxide.toml`). Every key is optional: what you leave
out keeps its default. `oxide-ctl default-config` prints the complete default; [oxide.default.toml](oxide.default.toml)
is a copy. Edit by hand and run `oxide-ctl reload` (or `Super+Shift+R`), or use *Settings* (changes apply instantly
and are saved). The settings app and the file are two views of the same data.

## `[general]`

| Key | Default | |
|---|---|---|
| `gaps_in` / `gaps_out` | 7 / 3 | pixels between windows / around the screen edge |
| `border_size` | 2 | window border thickness |
| `active_border` | 3-color gradient | colors (`#rrggbb[aa]`) of the focused border; one color = solid |
| `border_angle` | 45 | gradient direction in degrees |
| `inactive_border` | `#4c566aaa` | border of other windows |
| `layout` | `dwindle` | `dwindle` or `master` (per workspace with `Super+Space`) |
| `focus_follows_mouse` | true | |
| `cursor_theme` / `cursor_size` | `default` / 24 | |
| `float_size` | 0.6 | default size of a floating window, as a fraction of the screen |
| `floating_mode` | false | a desktop like Windows or Plasma: every window opens as big as the screen allows and the windows lie over each other (move/resize with Super+drag or the edges), Alt+Tab opens a switcher with the app icons, no scratchpad (Settings > Layout, or the `toggle_window_mode` action) |
| `xwayland` | true | start XWayland for X11 apps |
| `scroll_workspaces` | true | `Super+scroll` switches workspaces |
| `switcher_scope` | `all` | which windows Alt+Tab (`cycle_windows`) goes through: `all` (every workspace; a window elsewhere is gone to when Alt is let go), `workspace` (the current one) or `app` (the focused app's windows) |

## `[layout]` (scrolling)

`general.layout = "scrolling"` (or the layout cards in Settings > Layout): every window is a column of `layout.scroll_width` (default `0.6`) of the screen's width on an endless strip; the strip slides so the focused window is in the middle (Super+Left/Right move the focus; the cycle-layout key goes dwindle, master, scrolling).

## `[desktop]`

| Key | Default | |
|---|---|---|
| `restore_places` | `false` | programs open where you last had them |
| `restore_session` | `false` | the programs open at logout start again at login, on their workspace (and floating place); saved to `$XDG_STATE_HOME/oxide/session.json` every minute and at quit; `oxide-ctl session save\|show\|clear` |
| `hot_corners.enabled`, `.delay_ms` (350) | `false` | corners of the screen run an action after the pointer rests there |
| `hot_corners.top_left` ... `bottom_right` | `"overview"` / empty | `overview`, `launcher`, `control`, `notifications`, `scratchpad`, `pin`, `lock` or empty |
| `night.enabled` | `false` | warm tint in the evening |
| `night.strength` | `0.5` | 0.1 to 1 |
| `night.mode`, `.from`, `.to` | `schedule`, `21:00`, `07:00` | `always`, or the local-time span (it may run over midnight) |

## `[floating]`

The floating window manager (used when `general.floating_mode = true`; chosen in Settings > Window manager).

| Key | Default | |
|---|---|---|
| `open` | `"maximized"` | how a new window opens: `maximized` (as big as the screen allows) or `centered` |
| `open_size` | `0.7` | size of a centered window, as a share of the screen |
| `keep_gaps` | `true` | leave the gaps and border of tiling around windows; off: right to the edge |
| `snap` | `true` | dragging a window against an edge or corner snaps it to a half, a quarter or the whole screen |
| `snap_distance` | `28` | how close (px) to the edge |
| `snap_preview` | `true` | show where it will land |
| `keyboard_snap` | `true` | Super+Left/Right/Up/Down snap, maximize and restore (the `snap_window` action) |
| `resize_zone` | `8` | width (px) of the zone around a window where its edges can be dragged |
| `switcher` | `true` | Alt+Tab shows the switcher with the apps' icons |

## `[decoration]`

`rounding` (12), `active_opacity` (1.0), `inactive_opacity` (0.94), `dim_inactive` (0.0), `telemetry` (true: borders
show builds, errors, calls and CPU load);
`[decoration.blur]` `enabled`, `size`, `passes`; `[decoration.shadow]` `enabled`, `range`, `color`.

## `[input]`

| Key | Default | |
|---|---|---|
| `kb_layout`, `kb_variant`, `kb_options` | detected from your system (`XKB_DEFAULT_LAYOUT`, `/etc/default/keyboard`, X11 config, console keymap), else `us` | xkb names, e.g. `kb_layout = "us,de"`, `kb_options = "grp:alt_shift_toggle"` |
| `repeat_rate` / `repeat_delay` | 25 / 600 | |
| `natural_scroll` | true | touchpads only |
| `mouse_natural_scroll` | false | mice and other wheels: set apart from the touchpad's |
| `swipe_fingers` | 3 | swipe sideways with this many fingers on a touchpad: next / previous workspace (0 = off) |
| `swipe_invert`, `swipe_distance` | false, 60 | reverse the direction; how far the fingers must travel |
| `tap_to_click`, `disable_while_typing` | true | touchpads |
| `sensitivity` | 0.0 | −1.0 … 1.0 |
| `accel_profile` | `flat` | `flat` or `adaptive` |
| `scroll_factor` | 1.0 | |
| `numlock_on_start` | false | |

## `[layout]`

`master_factor` (share of the screen for the master area), `split_ratio` (dwindle split for new windows),
`context_aware` (true: a window with an error or a call grows on its own), `focus_weight` (0.62: how much it takes).
See [WORKFLOW.md](WORKFLOW.md).

## `[[monitor]]`

By default every screen is used as it comes (preferred mode, placed to the right of the previous one). Add an
entry to change one:

```toml
[[monitor]]
name = "DP-1"        # as listed by `oxide-ctl displays`
width = 2560         # optional, together with height
height = 1440
refresh = 144.0      # optional: the nearest rate of that size is used
x = 0                # optional position; omit to place automatically
y = 0
scale = 1.25         # optional, 1.0

[[monitor]]
name = "eDP-1"
disabled = true      # turned off

[[monitor]]
name = "HDMI-A-1"
mirror = "DP-1"      # shows the picture of DP-1 instead of extending the desktop
```

Only `name` is required. Settings kept for a screen that is unplugged apply again when it returns.

* **Mode:** a size the screen does not offer (a typo, another screen on that connector, a mode that is gone after
  plugging in again), or no size, uses the mode the screen recommends. Without `refresh`: the recommended mode if it has
  that size, else the fastest one. `oxide-ctl displays` lists the modes.
* **`disabled`:** one screen always stays on. If the only enabled one is unplugged, a disabled one comes back (the
  built-in one first) and goes off again when the other returns.
* **`mirror`:** the picture keeps its shape, with black bars where it does not fit; windows and the pointer stay on the
  source. It needs a source that is connected, on, and not a mirror itself; otherwise the screen is used normally.
  A mirror has its own mode, but no position, scale or workspace.

*Settings → Displays* sets all of this, and asks "Keep these display settings?" after a change of mode, `disabled` or
`mirror`: without an answer within 15 seconds the old settings come back. A change in the file applies at once.

## `[theme]`

`preset` (`oxide`, `nord`, `gruvbox`, `catppuccin`, `tokyo`, `everforest`, `rose-pine`, `high-contrast`, or `auto` =
from wallpaper), `mode` (`dark`/`light`), `accent` (exactly `#rrggbb` to override; anything else is ignored),
`roundness` (0–20), `kitty` (terminal follows theme), `apps` (recolor GTK/Qt), `text_scale` (1.0; 0.8–1.6, the
shell's text size, see [ACCESSIBILITY.md](ACCESSIBILITY.md)). See [THEMING.md](THEMING.md).

## `[shell]`, `[own]`, `[terminal]`

```toml
[shell]
enabled = true            # run a shell at all
active = "oxide"          # a folder of ~/.config/oxide/shells (used when own.shell = true)

[own]                     # use your own files instead of Oxide's standard setup
shell = false             # your shell instead of the bundled one
kitty = false             # your ~/.config/kitty/kitty.conf
fish = false              # your ~/.config/fish/config.fish
gtk = false               # your gtk.css / settings.ini

[terminal]                # the standard kitty (ignored while own.kitty = true)
font = "monospace"; font_size = 12.0; opacity = 0.95; padding = 10
cursor = "beam"           # beam | block | underline
scrollback = 10000; greeting = false
```

## `[animations]`

See [ANIMATIONS.md](ANIMATIONS.md).

## `[[bind]]`, `[[mouse_bind]]`

See [SHORTCUTS.md](SHORTCUTS.md). When a new version adds a shell shortcut (such as `Super+O`) or an `Alt+I/J/K/L` key remap, it is added to an
existing file automatically, unless the key is already used by one of yours. Other defaults only apply to new files.

## `[[mode]]`

Binding modes (submaps): `name`, `[[mode.binds]]` in the `[[bind]]` form, and `exit` (keys that leave it, default
`["Escape"]`). Enter one with the `enter_mode` action. See [SHORTCUTS.md](SHORTCUTS.md#binding-modes).

## `[[rule]]`

Window rules; see [WINDOW-OPTIONS.md](WINDOW-OPTIONS.md).

`sticky = true` in a `[[rule]]` pins matching windows (floating, on every workspace); the `toggle_pin` action (Super+Ctrl+P) does it for the focused window.

## `[[scratchpad]]`

Groups of apps summoned and dismissed together with one key (`toggle_scratchpad` action); see
[WORKFLOW.md](WORKFLOW.md#macro-scratchpads).

## `[remote]`

`enabled` (false): run `oxide-remoted` so paired phones can see and control this PC; `anywhere` (false): also over
the internet (UPnP port forwarding, encrypted notes on `rendezvous`, default `https://ntfy.sh`); `phone_unlock` (false):
let a phone with the *unlock* permission unlock this PC; `clipboard_sync` (false). Per-phone permissions and
`allow_legacy_pairing` live in `remote.json` (Settings > Phone, or `oxide-remoted perm` / `legacy`); see [PHONE.md](PHONE.md).

## `[power]`

Performance profile, lid and idle. All of it is also in Settings > Power.

| Key | Default | Meaning |
|---|---|---|
| `profile` | `"normal"` | `"eco"` (no blur/shadows/telemetry, short animations, power-saver), `"normal"`, `"performance"` |
| `system_profile` | `true` | also set power-profiles-daemon (`powerprofilesctl`) |
| `auto_eco_below` | `0` | on battery below this percentage Eco switches on by itself (0 = never) |
| `lid_battery`, `lid_ac` | `"lock_suspend"`, `"lock"` | closing the lid: `lock_suspend`, `lock`, `suspend`, `nothing`, `system` (logind decides) |
| `lid_ignore_external` | `true` | with an external screen the lid does nothing |
| `lid_delay` | `0` | seconds the lid must stay closed |
| `lock_before_sleep` | `true` | lock before every sleep |
| `idle_lock_battery`, `idle_lock_ac` | `5`, `10` | minutes idle until the screen locks (0 = never) |
| `idle_suspend_battery`, `idle_suspend_ac` | `15`, `0` | minutes idle until sleep (0 = never) |
| `idle_inhibit_fullscreen` | `true` | no idle lock or sleep while a window is fullscreen |

Oxide holds logind's lid-switch inhibitor while a lid action is set, so the system does not sleep before the screen is locked.

## `[accessibility]`

Keyboard and mouse help, also in Settings > Theme > Accessibility. See [ACCESSIBILITY.md](ACCESSIBILITY.md).

| Key | Default | Meaning |
|---|---|---|
| `sticky_keys` | `false` | Shift, Ctrl, Alt or Super tapped on its own stays on for the next key; tapped twice it locks, a third time it is off |
| `slow_keys_ms` | `0` | a key counts only after it was held this many ms (0 = off; 300 is a usual start) |
| `bounce_keys_ms` | `0` | a key pressed again within this many ms after it was let go is ignored (0 = off; 300 is a usual start) |
| `middle_click_paste` | `true` | `false`: apps are not offered the primary selection, so middle-click pastes nothing |
| `zoom_step` | `0.5` | how much the screen magnifier zooms per `zoom_in` / `zoom_out` (or Super+Ctrl+scroll notch); 0.1 to 4, the factor goes from 1x (off) to 8x |

## `[update]`

`auto` (false): look for a new release every six hours, build and install it at the lowest priority, show what
changed at the next login; `repo` (`https://github.com/veelvoer/oxide`; https, ssh or `git@host:path` only), `branch`
(`main`), `tagged_only` (true: only release tags, not the head of `branch`), `signing_key` (empty; the 40-hex
fingerprint a release tag must be signed with), `verify_signatures` (false; true without a key accepts any key in
your keyring). A preset never changes this section. See [UPDATES.md](UPDATES.md).

## `exec_once` and `env`

```toml
exec_once = ["nm-applet --indicator", "swayidle -w"]   # run every time Oxide starts
env = [["GTK_THEME", "Adwaita:dark"], ["QT_QPA_PLATFORMTHEME", "qt6ct"]]   # for every app Oxide starts
```

## Other files in `~/.config/oxide/`

| File | |
|---|---|
| `wallpaper.json` | wallpaper of the default shell |
| `bar.json` | bar layout of the default shell |
| `launcher.json`, `launcher-history.json` | launcher options and most-used apps |
| `theme.json`, `kitty-theme.conf`, `auto-theme.json` | generated from `[theme]`; do not edit |
| `ai.toml`, `ai-chat.json`, `ai-memory.json` | the assistant |
| `ui.toml` | settings app state (Advanced on/off) |
| `shells/`, `active-shell`, `shell-backups/` | shells |
