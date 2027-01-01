# Oxide

**A light, animated tiling Wayland compositor with a settings app that feels like a real desktop.**
Hyprland-class tiling and polish, with a graphical settings app, a themeable shell, per-window options and a
whole session that stays far below 1 GB of RAM (about 300 MB with the shell running).

![Oxide desktop](docs/screenshots/desktop-tiled.jpg)

## Why Oxide

| | |
|---|---|
| **Small** | One compositor binary (`oxide`, ~9 MB), a single-threaded event loop that renders only when something changes. The whole session (compositor + shell + helpers) uses roughly 300 MB, and the shell is restarted automatically if it ever grows past 600 MB. |
| **Smooth** | Spring and bezier animations for opening, closing, moving, fullscreen, workspaces, borders, popups and the wallpaper. Every animation is interruptible and frame-paced to your screen. Four presets (Springy, Smooth, Snappy, Bouncy) and full per-animation control in Advanced mode. |
| **Settings that look like an app** | `oxide-settings` covers Wi-Fi, Bluetooth, sound, displays, power, theme, windows, animations, bar, launcher, layout, input, shortcuts, terminal and more. Simple by default, a lot more behind the **Advanced** switch. |
| **Per-window options** | Press `Super+O` on any window: float it, fullscreen it, send it to a workspace, or tell Oxide that **every window of this app** should always open floating, on a workspace, see-through or blurred. Undo and forget included. |
| **Overview and scratchpads** | `Super+Tab` zooms out to a live map of all workspaces where you drag windows around. Scratchpads summon a whole group of apps (music player + system monitor, say) with one key. |
| **Zero-bar mode** | Hide the bar and hold `Super` for a HUD with time, workspaces, battery and shortcuts. |
| **Keys you can find** | `Super+/` lists every shortcut of your config, described and searchable. Several actions on one key, binding modes (a resize mode, say), Alt+Tab over all windows, this workspace or this app, and the launcher finds open windows too. |
| **Easy to read, calm to use** | High-contrast palette (WCAG AA, tested), a text-size slider, reduce motion that reaches every animation, and keyboard control with a focus ring in every panel. |
| **Tiling that pays attention** | A window with a compiler error or a video call grows on its own; borders pulse while something builds and turn red after an error. |
| **A console mode** | Press the Guide button on a controller (or pick **Oxide Console** at the login screen) for a full-screen interface made for a gamepad: your Steam games with their artwork, a library, apps, what is running, settings and power. Games first: in a game a short Guide press stays with Steam, hold it for 0.6 s to open the console. |
| **Your phone as a remote** | The Android app (in Rust) shows the screen live (also full screen), PC stats, a touchpad, keyboard and media keys, and wakes PCs with Wake-on-LAN, at home and away. It follows your phone's colors. Pair as many PCs as you like (6-digit or QR code); each phone gets its own permissions, and running commands is off until you allow it. |
| **Updates itself** | Switch it on and new releases are built and installed in the background (optionally only when signed by a key you pin); after the next login Oxide shows what changed. |
| **A theme that follows you** | Eight palettes, dark and light, or **From wallpaper**: Oxide reads the colors of your wallpaper (a photo, or whatever your own shell draws) and re-colors the shell, the terminal and GTK apps. |
| **Your shell or ours** | A polished default shell (bar, launcher, quick settings, notifications, clipboard history, lock screen, AI assistant) built on [Quickshell](https://quickshell.org). Or switch to any Quickshell config of your own, or a bar such as waybar (Oxide speaks the standard workspace and task-bar protocols); the compositor, settings and theme keep working. |
| **Standard setup or your own files** | Out of the box Oxide generates a good kitty, fish and GTK setup from your theme. In Advanced mode you can switch each part to your own files and edit them in the built-in editor. |
| **Works anywhere** | Native DRM/KMS session or nested in another desktop. Screen sharing in browsers, Discord and OBS is set up for you. `oxide-ctl doctor` tells you what your distro is missing and how to install it. |
| **Bring your setup** | Import your Hyprland, sway, i3 or niri config; save your whole setup as a preset. Anything that would run commands is shown first and needs your yes. Opt-in session restore reopens your programs at login. |

## Install in one minute

```sh
git clone https://github.com/veelvoer/oxide && cd oxide
sudo apt install ... # or dnf / pacman: see docs/INSTALL.md for the exact lines
make && sudo make install          # system wide, or: contrib/install.sh for your user only
oxide-ctl doctor                   # checks the rest
```

Pick **Oxide** in your login manager, or run `oxide-session` from a TTY. Full instructions:
[docs/INSTALL.md](docs/INSTALL.md).

## First steps

* `Super+Q` terminal · `Super+R` launcher · `Super+O` options for this window · `Super+Z` quick settings ·
  `Super+,` settings · `Super+A` assistant · `Super+1…9` workspaces. The full list is in
  [docs/SHORTCUTS.md](docs/SHORTCUTS.md).
* Open **Settings** (`Super+,`). Everything you change applies instantly and is saved to
  `~/.config/oxide/oxide.toml`.

![Settings: theme](docs/screenshots/settings-theme.jpg)

### The console

![Oxide console: home](docs/screenshots/console-home.jpg)

| | |
|---|---|
| ![Library](docs/screenshots/console-library.jpg) | ![Quick menu](docs/screenshots/console-quick-menu.jpg) |
| Your library, every game as a cover | The Guide button opens the quick menu |

## Documentation

| | |
|---|---|
| [Getting started](docs/GETTING-STARTED.md) | A tour of the desktop in five minutes; importing from Hyprland, sway, i3, niri |
| [Install](docs/INSTALL.md) | Dependencies for Debian/Ubuntu, Fedora, Arch, openSUSE, NixOS; build; login manager |
| [Shortcuts](docs/SHORTCUTS.md) | Every default key and mouse binding, the shortcut sheet (`Super+/`), binding modes |
| [Settings](docs/SETTINGS.md) | What each settings page does |
| [Window options & rules](docs/WINDOW-OPTIONS.md) | `Super+O` and the window rules behind it |
| [Overview, scratchpads, HUD](docs/WORKFLOW.md) | `Super+Tab`, groups of apps, zero-bar mode, smart tiling, telemetry borders, config errors |
| [Screen sharing](docs/SCREEN-SHARING.md) | Share a screen in browsers, Discord, OBS, Zoom: the portals it needs and how to check them |
| [Phone app](docs/PHONE.md) | Pair your phone, see and control the PC, Wake-on-LAN |
| [Updates](docs/UPDATES.md) | Automatic updates and what they do |
| [Oxide Remote for Windows](docs/WINDOWS.md) | The phone app with a Windows PC (no Oxide needed) |
| [Theming](docs/THEMING.md) | Palettes, light/dark, wallpapers, the theme that follows your wallpaper |
| [Accessibility](docs/ACCESSIBILITY.md) | High contrast, text size, reduce motion, keyboard |
| [Configuration reference](docs/CONFIG.md) | Every key of `oxide.toml` |
| [Mods](docs/MODS.md) | Small QML add-ons for the shell, made by the assistant or by hand |
| [Presets](docs/PRESETS.md) | Save your whole setup under a name and bring it back; what is checked before one runs anything |
| [Desktop companion](docs/COMPANION.md) | The small animated assistant on your desktop |
| [Wear OS](docs/WEAR.md) | Your PCs on your wrist, over Bluetooth through the phone |
| [`import Oxide` for QML](docs/QML.md) | The Quickshell module for your own shell |
| [Own shells](docs/SHELLS.md) | Use your own Quickshell config, theme tokens, integration points |
| [Third-party bars and shells](docs/THIRD-PARTY-SHELLS.md) | waybar, ironbar, DankMaterialShell, Noctalia: the protocols, a sample config, what is missing |
| [Animations](docs/ANIMATIONS.md) | Curves, springs, styles and presets |
| [Assistant](docs/ASSISTANT.md) | The AI assistant and what it may do |
| [IPC & scripting](docs/IPC.md) | Talk to the compositor from scripts, `oxide-ctl` reference |
| [Architecture](docs/ARCHITECTURE.md) | How it is built, the memory budget, design decisions |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | When something does not work |
| [Contributing](docs/CONTRIBUTING.md) | Build, test (including the nested test harness), code style |

## Status

The current version is **0.40.0**; 0.41.0 is in progress (see the [changelog](CHANGELOG.md)): its compositor changes are built and unit-tested by CI but not yet run on a real GPU or DRM session, and its phone-app changes are not yet compiled. The console was tested nested in a live session, but not yet the login entry on a real login or the console on the real display backend. Oxide is used daily on real hardware (DRM backend, libinput, XWayland). It is young software: expect rough
edges on unusual hardware (multi-GPU laptops, exotic input devices) and please report them with the output of
`oxide-ctl doctor` and `~/.cache/oxide/oxide.log`.

## Credits and licenses

Oxide is GPL-3.0-or-later (see [LICENSE](LICENSE)). It builds on [smithay](https://github.com/Smithay/smithay)
(MIT; a patched copy lives in `vendor/smithay`), Quickshell, egui, IBM Plex (OFL) and
[Lucide](https://lucide.dev) icons (ISC). The bundled wallpapers are real photographs from Wikimedia Commons
under their own licenses: see [contrib/wallpapers/CREDITS.md](contrib/wallpapers/CREDITS.md).

## Author

Oxide is made by [Warre](https://github.com/veelvoer), with help from Claude.
