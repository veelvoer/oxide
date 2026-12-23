# Tabbed window groups

A tab group puts several windows in one tile of the layout. Only one of them is shown; a strip of tabs above the tile
shows how many there are and which one you are looking at. It is the same idea as Hyprland groups, i3 / GlazeWM tabs
and the AeroSpace accordion.

| Keys | Action | Action name (oxide.toml, IPC) |
|---|---|---|
| `Super+G` | Make the focused window a group (one tab). On a grouped window it dissolves the group | `toggle_group` |
| `Super+Alt+I/J/K/L` | Put the window above / left / below / right into the focused window's group (it becomes a group first if it is not one) | `move_into_group` (`up`, `left`, `down`, `right`) |
| `Super+]`, `Super+[` | Next / previous tab (wraps around) | `group_next`, `group_prev` |
| `Super+Shift+G` | Take the focused window out of its group: it gets a tile of its own again | `leave_group` |

These are the defaults of a new config. An `oxide.toml` you already have keeps its own binds: add them in Settings >
Shortcuts or by hand:

```toml
[[bind]]
mods = "SUPER"
key = "g"
action = { type = "toggle_group" }
desc = "Make the window a tab group (or ungroup it)"

[[bind]]
mods = "SUPER"
key = "bracketright"
action = { type = "group_next" }
```

## How it behaves

* **One tile.** The group takes the place of one window in the layout (dwindle, master or scrolling). The tab strip
  (26 px) takes the top of the tile, the shown window the rest.
* **Hidden tabs.** The members that are not shown are unmapped, the way the windows of a hidden workspace are: they
  do not draw and get no input. They stay in Alt+Tab and in task bars; picking one there (or an app asking for the
  focus) shows that tab.
* **Joining.** The window that joins goes in behind the shown tab, without being shown. If it was the shown window
  of another group, it leaves that group (the other group then shows its next tab).
* **Closing.** When the shown window closes, its neighbour (the next tab, or the previous one for the last tab) is
  shown and gets the focus. A group whose last window closes is gone. A group of one window stays (one tab) until you
  press `Super+G` on it.
* **Moving.** A member sent to another workspace or screen leaves the group. When all members move together (show
  desktop) the group goes along. Moving the shown window around the layout (`Super+Ctrl+I/J/K/L`, dragging) moves the
  whole group.
* **Floating and fullscreen.** A floating group draws its tabs above the window. A fullscreen window hides its tabs.

## The tab strip

The compositor draws the tabs itself as plain rounded segments (the theme's rounding, capped at half the strip's
height): the shown tab in the theme's accent color (dimmer while the group does not have the focus), the others in the
inactive border color, a tab whose window asks for attention in the theme's warning red.

The compositor has no text rendering, so the tabs carry **no titles**. Rendering text in the compositor would mean a
font rasterizer and a glyph cache in the render path for one feature; the shell already draws text well. So the
groups are in the IPC state instead (`groups`: id, member uids in tab order, the shown uid, workspace, and the rect of
every tab), and a shell overlay can write the titles (from `windows`) on the tabs. See [IPC.md](IPC.md).

Not done yet: clicking a tab, and `Super+scroll` over the strip to switch tabs (`Super+scroll` switches workspaces
today). Both belong in the pointer handling (`input.rs`).

## Where the code is

* `crates/oxide-layout/src/tabs.rs`: the bookkeeping (`TabGroups`): toggle, join, leave, next / previous, the
  neighbour of a closed tab, keeping groups on one workspace, and the strip's geometry. Pure and unit tested
  (`cargo test -p oxide-layout`).
* `crates/oxide-compositor/src/tabs.rs`: the actions, the tab strip's drawing, the IPC info.
* `crates/oxide-compositor/src/wm.rs`: `arrange_windows` leaves the hidden tabs out and gives the strip its room;
  `focus_window` shows a hidden tab that gets the focus; closing a window shows its neighbour.
