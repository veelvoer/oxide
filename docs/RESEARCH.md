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

## Round 6 (2026-12, overnight)
How this was done: upvote counts from GitHub issue search (`sort:reactions-+1-desc`, read 2026-12-22), release notes and coverage from 2026, and a few HN / forum threads. There are still no real user surveys, so upvotes are the best signal available. [C] = read in a source, [I] = my inference.

### (a) What the sources say
* **niri** (open issues, most upvoted first): pinned / sticky windows 494, vertical layout for portrait monitors 204, input-capture portal 165, scratch workspaces 152, binding modes 108, remote-desktop portal 102 (plus #390, 50), tearing 74, gesture bindings 73, per-device input config 69, zoom / magnifier 61 (cursor zoom #3246, 52), bind several actions to one key 54, clipboard manager 34. Closed: blur 557 (shipped 26.04 through `ext-background-effect`), floating 89, overview 50, ext-workspace 22. [C] https://github.com/niri-wm/niri/issues/932 , https://github.com/niri-wm/niri/issues/1071 , https://github.com/niri-wm/niri/issues/823 , https://github.com/niri-wm/niri/issues/846 , https://github.com/niri-wm/niri/issues/1966 , https://github.com/niri-wm/niri/issues/844 , https://github.com/niri-wm/niri/issues/372 , https://github.com/niri-wm/niri/issues/371 , https://github.com/niri-wm/niri/issues/1024 , https://github.com/niri-wm/niri/issues/914 , https://github.com/niri-wm/niri/issues/54 , https://github.com/niri-wm/niri/discussions/3899 . A fork bundles a magnifier, shake-to-enlarge cursor and grid overview [C] https://github.com/niri-wm/niri/discussions/4028 ; another bundles HDR, tearing, direct scanout and FIFO [C] https://github.com/niri-wm/niri/discussions/4311 .
* **COSMIC** (cosmic-comp): turn off animations or change their speed 229, night light 186, RDP server 116, HDR 87, remember position and size 50, focus without raising 47, Super+D show desktop 34, tearing 23. cosmic-epoch: scrolling layout 170, optional title bars 101, Alt+Tab limited to this workspace 97, scratchpad 85, window rules 80, hot corner for the overview 68, switch between windows of the same app 60, no middle-click paste 58; closed: permanent workspaces 93. [C] https://github.com/pop-os/cosmic-comp/issues/376 , https://github.com/pop-os/cosmic-comp/issues/2059 , https://github.com/pop-os/cosmic-comp/issues/584 , https://github.com/pop-os/cosmic-comp/issues/2774 , https://github.com/pop-os/cosmic-epoch/issues/322 , https://github.com/pop-os/cosmic-epoch/issues/1777 , https://github.com/pop-os/cosmic-epoch/issues/2125 , https://github.com/pop-os/cosmic-epoch/issues/847 , https://github.com/pop-os/cosmic-epoch/issues/513 . Roadmap: Epoch 2 has blur, Vulkan, tiling exceptions in Settings and accessibility work; Epoch 3 has HDR, night light, gamepad support and session restore. [C] https://system76.com/blog/post/cosmic-epoch-2-and-3-roadmap
* **Hyprland 2026:** 0.55 added Lua config and user-defined layouts, 0.56 added a Lua REPL and motion blur, and 0.57 dropped `hyprland.conf`, so a `.conf`-only importer no longer covers new users. [C] https://linuxiac.com/hyprland-0-55-brings-lua-configs-and-user-defined-layouts/ , https://hypr.land/news/update56/ , https://en.linuxadictos.com/hyprland-0-57-arrives-with-flexible-windows-and-new-blur-effects.html
* **Sway:** full-screen zoom as an accessibility feature 77, window icons in title bars 65. [C] https://github.com/swaywm/sway/issues/2781
* **macOS and Windows tilers:** AeroSpace sticky floating windows 107, left/right modifiers 105, always-on-top floating 63, scratchpad 57, center a floating window 52; accordion (tabs) layout is a core feature [C] https://github.com/nikitabobko/AeroSpace/issues/2 , https://github.com/nikitabobko/AeroSpace/issues/494 , https://nikitabobko.github.io/AeroSpace/commands . GlazeWM i3-style stacking / tabs 94 + 57 [C] https://github.com/glzr-io/glazewm/issues/301 . PowerToys FancyZones: maximize within a zone 339, auto-tiling 249, keyboard shortcuts to zones 184 [C] https://github.com/microsoft/PowerToys/issues/279 , https://github.com/microsoft/PowerToys/issues/492 . Windows 11 Snap Groups are remembered and appear in Alt+Tab [C] https://themia.app/blog/how-to-use-snap-layouts-windows-11/
* **KDE Plasma 6.6 to 6.8:** grayscale and colorblind filters, a magnifier that keeps the pointer centered, Slow Keys and Reduced Motion on Wayland, an on-screen keyboard, a first-run wizard (Plasma Setup), OCR in screenshots [C] https://linuxiac.com/kde-plasma-6-6-improves-accessibility-wayland-usability-and-ui-polish/ , https://itsfoss.com/news/kde-plasma-6-6-release/ . 6.7 added per-screen virtual desktops and `ext-background-effect`; 6.8 added square corners on tiled windows, CSD shadow rules and a dwell clicker [C] https://linuxiac.com/kde-plasma-6-7-prepares-smarter-window-list/ , https://www.phoronix.com/news/KDE-Plasma-6.8-Tiled-Windows
* **GNOME 49 / 50:** a shortcuts dialog widget, an accessibility menu on the login screen, Orca with global settings, Reduced Motion [C] https://www.omgubuntu.co.uk/2025/09/gnome-49-new-features , https://release.gnome.org/50/
* **Session restore:** `xdg-session-management` went into wayland-protocols 1.48 (staging, 2026-03); KWin, GNOME and Chromium support it, and wayland-rs has had it since 2026-10 [C] https://www.phoronix.com/news/Wayland-Protocols-1.48 , https://github.com/Smithay/wayland-rs/pull/978
* **Screen sharing:** xdg-desktop-portal-wlr needs a `portals.conf` that routes ScreenCast / Screenshot to `wlr`. It can capture whole monitors with wlr-screencopy; sharing a single window needs `ext-image-copy-capture` and the toplevel capture source [C] https://deepwiki.com/emersion/xdg-desktop-portal-wlr/3.3-capture-backends . Oxide writes `default=gtk` only (`state.rs:848`), and gtk has no ScreenCast backend, so [I] screen sharing in browsers probably does not work on a stock Oxide.
* **Gaming:** in 2026 KDE leads on VRR and HDR; tearing-control and FIFO support is still patchy across compositors [C] https://www.fosslinux.com/157640/wayland-linux-gaming-2026-desktop-comparison.htm
* **Accessibility:** Orca is unreliable on wlroots-style compositors, and Sway, Hyprland and river have almost no accessibility features [C] https://linuxdork.com/blog/linux-accessibility-explained/ , https://www.osnews.com/story/139996/update-on-newton-the-wayland-native-accessibility-project/
* **Why people leave or struggle:** setup time and learning curve, "only a WM, you assemble the rest" [C] https://discuss.cachyos.org/t/simple-solution-is-the-best-solution-kde-vs-niri/19546 ; forgetting shortcuts, with in-WM shortcut sheets as the fix [C] https://www.guiahardware.es/en/How-to-optimize-your-workflow-with-window-managers/ , https://omarchy.org/manual/hotkeys/ (Super+K is a searchable sheet built from binding descriptions); losing windows that scrolled off screen [C] https://news.ycombinator.com/item?id=47902416 . Complete Quickshell shells (DMS, Noctalia) offer a spotlight search that includes running windows, audio device choice and monitor arrangement, and they run on any compositor that has the workspace and toplevel protocols [C] https://github.com/devnullvoid/DankMaterialShell , https://tedium.co/2026/01/29/niri-danklinux-scrolling-window-managers/

### (b) Wants against Oxide today
| Want | Who asks (evidence) | Oxide today | Gap |
|---|---|---|---|
| Pinned / sticky windows | niri #932 (494), AeroSpace #2 (107) | Super+Ctrl+P, `sticky` rule | none |
| Blur | niri #54 (557), KWin 6.7 | compositor blur, per-rule | apps cannot request it: no `ext-background-effect` |
| Scrolling layout | cosmic-epoch #322 (170) | `layout = "scrolling"` | none |
| Vertical scrolling / layout per monitor (portrait) | niri #1071 (204), niri #401 (60, closed) | scrolling is horizontal only | vertical strip, layout per monitor |
| Scratchpads | niri #845 (152), cosmic #121 (85) | scratchpad groups | none |
| Binding modes / submaps | niri #846 (108), Hyprland submaps | none | M |
| Several actions on one key | niri #914 (54) | one `Action` per bind | S |
| Input-capture / remote-desktop portal | niri #823 (165), #1966 (102), cosmic-comp #584 (116) | own phone remote only | L (portal backend + EIS) |
| Screen sharing in browsers / calls | xdpw docs; GNOME/KDE have it built in | screencopy exists, portals.conf says gtk only | S (route ScreenCast to wlr); M for window sharing |
| Tearing / VRR / HDR | niri #844 (74), cosmic-comp #1384 (87), fosslinux 2026 | none | L, **needs hardware** |
| Gesture bindings | niri #372 (73), Hyprland custom live gestures 0.56 | workspace swipe; other gestures go to apps | M |
| Per-device input settings | niri #371 (69), Hyprland device tags 0.55 | one global `[input]` | M |
| Zoom / magnifier | niri #1024 (61) + #3246 (52), sway #2781 (77), Plasma 6.6 | none | M (render transform; nested test possible, real-GPU check later) |
| Turn off / speed up animations | cosmic-comp #376 (229) | animate switch, presets, reduce motion done | a single "speed" slider (S) |
| Night light | cosmic-comp #2059 (186) | warm tint | true color temperature, **needs hardware** |
| Window rules | cosmic #847 (80), niri #2600 (31) | rules + Super+O | match by monitor / fullscreen / title regex; rules list page (S-M) |
| Alt+Tab limited to this workspace / same app | cosmic #1777 (97), #2125 (60) | one MRU switcher | S |
| Find a window by typing | HN niri 26.04, hypr-window-switcher, DMS spotlight | switcher has no search (0.37 note) | S: running windows in the launcher |
| Hot corner for the overview | cosmic #667 (68), niri #1473 | hot corners | none |
| Remember position and size | cosmic-comp #2774 (50) | `places.json` | none |
| Session restore after reboot | wayland-protocols 1.48, COSMIC Epoch 3 | `oxide-ctl layout save/load` by hand | M: auto-save on logout and relaunch apps at login |
| Permanent / per-monitor workspaces | cosmic #513 (93), Plasma 6.7, PaperWM #1049 | dynamic workspaces | named persistent workspaces bound to a monitor (S-M) |
| Searchable shortcut sheet | Omarchy Super+K, GNOME 49 shortcuts dialog, Regolith | HUD with 8 fixed hints, SHORTCUTS.md | S: a sheet generated from the real binds |
| First-run welcome | Plasma Setup 6.6, IMPROVEMENTS D9 | WhatsNew after updates only | S-M |
| Import from other WMs | Hyprland 0.57 drops `.conf`; i3 / sway users | `hyprland.conf` only | `hyprland.lua`, sway/i3, niri KDL (M) |
| Tabs / stacking (accordion) | GlazeWM #301 (94) + #1005 (57), AeroSpace accordion, PaperWM #1012 | none | M-L in `oxide-layout` |
| Zones / snap groups (FancyZones) | PowerToys #279 (339), #492 (184); Win11 Snap Groups | snap overlay in floating mode, untested | custom zones + key to zone (M) |
| Screen reader | GNOME 50 Orca, linuxdork 2026 | none | L (Orca key grabs, a11y tree) |
| High contrast, color filters, slow / sticky keys | Plasma 6.6, GNOME 49 | reduce motion only | high-contrast palette (S), slow/sticky keys in input (M), grayscale filter (M, shader) |
| On-screen keyboard | Plasma 6.6 Plasma Keyboard | virtual-keyboard protocol, no keyboard shipped | M |
| Audio output choice in quick settings | DMS control center, IMPROVEMENTS C6 | volume / mute only | S |
| VPN, airplane mode, connection state | IMPROVEMENTS C6, DMS | Wi-Fi list | M |
| Display arrangement, modes, mirror | IMPROVEMENTS C11, Plasma 6.8 kscreenctl, DMS | typed modes | L; `wlr-output-management` for kanshi (M) |
| Third-party bars / shells (waybar, DMS, Noctalia) | DMS compositor list, niri #135 ext-workspace | `ext-foreign-toplevel-list` only | `ext-workspace` + `wlr-foreign-toplevel-management` (M) |
| Disable middle-click paste | cosmic #830 (58) | not configurable [I] | S |
| Center a floating window | AeroSpace #494 (52) | only on open (`centered`) | S: an action |

### (c) Top 12 to build next
Ranked by (how many ask) x (how badly Oxide misses it) / effort; items that can be checked without a real GPU go first.

1. **Screen sharing that works out of the box.** Impact high: every video call and browser share depends on it. Effort S. Touches the `oxide-portals.conf` writer in `crates/oxide-compositor/src/state.rs` (route `ScreenCast` and `Screenshot` to `wlr`, keep `default=gtk`), `oxide-ctl doctor` (`crates/oxide-ctl/src/tools.rs`: check for xdpw), docs/INSTALL.md. Accept: in a nested session, `gdbus call ... org.freedesktop.portal.ScreenCast` CreateSession/SelectSources/Start returns a PipeWire node id, and doctor reports a missing xdpw.
2. **Searchable shortcut sheet built from the real binds.** Impact high (the top beginner complaint). Effort S. Add an optional `desc` to `Bind` (`oxide-config/src/lib.rs`), with default descriptions for the default binds; IPC `binds` query (`oxide-ipc`); new `Cheatsheet.qml` plus a `show_shortcuts` action (Super+/ ). Accept: a unit test that every default bind has a description, and the sheet filters by typed text and lists a bind that was just added to `oxide.toml` without a restart.
3. **Running windows in the launcher, Alt+Tab scope options.** Impact high (cosmic 97 + 60, the HN "find that window"). Effort S. `Launcher.qml` (a section fed by the toplevel list, Enter focuses the window); `[floating]` / `[general]` `switcher_scope = "all"|"workspace"|"app"` in config and wm.rs cycle list; new action `cycle_app_windows`. Accept: nested test with 3 windows on 2 workspaces: typing part of a title and pressing Enter focuses it on the other workspace; scope "workspace" lists only the 2 local ones.
4. **Several actions per key and binding modes (submaps).** Impact medium-high (niri 108 + 54). Effort M. `Bind.action` becomes `Vec<Action>` (accept the single form through serde), with `Action::Mode(name)` and `[[mode]]` tables; input.rs keeps the active mode, and the bar shows the mode name. Accept: config tests round-trip the old and new forms; nested: `Super+R` enters "resize", arrow keys resize, Escape leaves it, and the bar shows "resize" in between.
5. **First-run welcome.** Impact high for newcomers (Plasma Setup, D9). Effort S-M. `Welcome.qml` (pick dark/light and accent, tiling or floating, keyboard layout, import from another WM, "Super+/ shows every shortcut"), shown once (`~/.local/state/oxide/welcomed`). Accept: a fresh `HOME` shows it, the choices land in `oxide.toml`, and a second start does not show it.
6. **Import from Hyprland Lua, sway/i3 and niri.** Impact medium-high: Hyprland 0.57 users only have `hyprland.lua`, and i3/sway is the largest group of switchers [I]. Effort M. `crates/oxide-config/src/{sway.rs,niri.rs,hyprland.rs}` (line-based reading of the `hl.bind(...)` / `bindsym` / KDL forms that matter: binds, gaps, borders, rules, monitors, input), page in `oxide-settings/src/pages.rs`. Accept: unit tests with real sample configs convert at least binds, gaps, layout and rules, and anything not converted is listed in the dialog.
7. **Tabs / stacked windows (accordion).** Impact medium-high (GlazeWM 151, AeroSpace, Hyprland groups). Effort M-L. `oxide-layout` (a `Tabbed` container node), `wm.rs` actions `toggle_tabbed`, `focus_tab`, a thin tab strip drawn by the compositor (`render.rs`). Accept: layout unit tests (n windows in a tab node take one rect, and only the active one is mapped); nested: Super+W tabs the column, Super+Tab-in-group switches, closing the active tab focuses the neighbour.
8. **Screen magnifier / zoom.** Impact medium-high (accessibility; niri 113, sway 77, Plasma). Effort M. A zoom factor and center per output applied as a scale on the render elements in `render.rs`, follow the pointer, actions `zoom_in` / `zoom_out` / `zoom_reset`, Super+scroll with a modifier, a setting in the Settings Accessibility section. Accept: nested screenshot test at 2x shows a quarter of the screen around the pointer, and input still lands on the right window. Smoothness at 4K **needs hardware**.
9. **Accessibility pack: high contrast, sticky / slow keys, middle-click paste switch.** Impact medium (Plasma 6.6, GNOME 50, cosmic 58). Effort S-M. A high-contrast palette in `theme.rs` + Theme.qml; `[input] sticky_keys`, `slow_keys_ms`, `middle_click_paste` handled in `input.rs`; an Accessibility page in `oxide-settings`. Accept: unit tests of the key filter (a modifier tapped then a key = the combination; a key held under `slow_keys_ms` is dropped), and the contrast palette passes WCAG AA for text/bg.
10. **Session restore.** Impact medium-high (COSMIC Epoch 3, Win11 Snap Groups, i3 layouts). Effort M. On logout / at an interval save the layout (existing `layout save`) plus each app's launch command (from `/proc/<pid>/cmdline` or the desktop id), at login relaunch and place by app id; `[desktop] restore_session`. `xdg-session-management` can follow once smithay has it. Accept: nested: open 3 apps on 2 workspaces, restart the compositor, and they come back on the same workspaces with the same float positions.
11. **Third-party shells and bars work: `ext-workspace` + `wlr-foreign-toplevel-management`.** Impact medium (Oxide says "your shell or ours"; DMS / Noctalia / waybar need these). Effort M (hand-written globals, like the other protocols). `crates/oxide-compositor/src/protocols.rs`, hidden from sandboxes like the rest of S2. Accept: waybar's `ext/workspaces` and `wlr/taskbar` modules list, switch, activate and close in a nested session.
12. **Quick settings connectivity: audio output, VPN, airplane, connection state.** Impact medium (C6, DMS). Effort S-M. `ControlCenter.qml` (Pipewire sinks list, nmcli VPN connections and `radio all off`), `Sys.qml`. Accept: with two PipeWire sinks (a null sink in the sandbox) choosing one changes the default sink; the Wi-Fi row says "Connecting", "No internet" or "Connected".

**Needs real hardware, so not in the top 12:** tearing / VRR / HDR, true color-temperature night light, display mode picking and mirroring, per-device input settings (needs real devices to be useful), the input-capture / remote-desktop portal (L; build after 1), and a screen reader (L; Orca needs key grabs and a11y work that no wlroots-style compositor has done yet).

## Round 7 (2026-12-25)

Four parallel studies (console and gaming, desktop, phone and watch, a review of our newest code). Sources: issue trackers and
release notes of niri, Hyprland, COSMIC, KDE and SteamOS, protocol texts, Android documentation, Play reviews. What came out:
most of what people leave a compositor for is not a missing feature but an ordinary thing that does not work.

Built in 0.42.0: see the changelog. Ranked for next time:

1. **`ext-image-copy-capture`** (screens, then single windows). xdg-desktop-portal-wlr 0.8.3 and 0.8.4 freeze after one frame with
   wlr-screencopy only; 0.9.0 has the fix. Until then `doctor` should warn about those two versions.
2. **Explicit sync, then presentation-time, FIFO and commit-timing** ([niri #843](https://github.com/niri-wm/niri/issues/843),
   [#4091](https://github.com/niri-wm/niri/issues/4091)): smoother games. smithay has the modules. Needs the real PC.
3. **VRR for fullscreen games**, per screen, off by default. Needs a real screen; cursor stutter is a known trap.
4. **Notifications of the phone on the PC**, with dismiss and reply: per app, hidden on the lock screen, never stored. Android 13+
   needs "Allow restricted settings" for apps from outside the store. Needs a link that stays while the app is closed.
5. **Screen rotation**, and a scrolling layout that goes down on a portrait screen ([niri #1071](https://github.com/niri-wm/niri/issues/1071)).
6. **Touchscreen** ([cosmic #241](https://github.com/pop-os/cosmic-epoch/issues/241)), then pens.
7. **Games of Heroic, Lutris and others** in the console's library; the controller's battery in its top bar; hints with the
   buttons of the controller in use (they always say Xbox).
8. **Redraw only the screen that changed** (every change draws all of them), damage in screencopy.
9. **Clipboard kept when its program closes**, `ext-data-control`.
10. **Screens off when idle**; a second GPU.

Android 17 will block the local network for apps that target it without a new permission, and from 2027 apps from outside the store
need a registered developer or a longer installation: decide before raising the target.

Not to build: our own upscaler, HDR without a screen to test on, freezing games for "quick resume", a controller remapper (Steam
does it), background clipboard reading on Android, an SMS client, a video encoder of our own.
