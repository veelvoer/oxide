# Getting started

A five minute tour. Keys use `Super` (the Windows key).

## The desktop

* **Open a terminal** with `Super+Q`. Open another: the screen is split automatically (dwindle layout: each new
  window halves the one that has focus). `Super+Space` switches to the **master** layout (one big window, the
  rest stacked beside it).
* **Move focus** with `Super+Arrows` (or `Super+I/J/K/L`), **move the window** with `Super+Ctrl+I/J/K/L`, **resize**
  the main area with `Super+-` and `Super+=`. With the mouse: hold `Super` and drag with the left button to
  move a window (it floats), the right button to resize.
* **Close** a window with `Super+C`, **fullscreen** with `Super+F`, **float/tile** with `Super+V`.
* **Workspaces**: `Super+1…9` switch, `Super+Shift+1…9` send the window there. There is no limit and empty
  workspaces cost nothing. `Alt+Tab` shows a scratchpad; `Super+Shift+S` sends a window to it.

## Per-window options (`Super+O`)

Focus a window and press `Super+O` (or click the window title in the bar). A panel hangs from the window:

* **This window**: Float · Fullscreen · Close · Send to workspace 1–6. These act now.
* **Always, for this app**: *Open floating*, *Open on workspace*, *See-through*, *Blur behind*. Switch one on
  and every window of that app follows it from then on. *Undo* reverts your last change, *Forget these settings*
  clears them all. See [WINDOW-OPTIONS.md](WINDOW-OPTIONS.md).

## The shell

At your first login a small card shows three hints (hold `Super` for all shortcuts; `Super+R` apps, `Super+,`
settings, `Super+Z` quick settings; the look is in *Settings → Theme*). It shows once: "Got it" or "Show me the
shortcuts" remembers that in `~/.local/state/oxide/welcome-seen` (delete the file to see it again).

* **Bar** (top): launcher button, workspaces, window title, clock (click for the calendar), tray, quick settings
  (Wi-Fi, Bluetooth, sound, battery), notifications, assistant. Change what it shows and where in
  *Settings → Bar* by dragging modules around.
* **Launcher** (`Super+R`, `Alt+Space` or `Super+D`): type to search apps and open windows (a window that matches is listed first; Enter goes to it, on its workspace), do maths (`2+3*4`), run a command
  (start with `>`), or search the web. Arrows and Enter pick; Esc closes.
* **Quick settings** (`Super+Z`): Wi-Fi (or *Wired* on a cable) and Bluetooth (click the round icon to switch, the
  tile to see the list; a lock marks secured networks), VPN, airplane mode, Do not disturb, volume and microphone
  (the arrow lists the devices), brightness, notifications, Lock / Log out / Restart / Shut down. A missing service
  (NetworkManager, PipeWire, brightnessctl) shows *Not available* and the fix instead of a dead control.
* **Shortcut sheet** (`Super+/`): every shortcut of your config with what it does; type to search. See
  [SHORTCUTS.md](SHORTCUTS.md).
* **Clipboard history** (`Super+Shift+V`): everything you copied, searchable; Enter pastes it back, Delete
  removes one.
* **Notifications** (the bell): Up/Down choose one, Enter or a click opens it to show the whole message, Delete
  dismisses it.
* **Lock** (`Super+N`): your login password unlocks it; a line under the field warns when Caps Lock is on.
* **Keyboard in panels**: Esc closes every panel; Tab moves between buttons, switches and sliders (a ring shows
  which), Space or Enter presses, arrows move a slider. In the calendar, Left/Right change the month.
* **Assistant** (`Super+A`): an AI that can operate the computer, with you in control. See [ASSISTANT.md](ASSISTANT.md).

## Settings (`Super+,`)

Everything you see can be changed here, and changes apply instantly. The sidebar has System (Wi-Fi, Bluetooth,
Sound, Displays, Power), Look (Theme, Windows, Animations), Shell (Bar, Launcher, Assistant), Desktop (Layout,
Input, Shortcuts, Terminal) and Config. Turn on **Advanced** at the bottom of the sidebar for the rest: Shells,
Apps (startup commands, window rules, environment variables) and **Own configs**.

## Make it yours in five steps

1. *Theme*: pick a palette, or **From wallpaper**; choose dark or light; set the roundness.
2. *Theme → Background*: pick one of the bundled photos, or your own picture.
3. *Bar*: drag modules, choose Flat / Island / Floating, top or bottom.
4. *Shortcuts*: click a shortcut to change it (press the keys you want), or add a new one.
5. *Animations*: choose a feel (Springy, Smooth, Snappy, Bouncy), or switch animations off.

## Coming from Hyprland, sway, i3 or niri

`oxide-ctl import <hyprland|sway|i3|niri> [file]` prints your config converted to Oxide's; add `--write` to save it.
*Settings → Config → Import* offers the configs it finds on this machine and shows a preview first. Without a file it
reads the usual place: `~/.config/hypr/hyprland.lua` (Hyprland 0.57+) or `hyprland.conf`, `~/.config/sway/config`,
`~/.config/i3/config`, `~/.config/niri/config.kdl`. `oxide-ctl import-hyprland` still works and means `import hyprland`.

Before anything is written, the import lists every command it would run (at login, on a key, environment variables);
`--write` asks for a "y" on the terminal or needs `--yes`, and Settings asks with *Use it*. Nothing is saved in Settings
until you press Save. Every line that was not converted is listed so you can see what was skipped.

| From | Converted | Listed as skipped |
|------|-----------|-------------------|
| Hyprland `.conf` | key and mouse binds, window rules, gaps, border size and colors, rounding, opacity, blur, layout, input, environment, monitors, `exec-once`, animations on/off | other keywords |
| Hyprland `.lua` | `local` string variables (and `..`), `hl.config({...})` and `hl.config.x.y = v` (same settings as `.conf`), `hl.bind(...)` in its string and `hl.dsp.*` forms, `hl.exec_once`, `hl.exec_cmd` inside `hl.on("hyprland.start", ...)`, `hl.env`, `hl.monitor`, `hl.window_rule` | `require`, loops and ifs (binds made in a `for` loop are not seen), unknown calls. The Lua is read, never run |
| sway / i3 | `set $var`, `bindsym` (exec, kill, focus, move, workspace, floating, fullscreen, sticky, scratchpad, outputs, reload, exit), `exec` / `exec_always` (both run once at login), `gaps inner/outer`, `default_border`, `floating_modifier`, `for_window` and `assign` (floating, workspace, opacity, sticky), `focus_follows_mouse`, `mouse_warping`, `client.focused/unfocused` colors, `input`, `output` | `include` (import that file separately), `bindcode`, `mode` blocks (Oxide has no binding modes), `bar`, criteria other than app_id / class / title |
| niri `config.kdl` | `binds` (spawn, spawn-sh, close, focus/move column, window, workspace, monitor, floating, fullscreen, overview, quit), `layout` (gaps, border or focus ring, default column width; the layout becomes Scrolling), `spawn-at-startup`, `spawn-sh-at-startup`, `window-rule` (first `match`; open-floating, open-on-workspace with a number, opacity), `input`, `output`, `environment`, `cursor`, `animations { off }` | `prefer-no-csd`, mouse wheel binds, named workspaces, other rule properties and sections |
