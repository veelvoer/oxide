# What people want from a window manager (research, 2026-12)

Read from search results, release notes and trackers; not user surveys. [C] = read in a source, [I] = my inference.

## What the big ones show
* niri: blur was "the most requested feature by far" and shipped in 26.04 through `ext-background-effect`; floating windows was the most liked request before it (25.01). Open: magnifier / zoom, sticky windows, vertical layouts. [C] https://github.com/niri-wm/niri/discussions/3899 , https://www.phoronix.com/news/Niri-26.04-Released
* Hyprland: complaints are config churn, crashes after updates, plugins that break; open asks are workspace-rule queries, single-axis resize, edge resistance between monitors, per-device submaps, better window swallowing. Over 30 % of users run plugins. [C] https://news.ycombinator.com/item?id=41760513 , https://blog.vaxry.net/articles/2024-fourth-census
* COSMIC: scrolling layout (+167), window rules (+79), optional title bars (+100), animation switch (+228); roadmap has HDR, night light, session restore. [C] https://www.gamingonlinux.com/2026/02/system76-cosmic-vulkan-hdr-linux-gaming/
* Coming from Windows: snap layouts / FancyZones are what people miss most; clipboard history is built in only on KDE; touchpad gestures and hot corners are expected. [C] https://www.howtogeek.com/windows-features-linux-cant-beat/ , https://windowsforum.com/news/kde-plasmas-built-in-tiling-editor-vs-windows-fancyzones-a-native-power-user-showdown.379496/

## The protocols a daily driver needs (what makes apps work)
* Input methods (CJK, accents): `text-input-v3` + `input-method-v2` + `virtual-keyboard`. Without them fcitx5 / ibus type nothing. [C] https://github.com/herdrdev/herdr-app/issues/1515
* `keyboard-shortcuts-inhibit`: VM viewers, remote desktop and games need every key; keep an escape key combination. [C] https://wayland.app/protocols/keyboard-shortcuts-inhibit-unstable-v1
* Idle (`ext-idle-notify`, `idle-inhibit`), gamma control (night light: gammastep, wlsunset), output management (kanshi, wlr-randr), output power, `xdg-activation`, `xdg-foreign`, `foreign-toplevel` (task bars), screencast portal. [C] https://absurdlysuspicious.github.io/wayland-protocols-table/ , https://github.com/labwc/labwc-scope
* Accessibility is the loudest unmet need on Wayland: screen reader, magnifier, high contrast, on-screen keyboard. [C] https://hackaday.com/2025/07/28/wayland-will-never-be-ready-for-every-x11-user/

## Oxide today (audit of crates/oxide-compositor)
Has: compositor, shm, dmabuf, xdg-shell, decoration, layer-shell, session-lock, idle-notify, idle-inhibit, pointer constraints, relative pointer, tablet, cursor-shape, viewporter, fractional scale, primary selection, data-control, xdg-activation, xwayland-shell, wlr-screencopy.

Missing and cheap (smithay 0.7 has them): `text-input` + `input-method` + `virtual-keyboard` (IME, on-screen keyboards), `keyboard-shortcuts-inhibit`, `foreign-toplevel-list`, `single-pixel-buffer`, `presentation-time`, `content-type`, `xdg-foreign`, `security-context` (Flatpak), `pointer-gestures`, `alpha-modifier`, `xdg-system-bell`, `xdg-toplevel-icon`, `xdg-dialog`.

Missing and bigger: `wlr-gamma-control` (night light), `wlr-output-management`, `wlr-output-power-management`, `ext-background-effect` (blur for clients), `ext-image-copy-capture`, a screencast portal backend, magnifier / zoom, sticky windows, session restore, snap layouts, hot corners.

## Order of work
1. Protocols that make real apps work (IME, shortcuts inhibit, flatpak sandbox, toplevel list, the small ones).
2. Sticky ("pinned") windows, zoom, hot corners, per-app tiling exclusions already exist as window rules; check and document.
3. Night light and output management.
4. Everything the audit finds broken.

## Done (0.33.0) and next
Done: text-input / input-method / virtual-keyboard, keyboard-shortcuts-inhibit, single-pixel-buffer, content-type, xdg-foreign, system bell, pinned windows.
Next, in this order: foreign-toplevel-list and wlr-foreign-toplevel (task bars), security-context (Flatpak), a screen magnifier, night light (needs a post-processing pass or the DRM gamma LUT), wlr-output-management (kanshi), output power management, `ext-background-effect` (blur for clients), snap layouts, hot corners, session restore, the frozen workspace bar (not reproduced yet), and tests on real hardware (everything DRM) which this server cannot do.

## Round 3 (0.33.0)
Done: foreign-toplevel-list, hot corners, night light (tint), remembered places, security-context, the frozen-bar fix.
Still open: screen magnifier and a true color-temperature night light (both need an offscreen pass over the whole frame: needs testing on the real DRM backend), wlr-output-management / output-power (kanshi), `ext-background-effect`, snap layouts overlay, pointer gestures forwarded to apps, presentation-time feedback, a screencast portal backend.

Round 4: pointer gestures forwarded, snap layouts overlay (QML, untested). Not done and why: magnifier / color-temperature night light (offscreen pass, needs the DRM backend to test), output management and `ext-background-effect` (no smithay support: protocols would be written by hand), presentation-time feedback (needs per-backend frame hooks), screencast portal backend.

## Round 5 (0.36.0): competitor sweep
Read from roundups and release notes (no user surveys exist; [I] = inference). Compositor blur, solid VRR/HDR/fractional scaling, scrollable tiling, global hotkeys and screen sharing are what 2026 roundups name as wanted or still missing on Wayland [C] https://linuxstans.com/best-linux-window-managers/ , https://www.bigiron.cc/guides/wayland-vs-x11-in-2026-what-still-doesnt-work-on-wayland . People who leave tiling WMs name setup effort, hardware quirks (hot-plug, scaling) and missing desktop-environment conveniences; people who stay want layouts that persist (KDE's tiler forgets them, i3's layout save/load is missed) [C] search results, blogs. [I] Oxide already has blur, scrolling layout, overview, groups, scratchpads, hot corners, window rules, phone remote, settings GUI: the gaps left are small daily conveniences and hardware features.
Built now: urgent windows (an app that asks for attention and is not given the focus is marked on the bar, Super+U goes to it) and Show desktop (Super+Alt+D).
Still open and why: VRR / HDR / magnifier / color-temperature night light / output management (need the real DRM backend to test), edge resistance between monitors (needs two monitors), always-on-top as separate from pinned, type-to-search in the switcher, saving a layout of windows by name.
