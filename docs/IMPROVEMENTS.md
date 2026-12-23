# Improvements: findings and plan (2026-12-22, Oxide 0.40.x)

Six read-only audits (shell design, compositor, assistant, remote protocol, presets/updates/CI, connectivity UI and docs) were
run in parallel. Every item below was read in the code by the audit; the ones marked **checked** were also confirmed again by
hand before work started. Impact is who gets hurt; effort is S (an hour), M (a day), L (more).

Status column: `fixed` = changed in this work, `partly` = part of it, `open` = not done (reason given).
Compiled is not the same as tried: the compositor changes were built and unit-tested by CI but not run on a real GPU or
DRM session; the Android app changes were not compiled; the Settings app changes were built by CI, not seen on screen.

## A. Security (fix first)

| # | Problem | Evidence | Impact | Effort | Status |
|---|---|---|---|---|---|
| S1 | Any Wayland client (Flatpak too) can unlock the screen: the session-lock global is open to all, a second `lock` is confirmed while locked, then `unlock_and_destroy` unlocks. **checked** | `state.rs:526`, `lock.rs:30-38`, `vendor/smithay/.../session_lock/lock.rs:186-193` | high | S | fixed |
| S2 | Privileged globals are visible to sandboxed clients: wlr-screencopy (screen), wlr-data-control (clipboard), layer-shell (fake prompts), session-lock, foreign-toplevel-list (all window titles). **checked** | `screencopy.rs:41`, `state.rs:526,537,587,592` | high | S | fixed |
| S3 | Assistant "safe" mode runs code and reads secrets without asking: the safe list matches the start of a command only (`env sh x`, `rg --pre sh`, `sort -o file`, `cat ~/.ssh/id_*`); `files` append / new files / move never ask; `open_app` starts any `.desktop` id (including one the assistant just wrote); `fetch_url` reaches the LAN and follows redirects; `nmcli` is not read-only. **checked** | `safety.rs:7-33,55-70`, `tools.rs:324,416` | high | M | fixed |
| S4 | Pairing code can be cracked **offline by an active attacker** on the same network (a passive listener cannot): the phone proves the code first, to a PC it has not authenticated, and a spoofed discovery answer is enough to make it pair with the attacker. The comment "one attempt" is wrong. **checked** | `phone/src/net.rs:213-215`, `oxide-remote-proto/src/lib.rs:5-8,306-316` | high | M-L | fixed (phone app side not compiled yet) |
| S5 | Applying a preset runs / arms commands with no confirmation (exec_once, Exec binds, `env` such as `BASH_ENV`, scratchpad exec, own shell folder, a changed `[update]` repo that gets built and installed, an `ai.toml` with another `base_url` that receives your API key). | `presets.rs:116-139`, `confwatch.rs:44`, `state.rs:707-723,884`, `update.rs:200-252` | high | M | fixed |
| S6 | A theme accent like `#aabbcc\n<command>` is written unchecked into the fish and kitty config that every terminal reads. **checked** | `theme.rs:228-260`, `defaults.rs:83-107` | high | S | fixed |
| S7 | Every paired phone or watch can run any command (`run`), dispatch any action, and unlock the locked PC even with "let my phone unlock" off (`oxide-ctl unlock` through `run`). The IPC `ForceUnlock` has no check. **checked** | `oxide-remote/src/actions.rs:44,85-88`, `ipc.rs:183` | high | M | fixed (phone app side not compiled yet) |
| S8 | Updater: `git fetch origin <branch>` without `--` (option injection), repo and branch not validated, tag verified is not the commit built, no pinned signing key, `verify_signatures` off. **checked** (fetch line) | `update.rs:94-100,200-212` | medium | S | fixed (signature check needs `signing_key`; off without it) |
| S9 | xdg-activation trusts a serial the client made up (focus stealing while you type). | `handlers.rs:498-508` | medium | S | fixed |
| S10 | Notification text is rich text: apps can restyle the UI; `<img>` may fetch remote images. | `Notifications.qml:133`, `NotificationCenter.qml:51` | medium | S | fixed |
| S11 | Bar module ids are used unchecked to build a QML file name (`Mod` + id): a bad id throws, `../` loads any local QML file. **checked** | `Lane.qml:48` | medium | S | fixed |
| S12 | Pairing: the PC does work before the phone proves the key (writes store, starts clipboard sync); Forget does not close live sessions; pre-auth threads / 16 MiB hello; key file briefly world-readable. | `server.rs:157-211`, `store.rs:68` | medium | S-M | fixed |
| S13 | Assistant: memory poisoning, untrusted text not marked, screenshot/clipboard sent without asking, dialog elides long commands, "build passed" file can be forged. | `memory.rs:63`, `AIPanel.qml:213`, `extend.rs:122` | medium | M | fixed |
| S14 | XWayland: abstract socket, no auth: an X11 Flatpak is not sandboxed. | `xwayland.rs:49-53` | medium | M | fixed (no abstract socket; an app with X11 permission can still read other X11 windows) |
| S15 | IPC server can be frozen by a slow same-user client; `/tmp/oxide.sock` fallback can be squatted. | `ipc.rs:62-86`, `oxide-ipc/src/lib.rs:208` | low | M | fixed |

## B. Design

| # | Problem | Evidence | Effort | Status |
|---|---|---|---|---|
| D1 | "Animate things: off" never reaches the shell: `Theme.motionScale` only reacts to the eco profile. Compositor overview, telemetry pulse, wallpaper and night fades also ignore it. **checked** | `Theme.qml:64`, `overview.rs:46`, `render.rs:85` | S-M | fixed |
| D2 | 75 of 198 shell durations are hard-coded numbers that ignore `motionScale`. | grep `duration: *[0-9]` | M | fixed |
| D3 | Quick settings, notification centre and calendar cannot be closed or used with the keyboard (`wantsKeyboard` never set). **checked** | `Pop.qml:18,51` | S | fixed |
| D4 | Shared controls have no focus ring, Tab order, disabled state or tooltip. | Chip/Toggle/IconButton/Segment/PillSlider | M | fixed (Chip, Toggle, IconButton, PillSlider; other clickable boxes use PressArea; Segment is only a drawing inside PillSlider) |
| D5 | Type scale has drifted (24 distinct sizes, no tokens; DESIGN.md says 13 / 14.5 / 22). | 159 literals | M | fixed (Theme.textSmall to textDisplay, `Theme.fit` for boxes around text) |
| D6 | Console ignores the theme (own palette, hex colours); light mode and accent do not apply. | `Console.qml` | M | fixed (always dark on purpose; accent and tints come from the theme) |
| D7 | Lane.qml: module scale unclamped, height not scaled, width animation fights content changes. | `Lane.qml:33-40` | S | fixed |
| D8 | Switcher overflows with many windows; radii ignore roundness. | `Switcher.qml:39-57` | S | fixed |
| D9 | First run: no welcome, no hint that `Super` shows shortcuts; launcher has no "no results" row; lock screen has no caps-lock hint; `BarConfig.apply` does not reset removed keys. | `BarConfig.qml:40`, `Launcher.qml:80` | M | fixed |
| D10 | Fractional scale: new surfaces get the focused monitor's scale; moving a window to another monitor does not resend it. | `handlers.rs:484` | S-M | fixed |
| D11 | Overview crashes the compositor if its monitor is unplugged. | `overview.rs:150`, `state.rs:892` | S | fixed |

## C. Connectivity

| # | Problem | Evidence | Effort | Status |
|---|---|---|---|---|
| C1 | Wi-Fi password is on the `nmcli` command line (visible in `ps`). **checked** | `syspages.rs:98,165` | S | fixed |
| C2 | Quick settings cannot join a secured Wi-Fi network and shows no failure; wired PCs show "Not connected"; dead controls when NetworkManager / PipeWire / brightnessctl are missing. | `ControlCenter.qml:122-307`, `Sys.qml:33-40` | M | fixed |
| C3 | Mute never read correctly on the Sound page (`MUTED()`); the test uses the same invented format. **checked** | `system.rs:335,439` | S | fixed |
| C4 | Settings > Phone calls `oxide-remoted` on the UI thread every 3 s and on every click. | `phonepage.rs:75-85` | S | fixed (not compiled here; CI builds it) |
| C5 | `run()` has no timeout; Bluetooth page can spin forever; "not installed" and "service not running" give the same message; raw nmcli errors. | `system.rs:13,153` | S | fixed |
| C6 | No VPN, no airplane mode, no connection state (connecting / no internet / captive portal), no audio device choice in quick settings. | grep | M | fixed (no-internet and sign-in state not seen on a real network yet) |
| C7 | Remote: no keepalive / read timeout on the phone, no automatic reconnect or "Reconnecting" state, PC writes with no timeout while holding a lock. | `phone/src/net.rs:70-74`, `server.rs:148` | M | fixed |
| C8 | Assistant: stream that ends early is shown as success and the user message and tool history are dropped; 500/502/504 not retried; `retry-after` ignored; Stop does not cancel a stalled read for up to 180 s; offline error is a raw transport string; panel shows nothing when `oxide-ai` dies. | `api.rs:300-451`, `AIClient.qml:149` | M | fixed |
| C9 | Updater: no network timeout or low-speed limit, stale lock and `running` flag, older tags offered as updates with a misleading message, rollback writes the new version stamp before backing up. | `update.rs:54-65,150,175`, `install.sh:13-25` | S | fixed |
| C10 | A broken `oxide.toml` can be overwritten with defaults (`unwrap_or_default` then save); config from a newer version loses keys on save; preset undo keeps one step only. | `oxide-ctl/main.rs:112`, `lib.rs:1011`, `presets.rs:117` | S | fixed |
| C11 | Displays: modes are typed, not picked; no mirror / disable; no EDID make/model. | `pages.rs:638`, `drm.rs:300` | L | fixed (modes, off, mirror, make/model; tested nested only, not on real screens) |
| C12 | CI: no fmt, clippy, shellcheck, qmllint, phone/wear builds, no permissions block, actions not pinned. | `ci.yml` | M | fixed (clippy for real mistakes, phone and watch builds, emulator test, pinned actions; no fmt check on purpose: the code is not rustfmt-formatted) |
| C13 | Docs out of date (see section D). | `docs/*.md` | S | fixed |

## D. Doc corrections found
`INSTALL.md` (Sound page needs wpctl; services must be running), `TROUBLESHOOTING.md` (real symptoms and commands), `SETTINGS.md`
(missing pages, mute), `GETTING-STARTED.md` (sidebar groups, keyboard note, "first 10 minutes"), `ARCHITECTURE.md` (protocol
list, vendored smithay patches), `IPC.md` (`unlock`), `PHONE.md:99-116` (key check order, "one try", "revokes at once"),
`UPDATES.md` (tagged_only default, start delay), `ANIMATIONS.md` (telemetry pulse keeps drawing).

## E. What already works (do not touch)
Theme pipeline (one Theme singleton, live theme.json), radius scale, `Pop.qml` behaviour, per-screen bar/wallpaper, launcher speed,
IPC socket mode and subscriber back-pressure, security-context itself, session-lock rendering (only the lock surface is drawn),
atomic config writes, safe mode and crash loop, ChaCha20-Poly1305 sessions with per-direction keys, size limits on frames.

## F. Order of work
1. Security S1, S2, S6, S3, S5, S8, S11, S10 (small, testable) then S4/S7/S12 (protocol).
2. Reduce motion (D1-D3), Lane hardening, first-run card.
3. Connectivity C1, C3-C5, C8, C9, C2 (quick settings), docs.
Builds: the compositor and the Android app are too big to build on the development server; they are built by CI
(`.github/workflows/ci.yml`). Small crates (`oxide-config`, `oxide-ai`, `oxide-remote-proto`) are tested locally.

## G. Work log

Finding → commit(s), in the order of the tables (`git show <hash>` for the details).

| # | Commits |
|---|---|
| S1 | e1057a0 |
| S2 | de4f6ed, e1057a0 (session lock) |
| S3 | 0aa4d51, 1aaffea (fetch_url in full mode), 109b3f8 (docs) |
| S4 | ff30472, 428dd74 (docs) |
| S5 | 2ae5b81, ae15eb1 (API key only to the official API) |
| S6 | d6398bd |
| S7 | 7c3c7f3, e1057a0 (ForceUnlock) |
| S8 | bdc3bb3 |
| S9 | 0ec51da |
| S10 | 0821c1d |
| S11 | 1d85fbc |
| S12 | ebd4613, ff30472 (handshake limits), 8262ddd (Forget closes sessions, key file 0600) |
| S13 | 0aa4d51, ea7421d (full confirmation text) |
| S14 | 1d86855 |
| S15 | 3f945cf |
| D1 | 02592ef, a1a04c1, 5ea573b |
| D2 | 02592ef |
| D3 | bacfe34, 7268bf3, accd99c (quick settings) |
| D4 | bacfe34 |
| D5 | bacfe34 (tokens), 364f3c6 (text scale), 0821c1d, 8634335, d201380 (adopted in notifications, switcher, launcher) |
| D6 | none |
| D7 | 1d85fbc |
| D8 | 8634335 |
| D9 | c71baab, d201380, b2d7894, e91cd8b |
| D10 | 09d21c4 |
| D11 | 291563d |
| C1 | 15fb713 |
| C2 | accd99c, fb948c8 |
| C3 | 87e3068 |
| C4 | 19a90a8 |
| C5 | c67438c |
| C6 | accd99c, f8b03ef |
| C7 | 8262ddd |
| C8 | 1aaffea, ea7421d |
| C9 | bdc3bb3 |
| C10 | e0772a1, 2ae5b81 (five undo steps) |
| C11 | 4eb0b2f and the commit after it |
| C12 | df4a7b7, 5b00172 |
| C13 | 6e0e69d, 428dd74, 109b3f8, bd30b11, bdc3bb3, a1a04c1, 59e1caf, and the docs pass after them |

Not from this list but done in the same night: b42e219 (DRM: no dead wl_output after a failed init, paced frame
callbacks), ebda6c7 (accessibility card), 33dcdaf (third-party bar protocols), 91fe286 (importers), db532bf (screen
sharing), 7d5e22f (session restore), 1f63c81 (shortcut sheet), a2084dc (launcher windows, Alt+Tab scope), 492f075
(binding modes), e0e6955 (build fix).
