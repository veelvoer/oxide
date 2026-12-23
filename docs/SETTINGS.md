# Settings

`Super+,` or `oxide-settings`. Search at the top finds a page by name or topic. Changes apply instantly (switch
*Apply instantly* off to review and **Save** yourself). **Advanced** shows more options on every page and three
extra pages.

| Page | What it does |
|---|---|
| **Wi-Fi** | switch Wi-Fi, scan, connect (asks for the password; a wrong password asks again), disconnect; shows *Connecting…* per network. Advanced: details of the connection, saved networks (forget, join automatically), hidden networks. Needs NetworkManager running; otherwise the page says so and shows the command that starts it. `oxide-settings wifi --ssid NAME` opens with that network's password field |
| **Bluetooth** | switch, scan, pair, connect and disconnect devices. Advanced: remove devices, this computer's name, visible, accept pairing. Needs bluetoothd running (the page shows the command) |
| **Sound** | output devices and input devices (microphones): pick the one in use, volume and mute of the one in use (read and set through `wpctl`). Advanced: volume per app, sound-card profiles (`pactl`). Needs PipeWire + WirePlumber running |
| **Displays** | brightness of the built-in screen (`brightnessctl`, only when there is a backlight); each connected screen by make and model: use it or not (one always stays on), extend the desktop or show the same as another screen, resolution and refresh rate from what it offers, scale; in Advanced the position (drag to arrange) and settings for screens that are not plugged in. A change of mode, on/off or mirroring goes back after 15 seconds unless you keep it |
| **Power** | battery, performance profile (eco / normal / performance, optionally the system's power-profiles-daemon), closing the lid, locking and sleeping when idle |
| **Phone** | let phones connect, this PC's name, Wake-on-LAN addresses, reach this PC from anywhere (with its status), pair a phone (6-digit code or QR code) with one line that says where pairing stands, per phone what it may do (control, media, power, run commands, unlock, clipboard; *run commands* is off by default), whether it is connected now, forget phones, and the *allow old pairing* switch for app versions before pairing v2 ([PHONE.md](PHONE.md)) |
| **Accounts** | let friends use this computer: a guest account (removed after a time) or a friend's account with chosen permissions; list and remove accounts. Needs a small helper installed once by hand (the page shows the command) |
| **Theme** | mode, roundness, palette (incl. *From wallpaper*), accent, background, apps that follow the theme, and an *Accessibility* card: high contrast, text size, reduce motion ([ACCESSIBILITY.md](ACCESSIBILITY.md)) |
| **Windows** | gaps, borders (gradient colors), rounding, opacity, blur, shadows, borders that show builds and errors |
| **Animations** | feel presets; per-animation curves, speeds and styles in Advanced |
| **Bar** | drag modules between left/center/right, position, style, height, spacing, pills, opacity, zero-bar mode with the Super HUD (hidden when you use your own shell) |
| **Launcher** | calculator, history, web search engine, results shown (hidden with your own shell) |
| **Assistant** | name, API key, model, permissions |
| **Window manager** | how windows are handled: tiling (windows share the screen) or floating (windows lie over each other, snapping, Alt+Tab); the other pages follow the choice. With floating windows the *Switching* card also sets which windows Alt+Tab goes through (all, this workspace, this app) |
| **Desktop** | hot corners (what each corner does), night light (how warm, when), the Oxide console for a game controller, *Reopen programs at login* (session restore, off by default) |
| **Layout** | dwindle or master, windows with errors or calls grow on their own, focus follows mouse, scroll to switch workspaces |
| **Input** | keyboard layout and repeat, touchpad, mouse |
| **Shortcuts** | search, click one to rebind (press the keys) or change the description the shortcut sheet (`Super+/`) shows, add, duplicate, delete |
| **Terminal** | the standard kitty: font, size, opacity, padding, cursor, history |
| **Config** | updates (version, check now, update automatically), where the file is, reload, import from Hyprland, sway, i3 or niri (with a preview of what it would run), reset everything |
| *Shells* (Advanced) | install, import, switch and remove shells ([SHELLS.md](SHELLS.md)) |
| *Apps* (Advanced) | commands to start with Oxide, window rules, environment variables |
| *Own configs* (Advanced) | use your own shell/kitty/fish/GTK files; edit any of them in the built-in editor with syntax colors; import files |
| **Mods** | small add-ons the assistant makes for you (bar widgets, panels): list, switch on and off, remove ([MODS.md](MODS.md)) |
| **Presets** | your whole setup under a name: save, apply (with a risk report and a confirmation before a preset runs anything new), undo, share through GitHub ([PRESETS.md](PRESETS.md)) |

Quick settings (the bar's status area) has the everyday part of these pages: Wi-Fi (or Ethernet), Bluetooth, VPN,
airplane mode, output volume and microphone with a device list behind the arrow, brightness. Keyboard: Tab and the
arrow keys move between tiles, Space switches, Enter opens, Escape closes.

The sidebar footer shows whether Oxide is running. Everything here is also in `oxide.toml`
([CONFIG.md](CONFIG.md)).
