# Changelog

## 0.46.0

### Phone app 0.12: a music player of its own, and everything closer

* **Music on the phone, without a PC.** A new *Music* page: your playlists, likes, albums and history, recommendations, search,
  lyrics, "songs like this", the queue, shuffle, repeat and a sleep timer. It goes on when you close the app, with controls on the
  lock screen, and the PC can be off. Sign in once with your Google account, on Google's own page.
* **Move the music:** *Play on* sends what plays to one of your PCs, or back, and it goes on from the same second.
* It uses YouTube Music's own player, so it has YouTube's rules: **no ads with YouTube Premium, ads without it**, and it needs internet.
* **PCs and Music** at the bottom of the app, and a small player above them wherever you are.
* **Your PC's windows and programs:** see what is open, bring it to the front, close it, or start any installed program.
* **Quick buttons** on every PC (touchpad, programs, control, assistant), and the PC's numbers on top of *Control*.

On the PC: the music player tells the phone at once when it is paused or changes songs.

Needs Oxide 0.46 on the PC for the windows, the programs and its music; the music on the phone itself needs no PC at all.

**How much of this was tried.** On an Android 14 emulator: YouTube Music's page in the background, search, Google's sign-in page, and
with a stand-in for the page the playing itself (the app closed, the next song, media keys, the screen off, the notification). In a test
window against a test desktop: every screen with real lists from YouTube Music, moving the music to the PC, windows and programs. Not
tried: a real account (so neither your playlists nor a whole song from YouTube on a phone), and a real phone.

## 0.45.0

### The assistant can do more, and trips less

* **Websites also without Chrome.** With only Firefox installed, everything on websites failed. It now offers to get a browser of its own
  (Google's Chrome for Testing, about 170 MB, in your home folder, no password needed; renewed every two weeks). It asks first.
* **Tricks are really done.** In 0.44.3 a double backflip was cut off before it began: every change of its mood stopped the move, and the
  mood changes with every answer. That also cut short waves and other gestures. It now finishes, and lands before the next move.
* **Your music:** "play my gym playlist, shuffled", "play something by Daft Punk", "go on where I was yesterday": it works with your
  YouTube Music login, playlists and liked songs, in the same player as the console.
* **Clicks land where it looks.** It had to convert every position in a screenshot itself and often got that wrong. Now it says what it
  sees and Oxide converts.
* **It keeps thinking.** Many requests ran into an API error about its earlier thinking (your log was full of them); it then went on
  without thinking for the rest of the session. That error can no longer happen.
* **One wrong shape does not stop a drawing:** that shape is left out and the rest is drawn.
* Notes it had made about shortcomings that are fixed now ("multiply by 1.25", "I can only do one flip") are ignored.

**How much of this was tried.** With a scripted stand-in for the model, in a test session: the browser from nothing to a page, a double
backflip and other moves, a cat with broken shapes in it, finding real songs (played by a stand-in player), the thinking setting against
a test server. Not tried: a real model, your own playlists.

## 0.44.3

* **The mascot drawing: found a real way to take the desktop down.** A path with a runaway number (or a huge path) became a line the size
  of a street, and painting it used gigabytes of memory in a test. Everything a drawing makes is now kept near the page, paths have a
  size limit, and the assistant is told when a number is far outside the page. The lines are plain Shape items again (no canvas, no
  special renderer).
* **Music: shuffle, and it remembers.** Quick menu (Guide button) > *Shuffle*. What plays, in which order and how far into the song is
  written down every few seconds (`~/.local/state/oxide/music.json`): after a restart of the PC the music card says *Continue*, and A
  or X carries on with the same songs, in the same order, from the same second.
* **The quick menu over a game shows the time and the date.**
* **The mascot can do anything physical:** "do a double backflip", "three spins and a bow", "run to the corner", "lie down", "get huge".
  The assistant puts moves together from flips (any number of turns, either way), spins, jumps, hops, rotations, shakes, poses of the
  hands, walking, gestures, words, moods, growing and bursts of hearts or sparks, instead of only the fixed gestures.

**How much of this was tried.** The drawing and the moves in a test window (no real GPU), shuffle and resume against a stand-in for the
player (the order, the saved file, the reload). Not tried: a real GPU, a real YouTube Music queue after a restart, the quick menu over a
real game, and how well a real model composes moves.

## 0.44.2

### Console over a game

* **The Guide button over a game shows the quick menu over the picture of the game**, not the console's home page. *Back to the game*
  is the first row; B or the Guide button again goes back to the game too; *Console home* opens the console itself.
* **The pointer disappears the moment you use the controller** (a button, the d-pad, a stick) and comes back when the mouse moves. It
  stays while the controller moves the pointer in an app you started from the console.
* **The game that you see has the focus.** When the console closes, the game (what fills the screen) gets the keyboard focus at once,
  also when other things closed in a different order. Steam and the games choose the controller layout by that focus: a game that
  was seen but not focused got the desktop layout, where every button does something else.

**How much of this was tried.** It builds and the controller tests pass. Not tried: a real controller with a real game (the quick
menu over a game, the focus after it, Steam's layout): I could not do that without taking over your screen while you play.

## 0.44.1

* **The mascot no longer crashes when it draws.** The drawing used a canvas that brought the assistant down on some Qt builds; it now
  draws with lines the GPU renders itself (the same kind the mascot's body is made of), and big filled shapes are cheaper.
* **Sign in with your Google account in the console's music** (*Playlists* or *Liked songs*, press A): Google's own page opens in your
  browser (Chrome, Chromium, Brave, Edge or Vivaldi: a window of its own; otherwise Firefox, where an account that is signed in already is
  taken at once). Your password is never seen by Oxide: only the YouTube cookies are kept, in `~/.config/oxide/ytmusic-login.json`
  (only you can read it). Your playlists and liked songs show up, and with YouTube Premium the music plays in Premium quality.
  (Music played through Oxide never had ads in the player.) `ytmusic-tui`'s login still works without it.

**How much of this was tried.** The drawing in a test window with the new lines (no real GPU), the sign-in's parts (the browser link, the
cookie file of Firefox, saving, the cookie file for the player). Not tried: a real Google sign-in and a real Premium account.

## 0.44.0

### The mascot draws and explains, like a teacher at a whiteboard

* **Ask "how does ... work?"** and it walks to a board, takes a pen and draws stroke by stroke while it explains, one small step at a
  time: handwriting, arrows, shapes, waves, formulas, real drawings.
* **"Draw me a ..."** works too, and it can draw **straight on your screen**: a ring around the button you need, an arrow, a note.
* **You set the pace:** back, pause, next, show again, read aloud. **Ask** something in between: it draws the answer and then goes on
  with the lesson.
* Save a drawing as a picture; move the board by its top.

How to use it: [docs/COMPANION.md](docs/COMPANION.md).

**How much of this was tried.** A whole lesson about quantum computers, a question in between, a free drawing, drawing on the screen,
light and dark, reading aloud (with a stand-in for the voice) and saving, in a test session. The lesson was written beforehand: how well
a real model draws and explains was not tried yet.

## 0.43.0

### The assistant can do anything you can do at your computer

* **Websites:** it operates a browser window of its own, with your logins if you log in there: forms, bookings, orders, web apps.
  Needs a Chromium-based browser.
* **Later and again:** "every weekday at 8 ...", "in two hours ...", "when the download is done ...".
* **Long and interactive programs** run in the background, and it answers what they ask.
* **It sees** pictures, PDFs, the clipboard and the webcam, and single windows sharply enough to read them. It can drag.
* **It asks you** when a choice or a step is yours, and goes on with the answer.
* **Services:** connects MCP servers (smart home, music, calendar, code and many more) and uses their tools.
* **It learns:** what took it several tries it writes down as a how-to for the next time.
* **Big jobs:** no stop after 100 steps or when the conversation gets long; at the cost limit it asks whether to go on.
* ***Allow all for this request***: one click instead of twenty. Risky steps are still asked, on websites always the last one (buy,
  send, delete). What runs without asking is in [docs/ASSISTANT.md](docs/ASSISTANT.md).

### Desktop

* **Administrator password window:** programs that need root (`pkexec`, installing software, disks) can finally ask for the password.
  Oxide had none, so they failed unless you had started a polkit agent yourself.
* Capital letters typed by the assistant or from the phone arrive as capitals.

**How much of this was tried.** With a stand-in for the model that calls every new ability, a real Chrome and a test shop, in a test
session. Not tried: a real model with these abilities, the password window with a real password, the webcam, a real MCP service.

## 0.42.0

A round of research (what people ask for in 2026, see [docs/RESEARCH.md](docs/RESEARCH.md)) and a hunt for bugs in the newest
code. Things that were broken came first.

### Security

* **Phone permissions:** a phone or watch without *Run commands* could still run one by hiding it in a list of actions. Closed:
  only known, harmless window actions pass now. **Update your PCs.** Running commands is also refused while any lock screen is
  up, not only Oxide's own.

### Console and controller

* **X and Y are right on Xbox controllers** (they were swapped; PlayStation ones were fine).
* The controller counts as using the PC: no lock or sleep while you browse the console or its music.
* **Unlock with the controller:** press the D-pad on the lock screen for an on-screen keyboard.
* **Pin** games and apps to Home with Y. The **quick menu** has *Back to* and *Close* for the game behind it.
* Starting shows what happens: every program gets the *Starting* screen (also native games, which used to stay hidden behind the
  console), a hint when Steam takes long, and a message when nothing came. Flatpak Steam works.
* Fixed: the console lost its keyboard (and the controller did nothing) when a window opened or closed behind it or after
  unlocking; it popped up over a starting app; a controller that reconnected was not taken over; a second controller was
  ignored; Steam's copy of the controller doubled the presses; nothing worked with floating mode on.

### Desktop

* **Copy and paste between X11 and Wayland programs** works, both ways.
* **Title bars:** drag to move, pull the edges, double-click or the button to maximize, minimize. (Floating windows; tiled ones
  keep their place.)
* A video in a window keeps the PC awake.
* Games that ask for fullscreen before their window opens get it, on the screen they ask for.
* A screen that is unplugged and returns shows the workspace it had.
* `input.scroll_factor` works, what you drag shows under the pointer, menus of panels stay on the screen, and games can keep the
  pointer inside their window.
* Fixed: switching to a text console with two screens made Oxide use more and more of the processor; after unplugging a screen
  the keyboard typed into a window nobody could see (also for windows in a hidden scratchpad); constant wake-ups that cost
  battery; tab titles marked the wrong tab; typing from the phone stopped at the first character the layout does not have.
* `oxide-ctl window <uid> <close|focus|...>`.

### Notifications, screenshots, clipboard

* **Notifications do what apps ask.** A click runs the notification's own action (open the mail, the chat) and brings the
  app's window to the front; the small close button, a right click or a swipe puts it away. The time an app asks for is
  respected (also "until dismissed"), a notification stays while the pointer is on it, and critical ones stay until you close them.
* One that the app updates (a download, a volume level) changes in place, with a progress bar. Pictures that come with a
  notification are shown. Three at most are on the screen, "+9 more" opens the list.
* The list (new shortcut: `Super+Shift+N`) shows the pictures, progress and buttons too, and works with the keyboard.
* **Screenshot panel** (`Shift+Print`, or its tile in quick settings): an area, a window or the whole screen; copy, save to
  `~/Pictures/Screenshots`, both, or annotate in `satty` / `swappy`; at once or after 3 or 10 seconds. It also records the
  screen with `wf-recorder`: a pill under the bar shows the time and stops it. Programs that are missing are named.
* `Print`: cancelling the selection no longer empties the clipboard. Configs with the old command are updated.
* Clipboard history: the files can only be read by you (existing ones are repaired), and a copy that a password manager
  marks as secret, or that is gone before it can be checked, is never stored.

### Phone 0.11.0

* **Send files, photos, text and links to your PC** from Android's share sheet. Files go to the PC's Downloads folder (never
  opened by themselves); each phone has a *Send files* permission.
* `oxide-ctl phone send FILE...` puts files in the phone's Downloads while the app is connected.
* Quick settings tile *Clipboard to PC*.
* It finds your PC again when another PC got its address. Fixed: a double screen stream after going full screen, a mouse button
  that stayed down when the connection dropped, wake requests that got lost, the watch connection gone after an app update.

**How much of this was tried.** In a nested test session with real programs (Chrome, X11 clipboard tools, terminals), and the
phone app on an emulator. Not tried: a real controller, a real GPU, `slurp`, `wf-recorder`, `satty`, and files on a real phone.

## 0.41.1

* **Console mode keeps everything inside the console.** A game or app started from the console opens fullscreen. A short
  press of the Guide button brings the console back, and it returns by itself when that program closes, also when other
  windows are open on the desktop. Before, it opened as a normal desktop window and the controller stopped working.
* **The controller works in apps** started from the console (settings, a browser): left stick moves the pointer, A clicks,
  X right-clicks, right stick scrolls, the D-pad is the arrow keys (A is then Enter), B Escape, Y Tab, LB / RB Page Up /
  Down. Games get the controller to themselves.
* **Music page** in the console: your YouTube Music with covers, made for a controller: *For you*, your playlists, liked
  songs and search with an on-screen keyboard. It uses the login of `ytmusic-tui` and plays through `mpv` and `yt-dlp`, also
  while you play a game. The quick menu has a card with the cover, progress and controls. Needs `python3`, `mpv`, `yt-dlp`.
* The *Running* page: X closes a program.
* Not tried yet: a real controller in apps, and the music with a real login and real sound.

## 0.41.0

A security and polish release after an audit of the whole project (findings and status in
[docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md)).

**How much of this was tried.** Built and unit-tested by CI; the desktop, the shell and Settings ran in a nested test
session with software rendering, the phone app on an emulator. Not tried: a real GPU or DRM session, several monitors,
a real network or sound device, screen sharing in a live call, and the watch app on a watch. Please report anything odd.

### Phone and watch apps (Oxide Remote 0.10.0, watch 0.9.0)

* **Install these once by hand:** the old signing key was lost, so Android refuses them as an update. Uninstall Oxide
  Remote (phone) and Oxide Remote (watch), install the new apps from this release, and pair again. After that, the
  Update button works as before.

* **Closing the app no longer crashes it** ("Oxide Remote isn't responding"). Android waited for a part of the app that
  never ended. The app's process now ends cleanly, and reopening it works too.
* The **watch connection** runs in its own process: it goes on when you close the app.
* **Scan the QR code** in *Settings → Phone* with the phone's camera: the app opens with the pairing link filled in.
* Back on the first screen goes to the home screen.

### Security

* **Lock screen:** only the program that locked the screen can unlock it. Before, any Wayland program could lock a
  second time and then unlock. `oxide-ctl unlock` now only removes a lock whose locker has crashed or was killed; while
  the locker runs it refuses (stop the locker first, see TROUBLESHOOTING).
* **Sandboxed apps (Flatpak)** no longer see the screen-capture, clipboard-manager, panel (layer-shell), lock and
  window-list interfaces, so they cannot read the screen, the clipboard or window titles, or draw fake prompts.
  XWayland has no abstract socket any more, so a sandbox without its X11 permission cannot reach X11 either.
* **Focus stealing:** a program can no longer make up an activation token to grab the focus while you type; it gets
  marked as wanting attention instead.
* **Assistant, safe mode** (the default) now asks for everything except a short list of harmless actions: looking at
  the desktop, moving windows, a fixed list of read-only commands, opening installed apps, reading your own documents.
  Before, any command that merely *started* with an allowed word ran. Commands it starts never get your API keys;
  web pages, the clipboard and window titles are marked untrusted; it cannot reach your local network unless you
  approve that exact address; the confirmation shows the whole command. Your `ANTHROPIC_API_KEY` is only sent to the
  official API. Table in [docs/ASSISTANT.md](docs/ASSISTANT.md).
* **Presets and imports** show a risk report (commands at login, keys that run commands, environment, another
  assistant server…) and ask before anything new can run. A preset never changes your update source. Undo keeps five
  steps. See [docs/PRESETS.md](docs/PRESETS.md).
* **Phone pairing v2:** the 6-digit code can no longer be guessed offline by someone on your network who pretends to
  be the PC (CPace key exchange; every attempt tests one guess, three wrong tries end it). The phone checks the PC
  before it shows *Connected*, and the PC does nothing for a phone until it has proved its key. Phones with an old app
  need an update to pair (old pairing only with *Allow pairing from old phone apps*); phones already paired keep
  working.
* **Phone permissions:** each paired phone has its own permissions (control, media, power, run commands, unlock,
  clipboard). *Run commands* is **off by default, also for phones paired before**: switch it on in *Settings → Phone* if
  you use the phone's command or assistant features. While the PC is locked a phone cannot run anything without the
  unlock permission and *Let my phone unlock this PC*. Forget now ends a live connection at once.
* **Updater:** only a checked `https`/`ssh` repository and plain branch name, safe git calls with time limits, only a
  newer release is offered, and with `signing_key` a release must be signed by that exact key. Rollback restores the
  shell's QML module too.
* **Wi-Fi password** is passed to NetworkManager privately (it was visible to every user in `ps`).
* **Theme values** (accent, terminal font, cursor) are checked before they are written into the terminal configs.
* **Notifications** show app text as plain text (no styling or remote images). Bad bar module ids are refused.
* The scripting socket cannot be frozen by a slow client, and without `XDG_RUNTIME_DIR` it lives in a private folder.

### Design

* **Text size** applies everywhere in the shell: the last fixed sizes use the theme's type scale.
* **Console mode** takes its accent and tints from the theme (always readable on its dark background); icons that were
  nearly black there are visible.
* More of the shell works with Tab, Space and Enter (quick settings, lock editor, assistant, clipboard, snap layouts),
  with tooltips.
* **Reduce motion** really works now: *Animate things: off* (or *Theme → Accessibility → Reduce motion*) stops every
  shell animation and loop, the overview zoom, wallpaper and night-light fades and the telemetry pulse.
* **Accessibility card** in *Settings → Theme*: a high-contrast palette (dark and light, checked against WCAG AA by a
  test), a text-size slider (80–160 %) and reduce motion. See [docs/ACCESSIBILITY.md](docs/ACCESSIBILITY.md).
* **Keyboard everywhere:** Escape closes every popup; Tab, Space/Enter and arrows work in quick settings,
  notification centre and calendar, with a visible focus ring; tooltips on icon-only bar buttons.
* **First run:** a one-time welcome card with three hints. Launcher: a *No matches* row, long names are shortened.
  Lock screen: *Caps Lock is on* warning. Notification centre: click a notification to read all of it.
* The Alt+Tab switcher scrolls when there are many windows; corners follow the theme's roundness.
* Displays with different scales: each window gets the scale of the monitor it is on, also after a move.
* Fixes: unplugging the monitor the overview is on no longer crashes Oxide; removing a key from `bar.json` brings back
  its default; a broken `oxide.toml` is never overwritten with defaults (a copy is kept as `oxide.toml.broken-…`).

### Connectivity

* **No internet / sign-in needed:** quick settings say when a network is connected but has no internet, with a *Sign in*
  button for hotel and train networks.
* **Quick settings:** wired PCs show *Wired* (and an Ethernet tile without Wi-Fi), secured networks have a lock and you
  can join them, *Connecting…* / *Failed – wrong password?*, VPN and airplane-mode tiles, output and microphone with a
  device list. A missing NetworkManager, PipeWire or brightnessctl says *Not available* and how to fix it, instead of
  dead controls.
* **Wi-Fi, Bluetooth and Sound pages:** nothing spins forever any more; *not installed* and *not running* are told
  apart with the exact command to fix it; nmcli errors in plain words; a wrong password reopens the prompt. The Sound
  page now reads mute correctly.
* **Settings → Phone** no longer freezes the window while it talks to the phone service; it shows a QR code next to
  the digits, one line saying where pairing stands, and per phone its permissions.
* **Phone connection:** the app notices a dead connection and reconnects by itself (*Reconnecting…*), instead of a
  frozen *Connected*. Clipboard items from the PC are marked sensitive on Android; password-manager clips are skipped.
* **Assistant connection:** busy or overloaded servers are retried with back-off, a reply that was cut off says so,
  Stop works at once, and the panel says when the assistant process stopped instead of staying silent.

### New features

* **Shortcut sheet:** `Super+/` lists every shortcut of your config with a description, searchable. `oxide-ctl binds`
  prints the same list. See [docs/SHORTCUTS.md](docs/SHORTCUTS.md).
* **Several actions on one key, and binding modes** (like a resize mode): `[[mode]]` in `oxide.toml`; the bar shows the
  active mode.
* **Launcher finds open windows**: type part of a title or app and Enter goes to it, on its workspace.
* **Alt+Tab scope** (`switcher_scope`: all windows, this workspace, or this app) and `` Super+` `` for the next window of
  the same app.
* **Screen sharing out of the box** in browsers, Discord, OBS and Zoom: Oxide writes the portal configuration for
  xdg-desktop-portal-wlr and offers a screen chooser; `oxide-ctl doctor` checks the pieces. See
  [docs/SCREEN-SHARING.md](docs/SCREEN-SHARING.md).
* **Third-party bars:** waybar, ironbar, DankMaterialShell and Noctalia get workspaces and a task bar through
  ext-workspace and wlr-foreign-toplevel-management. See [docs/THIRD-PARTY-SHELLS.md](docs/THIRD-PARTY-SHELLS.md).
* **Import from sway, i3, niri and Hyprland (also `hyprland.lua`):** `oxide-ctl import <hyprland|sway|i3|niri>`, or
  *Settings → Config → Import* with a preview. See [docs/GETTING-STARTED.md](docs/GETTING-STARTED.md).
* **Session restore** (opt-in, *Settings → Desktop → Reopen programs at login*): the programs open when you log out
  come back on their workspace. `oxide-ctl session save|show|clear`.
* **Displays:** pick the resolution and refresh rate from what the screen offers, see its make and model, turn a screen
  off (one always stays on, also when the enabled one is unplugged) or let it show the same as another one. A change
  that could leave you with a black screen goes back after 15 seconds unless you keep it. `oxide-ctl displays` lists the
  screens and modes; new keys `disabled` and `mirror` in [`[[monitor]]`](docs/CONFIG.md#monitor). A size the screen does
  not offer now uses its recommended mode. Not tried on real screens yet.

### Under the hood

* DRM: a monitor that fails to start no longer leaves a dead output behind; frame callbacks of frames with nothing to
  draw are paced to the refresh rate, so a client cannot make the compositor spin.
* IPC state carries `animations` and the active binding `mode`; new `binds` request.
* A config written by a newer Oxide is backed up before an older one saves it.
* CI: read-only token, shellcheck on the session scripts, a QML syntax check.
* `docs/oxide.default.toml` regenerated; docs updated throughout (no more "0 % CPU when idle": the compositor renders
  only when something changes, and an idle software-rendered test session measured about 6 %).
* **Tabs with the mouse:** click a tab to show it, middle-click to close it, turn the wheel over the strip.
* Session restore brings a fullscreen window back fullscreen.
* A key bound to `oxide-ctl ipc shell lock` or `editLock` works (it did nothing; the default lock keys were fine).

## 0.40.0

The Oxide console, redone as a real console environment.

* Home: your Steam games, newest played first, with their own artwork as a full-screen background that cross-fades as you move, the game's logo, when you last played it and its size, a big Play (or Resume) button, and a row of covers that slides under the selection. After the games come doors to Library, Apps and Settings. Soft colour blobs tinted by the selected game move behind everything.
* Pages (LB / RB): Home, Library (every game, a cover grid), Apps (a grid with icons), Running (what is open: A goes there), Settings (volume, mute, brightness, do not disturb, console sounds, Wi-Fi, Bluetooth, all settings) and Power (lock, sleep, restart, shut down, log out; the dangerous ones need A twice).
* The Guide button inside the console opens the quick menu (a side panel with volume, mute, brightness, do not disturb, sounds, close). Start jumps to Settings, Select to Home.
* Starting a game shows a "Starting ..." screen with its cover, and the console gets out of the way when the game's window appears. A game that is already running is resumed, and its tile says "Playing".
* Sounds (freedesktop theme: opening, starting, warnings), switch them off in Settings. Everything scales with the screen size.
* Oxide Console session: pick "Oxide Console" at the login screen (or Settings > Desktop > Restart as a console, or `oxide-ctl session console`) and Oxide starts as a game console: a logo, then the console; no bar; programs open fullscreen; the console comes back when you close the last program; the Guide button always opens it (in a game too). Power > Desktop (or Settings > Console session) goes back to the normal desktop. `oxide-ctl session desktop|console` chooses the next start. `make install` installs the login entry (contrib/oxide-console.desktop).
* Tested here on a real PC (nested in a live session; Steam, systemctl and brightness were stubbed): all pages, the quick menu, the starting screen, the console session (fullscreen programs, the console coming back, the logo shown once), switching sessions. Not tested: the login entry and oxide-session's restart loop on a real login, the console on the real display backend, the 0.6 s Guide press in a game, sounds on real speakers.

## 0.39.0

* The Oxide console: the Guide (Xbox / PlayStation) button opens a full-screen interface made for a controller (Settings > Desktop > Controller turns it on). Tabs: your Steam games (with their covers), all apps, what is running, and System (volume, brightness, Wi-Fi, Bluetooth, settings, lock, sleep, restart, shut down, log out). D-pad or left stick moves, A starts, B goes back, LB / RB change tab, Menu jumps to System, the Guide button closes it. It also opens over a game (the game keeps running).
* The controller no longer drives the desktop (the pointer / click / shortcut mapping of 0.38.0 is gone): it only drives the console. While the console is open the controller is grabbed, so a game behind it does not also get the presses.
* Games first: nothing of this touches a game. When a game has the focus (fullscreen, a Steam / Proton game, gamescope, or a program that captured the pointer) a short press of the Guide button stays with Steam; hold it for 0.6 s to open the console. The pointer jump of "cursor follows focus" is off in games too.
* Tested on a real PC (nested in a live session, with a real Xbox 360 pad connected): the console opens and closes, the tabs, the carousel, Steam games with covers, apps, running and System all work with keys, the controller is found, and dialogs stay in front of a tiled window. Not tested: the urgent dot, a game running behind the console, the long Guide press in a game.
* New action `console` (Settings > Shortcuts: "Oxide console") for a key.

## 0.38.0

* Dialogs stay in front: in the tiling layout a window an app opens as a dialog (it has a parent window, or cannot change size) now stays in front of the tiles when you click another window, like an always-on-top window.
* Cursor follows focus (Settings > Layout / Window manager, off by default): when the focus moves by keyboard, shortcut or a new window and the pointer is not over that window, the pointer jumps to its middle.
* Super overlay by button: a new action `show_overlay` (Settings > Shortcuts, "Show the Super overlay") shows the overlay you get by holding Super (bar, workspaces, hints) for 6 seconds, also over a fullscreen window; again hides it.
* Console mode (Settings > Desktop, off by default): the desktop with a game controller. Left stick moves the pointer, right stick scrolls, A clicks, B is Escape, X right-clicks, Y opens the launcher, D-pad moves focus, LB / RB change workspace, Select shows the overview, Start the quick settings, L3 toggles fullscreen, and the Guide button shows the Super overlay. While a program is fullscreen only the Guide button is Oxide's; every other button stays with the game.
* Tested: cursor follows focus and the overlay in a nested session; the button map and stick curve with unit tests. NOT tested: console mode with a real controller (this server has none and no uinput), dialogs staying in front (needs an app that opens a dialog while tiled). Controllers are read from /dev/input; if yours is not found, run `oxide-ctl doctor` and tell me what `ls -l /dev/input/event*` shows.

## 0.37.0

* Always on top: `Super+Ctrl+T` keeps the focused window in front of the others (it floats); again to let it go. Different from pinning, which only puts a window on every workspace. Also in Settings > Shortcuts.
* Saved layouts: `oxide-ctl layout save <name>` remembers, per app, the workspace and whether it floats (and where); `oxide-ctl layout load <name>` puts the windows that are open now back there (apps that are closed are skipped); also `list` and `delete`. The assistant can run these too.
* Tested in a nested session: always on top (a floating window stays in front when another window gets the focus) and a layout saved, scrambled and loaded back. Not done: type-to-search in the Alt+Tab switcher (the compositor owns the keys while Alt is held, so it needs its own key handling and a test on real hardware).

## 0.36.0

* Urgent windows: an app that asks for attention (a message, a finished job) and is not given the focus is marked with a pulsing dot on its workspace in the bar; `Super+U` goes to it. (Shown for the number, dot and button styles of the workspace module; the carousel styles do not show it yet.)
* Show desktop: `Super+Alt+D` hides every window on the screen, again brings them back where they were. Both are in Settings > Shortcuts.
* Tested: show desktop in a nested session (hide, bring back, hide again). Not tested: the urgent dot (needs an app that sends an activation request while unfocused).
* Research notes for this round are in docs/RESEARCH.md.

## 0.35.1

* The assistant is less boxed in: up to 100 steps per request (was 25), replies up to 16000 tokens (4000 cut big answers and scripts off), shell commands may run up to an hour, root work through `pkexec` (you are asked), and its instructions now say it is a general agent that works things out itself (scripts, the web, screenshots, input) and keeps going until the job is done. The cost limit per request and the confirmation rules still apply. The model is unchanged (Haiku 5.5, low effort by default): pick a bigger model and effort in Settings > Assistant for hard jobs.

## 0.35.0

* The assistant is no longer stuck at "I can't do that": new tool `extend_oxide`. When nothing it has (tools, shell, mods) can do the job, it says the thing needs a change to Oxide itself, and you approve: propose (it gets the source on a branch `ai/<name>`), it makes the change, build (cargo build and test in the background), apply (runs `contrib/install.sh`, the old version is kept) and `oxide-rollback` to undo. You are asked at every step, also in "full" permission mode. Needs git and cargo on the computer. Only the proposal and the safety rules are tested; the whole loop (clone, build, install) has not been run end to end yet.

## 0.34.0

Memory (numbers from a test sandbox with software graphics, so only the proportions count):

* Fixed a leak in the compositor: every window you closed stayed alive in the Alt+Tab list (a window and its pictures, up to 64 of them), so the compositor grew by about a screenful of memory for every window opened and closed. It stays flat now (a test that opens and closes 48 windows went from growing without limit to 84 MB, then 108 MB and nothing more).
* The shell is about 45 % smaller at rest (194 MB to 109 MB): the quick settings, launcher, calendar, notifications, window options and clipboard panels exist only while they are open (and for a moment after) instead of sitting in memory as empty full-screen windows, and the wallpaper window is not loaded at all when the compositor draws the wallpaper.
* The assistant's chat panel is created when you open it and freed when you close it; the mascot's window is gone when it is hidden (idle assistant process: 29 MB).
* The wallpaper keeps only one copy of the picture (in graphics memory); the second copy in ordinary memory is dropped after the upload (8 MB on 1080p, 33 MB on 4K).

## 0.33.2

More from running everything in the sandbox:

* Fixed: the assistant and the mascot did not start at all with Qt 6.8 (a QML parse error: an item was called `char`, which newer parsers read as a reserved word). It is called `figure` now, so it loads on every Qt version.
* Settings: the command for the accounts helper no longer depends on which folder you are in (the installer puts the files in `~/.local/share/oxide/accounts`); a long explanation on the Window manager page is a normal note instead of capital letters.
* Checked with a tall window (no scrolling needed): every Settings page, the bar, menus, lock screen and editor, floating, tiling and scrolling layouts, the Alt+Tab switcher, the mascot with its bubble and the chat panel. No other overlaps found.

## 0.33.1

Found by running the whole desktop (compositor, shell, Settings, lock screen, menus) in a test sandbox on a server and looking at every page:

* Settings: descriptions on the style, layout and window-manager cards, and the second line of every row, were cut off at the edge of the window or ran under the buttons (Phone, Config); they wrap now and end in "…" after two lines. The Mods page has the same header as the others.
* The untested snap layouts overlay is not loaded by the shell yet (a QML error in an optional part must not be able to take the whole shell down).

## 0.33.0

From a round of research on what people want from a window manager (docs/RESEARCH.md):

* Input methods: typing Chinese, Japanese, Korean and accented letters (fcitx5, ibus) and on-screen keyboards work now: Oxide speaks `text-input-v3`, `input-method-v2` and `virtual-keyboard`, and draws the input method's candidate window under the text cursor.
* Virtual machines, remote desktop viewers and games can take every key (`keyboard-shortcuts-inhibit`); Super+Escape takes the keys back (and gives them again). The VT-switch keys always work.
* Pinned windows: Super+Ctrl+P (or `sticky = true` in a window rule) pins the focused window: it floats and follows you to every workspace (a video call, notes, a player).
* Also advertised now: single pixel buffers, content type hints, xdg-foreign (dialogs of other processes), the system bell.
* Fixed (probably the "frozen workspace bar"): while the shell was busy animating, the compositor's state updates filled the socket, and the compositor then dropped the shell for good (a half written line, a closed connection), so the bar stayed as it was until the shell restarted. A busy subscriber now only gets the newest state when it can take it, and is dropped only after ten seconds of taking nothing; the shell also connects again by itself when its connection ends. (I could only reproduce the socket part, with a subscriber that stops reading.)
* Fixed: the compositor's socket was meant to be private (mode 0600) since 0.27.0, but the change landed in the wrong branch and never applied to the real socket. It does now.
* Task bars and switchers can list the windows (`ext-foreign-toplevel-list`).
* Fixed: `cargo test` failed when a file-sync tool had left `*.conflict-*` copies in the examples folder; the video timing test only enforces its speed limit when `OXIDE_STRICT_TIMING` is set.
* Hot corners (Settings > Desktop): rest the pointer in a corner for a moment (default 350 ms; not while something is full screen) and it opens the overview, launcher, quick settings, notifications, scratchpad, locks, or pins the window. Off by default.
* Night light (Settings > Desktop): a soft warm tint over the whole screen that fades in and out in the evening (from/until, or always), strength adjustable. It is a tint drawn by the compositor, so it works on every screen without gamma tables. Off by default.
* Remember where programs were (Settings > Desktop, off by default): a program opens on the workspace where you last had it, and a floating one in the same place (`~/.local/state/oxide/places.json`).
* Sandboxed programs (Flatpak and other users of the security-context protocol) get a socket of their own and no longer see the privileged protocols (input methods, virtual keyboards).
* Touchpad pinch, hold and swipe gestures (other than the workspace swipe) reach the program under the pointer, so browsers, maps and image viewers zoom with two fingers (`pointer-gestures`).
* Snap layouts (floating mode, Super+Z): a picture of the places a window can snap to (halves, quarters, the whole screen); click one and the focused window goes there. (Not tested: there is no Quickshell on the machine I built this on.)
* Accounts: Settings starts a password dialog (a polkit agent) itself when the session has none, gives up after three minutes and says what it is waiting for.

## 0.32.0

* Settings > Accounts: make accounts for friends. A guest account (random password you read out, only sound and screen, expires after the hours you choose and its files are removed), or an account with a name and password and the permissions you pick (sound, graphics, printers, USB drives; "Administrator" is a separate switch with a warning). Removing an account removes its files after a second click. Only accounts made here can be removed here; the account you are using never can. New homes are private (mode 0700).
* How it stays safe: the work is done by `contrib/oxide-accounts`, which runs as root through pkexec (the administrator's password is asked each time) and checks every name, password and permission itself. It must be installed once where only root can change it (`/usr/local/libexec`); Settings shows the command until it is.

## 0.31.0

* Settings > Assistant > Avatars is a gallery now: a picture of every avatar (and of the original robot, and the photo ones cut to their shape), click one to put it on, and for the chosen one Rename and Delete (a second click to confirm). The page keeps up with what the assistant does.
* Avatars from a photo: give a photo (the path of a jpg, png or webp file in Settings, or drop the picture on the Settings window, or ask the assistant: its `avatar` tool has `photo`, `rename` and `delete` now) and it becomes the mascot, cut to a circle, rounded square or square. It is animated: it breathes, sways and bobs, hops and squashes like the robot, and with the Alive animation it blinks (skin from just above the eyes closes them, also when it falls asleep) and its mouth stretches while it talks. Where the eyes and mouth are on the photo can be adjusted with sliders (Adjust eyes and mouth).

## 0.30.0

* Avatars have animations of their own: next to the main picture the assistant draws moving `parts` (the same 128 x 128 canvas, only that piece), each with a `role` that ties it to the mascot's own animation (armL / armR swing, wave, point and clap with the gestures; eyes look around, blink and widen; mouth opens while it talks; head leans and lags; tail, ear and antenna swing with the movement) and/or a `loop` that moves it by itself (a tail that wags, an ear that flicks), with a pivot to turn about. The tool tells the assistant to give every avatar parts that fit what it is.
* Settings > Assistant > Companion > Look follows what the assistant does: when it changes its avatar or color, the page shows it within a second, and a new avatar shows up in the list.
* The mascot's color is `color` in companion.json (ask the assistant to change it): only the body, hands and flakes change.

## 0.29.0

From the Oxide notes in your Brain (improvement plan and market research):

* A scrolling layout (the most asked-for one in the research): every window is a column on an endless strip that slides to the focused window. Settings > Layout (a third card, with the column width), `general.layout = "scrolling"`, and the cycle-layout key goes dwindle, master, scrolling. Focus moves with Super+Left/Right.
* Safe mode: after two crashes in a row `oxide-session` starts the compositor with `--safe-mode` (default settings, no autostart, nothing is saved) so you can always get to Settings.
* The config file has a version now; a file from before it (or an older layout) is copied to `oxide.toml.bak-vN` before it is rewritten, so an update can never cost you your settings.
* Updates install only tagged releases by default (`[update] tagged_only`), and `verify_signatures = true` also requires a valid signature on the tag (`git verify-tag`).
* The Windows host's self-update and the scrcpy download are checked against their SHA-256 (a `.sha256` file next to the release asset; the checksum in scrcpy's release notes) and are refused when they do not match or none is published. Linux releases now carry a `SHA256SUMS` file.

The mascot:

* It can draw itself new looks: the assistant's new `avatar` tool makes avatars from SVG drawings (with optional drawings for the moods), and the mascot wears one instead of the robot. Settings > Assistant > Companion > Look picks one. See docs/COMPANION.md.
* The tricks look more real: every performance varies in pace and size, the hands swing in arcs, the eyes look where the body is going before it goes, the face lags a little behind the shell, the body stretches while it rises and squashes on landing (with dust after a hard one), a big move is often accompanied by a blink, and flips and spins last as long as their jump.

## 0.28.0

* Fixed: after changing the screen scale everything stayed blurry or pixelated, also after putting it back to 1. Windows, panels and the shell were only told their scale when they were created, so anything that was already open kept drawing for the old scale and was stretched. Every surface is told the new scale now (both the fractional one and the whole-number one), at once, whenever the scale changes. Also, a screen whose entry was removed from the config goes back to scale 1 instead of keeping the last scale.

## 0.27.0

From the improvement plan in your Brain notes (checked against the current code first):

* Security: the assistant's safety check could be passed with a new line (`ls` then `rm -rf ~` on the next line counted as safe and not risky, and a paired phone could run it without a question); a new line now counts like `;`. A test covers it.
* Security: the pairing code could be guessed by many handshakes at once (the three tries were counted after the check); every guess is counted before it is checked now, in the PC and the Windows host.
* Security: the compositor's socket gets mode 0600; the updater's lock is created in one step (no race) and never sits in a shared /tmp.
* Stability: a misbehaving client or a vanished seat in a popup grab no longer panics the compositor (the error is logged and the loop goes on); `oxide-session` starts the compositor again after a crash (up to three times in a row) and writes `~/.cache/oxide/crashes.log`.
* Updates: every install keeps the version before it, and `oxide-rollback` puts it back. docs/UPDATES.md explains automatic updates (no signature check), recovery and where the logs are.
* Repo: copies that a file-sync tool makes (`*.conflict-*`) are ignored; the five screenshots in `.uploads/` are no longer tracked; CI's limits are stated in TESTING.md.

## 0.26.0

* Fixed (floating mode): Alt+Tab (and any raise) did not bring the window in front: every layout pass put the window placed last on top again. The stacking order is kept now, so the window you switch to is the one you see.
* The clock flight on unlock works for every clock face: an analog, ring, stacked or words clock (or a 12 hour clock, or one with seconds) fades out on the spot while plain digits fade in, and those fly to the bar's clock.
* The mascot has much more life: its eyes make tiny quick movements and settle back, blinks are sometimes double and every glance blinks, it shifts its weight from side to side, the antenna twitches, the hands drift with the breath, it leans toward the pointer, it bobs to the beat while music plays (and sends out notes), it stretches when it wakes up, its mouth moves less evenly while it talks, it dips before big moves, and what it does when idle depends on the time of day (yawns late at night, coffee in the morning). 16 new gestures: hiccup, juggle, balance, stomp, peek, shy (it blushes), headbang, pace, sniff, cheer, peekaboo, dust, lookaround, hum, bounce and heart (it sends out hearts).

## 0.25.0

* The mascot is the robot again (the blob and the slime are gone).
* Floating mode works the way a floating window manager does: windows are snapped. Each one opens as big as the screen allows (or centered) and they lie over each other. Drag one and let go and it snaps back to its place; drop it at an edge or corner and it snaps there. Super+V takes the focused window out of its place: it floats, and you move and resize it freely; Super+V again snaps it back. Resizing a snapped window at its edges also lets it float.
* Focus and layering go together: Alt+Tab brings the window you choose to the front at once, so you see it while you choose, and the row of cards with the icons sits at the bottom of the screen instead of covering it. (Clicking a window raises it, as before.)

## 0.24.0

* Window manager is a choice now (Settings > Window manager): Tiling or Floating, and the settings follow it. Floating has its own section `[floating]` and its own page (the Layout page turns into Floating): new windows open filling the screen or centered at a size, with or without the gaps; drag a window against the edge of the screen and it snaps (left or right for a half, a corner for a quarter, the top for the whole screen) with an outline that shows where it lands; Super+Left / Right / Up / Down snap, maximize and put back; the width of the zone for resizing at the edges is yours; the Alt+Tab switcher can be turned off. The tiling-only keys (layouts, split sizes, scratchpad, swapping tiles) are not there in floating.
* The lock screen editor has a grid (16 to 64 px) and guides: elements snap to the grid, to the middle of the screen, to the margin and to each other's edges and middles (hold Alt to move freely); align buttons (left, middle, right, top, middle, bottom), "Space evenly", and the arrow keys nudge the chosen element (Shift: ten pixels).
* Every lock screen element has its own options in a panel on the right: the clock has five faces (digital, stacked, analog, ring, words), 12 / 24 hour and seconds; the date has six formats; the password field has four styles and a width and a hint of your own; the greeting can be your own words; battery and now-playing have styles. All of them: any font installed on the system (with search), weight, size, letter spacing, opacity, color (theme colors or your own set) and a soft shadow, and a reset for that element.
* The mascot is jelly now: much softer and wobblier (slow, bouncy springs), it stretches further after the mouse, and lying on the floor it slumps into a wide, flat puddle with a soft dome instead of staying a ball; it gathers itself up again when you pick it up.

## 0.23.0

* The mascot is a real slime now: its outline is a soft body that is simulated (a ring of points with springs, smoothing and a constant volume). Where you grab it decides what happens: held at the side, that side stretches out after the mouse and the rest trails behind; held at the top, the top stretches; held in the middle, all of it follows. Let go and it snaps back and wobbles. Dropped from high up it splats flat on the floor (or against a wall), bulges out sideways and slowly gathers itself, and quick moves of the window make it jiggle. The face and the antenna ride on the stretching skin. The floor shadow no longer shows while it flies.

## 0.22.0

* Fixed: Alt let go after a key remapped by Oxide (the Alt+letter shortcuts that send arrow keys, and Alt+click) still counted as a lone Alt tap for Electron apps, which showed their menu bar (File, Edit, View ...). Oxide now puts a key in between.
* Floating mode is a desktop like Windows or Plasma now: every window opens as big as the screen allows and the windows lie over each other (dialogs and fixed-size windows keep their own size). Alt+Tab (Shift+Alt+Tab backwards) opens a switcher with a card per window, with the app's icon, most recently used first; letting go of Alt brings the chosen window forward.
* The lock screen shows the desktop's picture blurred and a little darker, and the typing no longer flickers (the dots have fixed places and the glow animation is gone).
* The lock screen is arranged by you: Settings > Theme > Lock screen > Arrange opens it full screen and you drag the clock, date, greeting, password field, battery, now-playing, a note of your own and the Oxide mark where you want them (scroll over one to size it, chips switch them on and off, Save / Cancel / Reset). Also `oxide-ctl ipc shell editLock`. Saved in ~/.config/oxide/lockscreen.json.
* The clock flight on unlock is fixed: the lock's own clock now flies to the bar's clock, lands exactly on its time (also when the bar's clock shows no date) and the lock opens at that moment, so it no longer vanishes and comes back.
* The mascot is an expressive blob now (a soft wavy green body, a dark screen face with one tall and one round eye, a small smile, an antenna with a light) instead of the rust robot. Grabbing, hands, pointing and moods work as before.

## 0.21.0

* Fixed: the Caps Lock (and Num Lock, Scroll Lock) light of the keyboard did not follow the key: Oxide now tells the keyboard.
* Fixed: when a window closed next to another, the one that stayed came back as a tiny picture growing out of its top corner (its already full-size content was shrunk into the growing frame). The frame now grows and reveals the content, whose text keeps its size.
* Floating windows instead of tiling (Settings > Layout, or the `toggle_window_mode` action): every window floats, they overlap and open a step apart, you move and resize them with the mouse (hold Super and drag, or drag the edge or corner of a window, the cursor shows it), and Alt+Tab (Shift+Alt+Tab backwards) switches windows, most recently used first, like Windows. There is no scratchpad in this mode. Windows keep their places when it is switched on and go back to what they were when it is switched off.
* The scratchpad (Super+Shift+S): it is a layer now, not a place you go to. Opening it (Alt+Tab, or the S tab in the bar) shows its windows above the dimmed workspace, they pop in and leave the way closed windows do, Super+Shift+S on a window in it sends it back to the workspace (and on any other window sends it in), and the workspace strip in the bar gets a plate that slides over it while the scratchpad is open, with a tab that shows how many windows wait in it.
* The lock screen has a new look and moves: the clock settles in, then the date, a greeting and the field; the password dots pop in, a wrong password shakes the field, and when it opens the field gives way and the big clock flies to the clock in the bar (the bar's clock fades in where it lands).
* Moving a window to another workspace (Super+Shift+number or the next/previous keys) takes you along and keeps the focus on it, so pressing the key again moves it on.
* An app on another workspace (a messenger that got a message) no longer takes the focus. A window may take the focus when it has just opened or when you asked for it (a click on a notification, the launcher).
* Alt pressed and let go on its own is no longer passed to apps (Electron and Chromium apps showed their hidden menu bar: File, Edit, View ...). Alt in shortcuts and clicks works as always. Settings > Input > "Ignore Alt on its own".
* A swipe with the fingers switches one workspace, however far the fingers go (lift and swipe again for the next).
* Going to a workspace further away (Super+5 from 1) scrolls past the workspaces with windows in between, taking longer the more there are.
* The mascot has real physics. You can grab any part of it: the body (it hangs from the point you hold and swings, a tile with weight), either hand (the arm has a length: pull past it and the arm drags the body after the hand) or the antenna (it dangles by it). Let go and it keeps your speed: it is thrown, falls with gravity, bounces off the edges and floor of the screen, tumbles, rights itself and stands up, and then lives where it landed.
* Fixed: panels the mascot makes (charts, diagrams, notes) did not stay under the mouse when dragged (a small window moved by margins lagged behind the pointer). They are dragged inside a full-screen layer now, so they follow the pointer exactly, and never leave the screen.
* The mascot's bubble is as wide as its text (up to 640 px): it no longer breaks after a few words.
* The mascot's resting face is open and smiling again (the dry half-lidded look read as sad).
* The mascot shows what it does, at no cost in tokens: when the assistant works with something that has a button (volume or brightness, a new app, a reminder), it walks to that button on the bar and presses it (the control center, launcher or notifications open and close), watching only its own tool calls. It also takes a stroll now and then (onto the edge of a window, a corner) with a small gesture. Both are on by default and switch off in Settings > Assistant > Companion ("Show what it does", "Wander around").
* The assistant gets to know you without getting bloated. What every request carries is a fixed, small block: a profile card (who you are, 700 characters), how you like it to behave (250), and its personality (humor, directness, warmth, length, which move one step at a time from how you talk to it). The individual facts (up to 150) are looked up by matching words with your request (6 of them, a line) and cost nothing extra to keep; the learning call only sees what is related. Every dozen new facts (or a week) one small call merges and prunes the facts and rewrites the card. Settings > Assistant > "What it knows about you" shows it all and can forget it.
* The mascot's answers: the bubble is wide now (up to 640 px, scrolls when it is long) and stays until you close it with the cross or say something else; it no longer disappears by itself, nor when you start typing (the typing box sits under it). The assistant panel is back to its old width.
* The mascot carries the name you gave the assistant in Settings (before, its tool text called it Ferro). It speaks as a friend that does exactly what you say, with dry humor, short answers when it is an action and proper answers when you ask.
* The mascot walks: it accelerates, takes steps (small hops with a short squash), leans, and stops where it meant to (no more floaty gliding), and its hands trail behind and swing. Pointing: it walks over to the thing, stands beside it, aims a hand at it and outlines it with a glowing border (optionally dimming the rest of the screen), then walks home. `oxide-ctl ipc companion outline x y w h` shows it.
* A grown-up look: a rust body with a dark visor and eyes made of light (lids, slanted brows, a smirk), no more cartoon pupils, blush or hearts. Humor through timing: eye roll, sigh, deadpan, skeptic, ahem, slow clap, cracking knuckles, sip of coffee, mic drop, arms crossed, checking the watch, shush, typing furiously and more (49 gestures).
* Fixed: after restarting the PC or Oxide the borders, rounding and gaps were the defaults, not yours (like a Hyprland default). The compositor started with the right settings but kept the defaults as "your config", so the first power check (5 s after start) replaced everything with defaults. Your file was never wrong; `oxide-ctl reload` fixed a running session.
* The assistant panel is wide now (40 % of the screen, 520 to 820 px) so answers are readable, the message box grows with what you type (Shift+Enter for a new line), and Escape first clears what you typed instead of closing the panel.
* Mods: when you ask the assistant for something Settings cannot do (a bar widget, a panel, a tweak), it makes a mod (a QML file in ~/.config/oxide/mods) with its `mod` tool instead of editing shell files. The shell loads mods while it runs (nothing reloads, the assistant stays), and Settings > Mods switches them on and off or deletes them. `import Oxide` gives them OxideState, OxideTheme and Sys. `oxide-ctl mods` lists and switches them.
* The mascot: Ferro, the Oxide logo come alive. The tall tile is the body (with a face), the two small tiles are floating hands. It has physics (hops with gravity and a squashy landing, hands that trail behind when it is dragged, a springy antenna, falling rust flakes), 42 gestures (wave, clap, cheer, dance, spin, flip, laugh, dizzy, sneeze, love, shiver, drumroll, read, search ...), a face with brows, blush, heart and x eyes, moods that move on their own (typing while working, scratching while thinking, snoring asleep) and small fidgets when it is idle. It can point: its hand aims at a place on the screen and a ring pulses there, so it can show you where something is or teach you step by step (`gesture` and `point` in the assistant's companion tool, `oxide-ctl ipc companion gesture|point|unpoint`).
* The assistant and the desktop companion are a program of their own (`assistant.qml`, a second Quickshell started next to the shell) instead of a part of the shell. Asking it to change your Quickshell or this shell no longer makes it disappear when the shell reloads: it does not reload, a restart of the shell does not touch it, and the conversation (and the work it is doing) goes on. Super+A, Super+Shift+A and `oxide-ctl ipc ai|companion ...` work as before and start it when it is not running; the bar button asks it to open. (Shells without an `assistant.qml` keep the old behaviour.)
* The desktop companion (Super+Shift+A): a small animated character (idle, thinking, listening, working, happy, confused, sleeping) that lives on the desktop, moves, speaks in bubbles, draws live panels (system dashboard, charts, tasks, menus, diagrams, timers) and acts through the same assistant as Super+A. See docs/COMPANION.md.
* New assistant tools: `window` (one window by id: focus, close, float, tile, fullscreen, maximize, minimize, restore, move to workspace, move, resize, place), `arrange` (grid, columns, rows, main+side, cascade, custom layouts, with the result checked), `wait_window`, `show`, `companion`, `tasks`, `desktop_file` (bar, launcher, wallpaper, companion), `files`, `notify`. Every request now starts with a snapshot of the desktop (windows with ids, workspace, screens, load). Oxide's IPC gained `WindowOp` and window ids.
* Voice for the companion with the tools you have: microphone (pw-record), whisper.cpp/whisper/vosk to text, piper/espeak-ng/spd-say to speech; Settings > Assistant > Companion shows what is found.
* The companion speaks up (crashes, a program eating the processor, memory, disk, battery) quietly and only if you allow it.
* PC to PC is real video now: a PC viewing another PC gets its screen as H.264 tuned for delay (no frame held back, no B-frames), at up to 60 frames a second, instead of a JPEG per frame. Measured on one machine at 1080p60 (capture, encode and decode, no network): about 50 ms from grabbing a picture to showing it, 22 Mbit/s. A viewer that falls behind skips pictures instead of queueing them. Needs `ffmpeg` on both PCs (it falls back to JPEG without it, and phones keep JPEG); set `OXIDE_REMOTE_ENCODER=h264_vaapi` (or `h264_nvenc`, `h264_qsv`) to use a hardware encoder (VAAPI was slower than the software one on the test machine). `cargo run --release -p oxide-remote --example video_probe` measures the path on your machine.
* Oxide Remote on a PC (connecting PCs to PCs) now steers the other PC like a screen in front of you: the pointer follows your mouse without a click, left/right/middle buttons and the wheel (also sideways) work, typing and shortcuts go through, and the picture is full size at up to 60 frames a second. (Before, it behaved like a phone touchpad: the pointer only moved while a button was held.)
* Fixed: unlocking the PC from the phone could unlock and lock again a few seconds later: the idle timer did not know about the unlock and locked at once. An unlock (and anything a phone or watch does to the PC) now counts as activity; the unlock is also tried twice.
* Watch, move mode (the wrist as a mouse): works like a real mouse. Slow movement is exact and fast goes further (pointer acceleration), what is too small for a whole pixel is kept until it adds up (nothing is lost), tremor and a resting hand do not move it, and the gyro's rest value is learned and taken off by itself. New Calibrate: turn your wrist from the left to the right edge of the screen, tap Done, and that turn is exactly the screen's width.
* Clipboard sync (off by default): Settings > Phone > "Share the clipboard" on the PC and the same switch in the phone app keep the clipboard text the same on the PC and the phone (the phone while its app is open).
* PCs connect to PCs: Oxide Remote also runs as a window on a PC (`oxide-remote-desktop`, in the launcher as "Oxide Remote", and Settings > Phone > Other PCs). Pair it with another PC like a phone, then see its screen, control it, use its quick actions and share the clipboard.
* Updates: half a minute after login Oxide looks for a new version and, when there is one, shows a card with an Update button (and Later). Automatic installing is now off by default (Settings > Config > Updates switches it on). Builds with local changes are not offered an update.
* Fixed (Unity and other X11 programs): the pointer no longer vanishes over their dropdowns (the X11 default cursor was empty); floating X11 windows can resize themselves, so windows that open small and grow (Unity's editor windows) show their content.
* Phone app: the quick actions are a fixed grid of four in three groups (Windows, Media, PC): nothing scrolls sideways or is cut off, Unlock is the accent tile.
* Fixed (phone): "Oxide Remote is not responding": the watch service closed its Bluetooth socket on the main thread. Updates install again (0.7.0 had a different signing key).
* Unlock the PC from the phone: an "Unlock" tile in the app asks for the phone's fingerprint, face, PIN or pattern, then unlocks the
  lock screen. Off by default: Settings > Phone > "Let my phone unlock this PC".
* Oxide's own wallpaper engine: the compositor draws the wallpaper itself (photo, picture, color, theme, and a new slideshow of
  a folder with an interval and shuffle), cross-fading between pictures, scaled once to each screen. The shell no longer opens
  a wallpaper window of its own (other shells and compositors still get the old one).
* Oxide's own QML module: `import Oxide` gives any Quickshell config `OxideState` (workspaces, windows, focus, outputs, profile,
  dispatch) and `Sys`, like Quickshell.Hyprland does for Hyprland. Installed to ~/.local/share/oxide/qml; the shell finds it
  through QML_IMPORT_PATH. See docs/QML.md.
* Settings: every row has the same height, icon column and control height; sliders, switches, fields and choices line up on
  one edge, and corners use one radius.
* Phone: icons are centered by eye (each glyph's ink, not its box); the settings page asks Android for permissions once a second
  instead of every frame (the app could say it was not responding).
* Fixed (watch): the app "did not open": opened again from the launcher it showed the PC it was left on, and after 6 s the dark
  pointer screen. Leaving the app with a lit screen now ends the pointer, and opening it shows the first screen. Java could not
  reach the app's native methods (NativeActivity opens the library on its own): the library is loaded the usual way too.
* Watch: the PC state dot sits in front of its words, not on the icon.

* Fixed: Steam (and every other X11 program started from the shell or the launcher) said "Unable to open a connection to X":
  the shell and the autostart programs were started before XWayland was ready, so they had no DISPLAY. They now wait for
  XWayland (3 s at most), and D-Bus-activated programs get DISPLAY too.

* Watch: the bezel and the back button really work now (winit dropped the bezel's scroll events and swallowed the back key:
  a patched winit in `vendor/winit-wear` forwards them), with ticks under the finger and a scroll arc on the rim like Hearth.
* Watch: with the gyro mouse the screen stays on but black (keep-screen-on, brightness 0) so battery saver cannot freeze it.

* The workspace highlight has two settings again: *delay* (ms before it starts, 0 = at once) and *speed* (ms it takes, 0 = jumps).
* Watch: a proper Wear OS app: the touch bezel scrolls lists (volume on the controls page, the mouse wheel on the touchpad
  page), the back button goes back and closes the app from the first screen, the system's swipe-to-dismiss is off so the app
  keeps its place (a swipe from the left edge goes back inside the app).
* Watch: the gyro pointer is smoother and less sensitive (filtered angles, slow = precise, fast = far, no tremor), and goes on
  with the screen off in battery saver (wake-up sensors; Setup > Cursor > Screen off asks Android to allow it).

* New: **presets** (Settings > Presets, `oxide-ctl preset`): every setting under a name, with an automatic undo; and **GitHub
  sign-in** (device flow or the GitHub CLI) to keep presets and setup in a private gist. The assistant's API key never
  goes into a preset or to GitHub. See docs/PRESETS.md.
* New: the bar's workspace styles of the old quickshell (numbers, dots, buttons, bars, scroll, stretch). *Highlight delay* is
  in milliseconds: 0 follows at once.
* New: Oxide's default fish prompt is the pill prompt (folder, git branch, time) in the theme's colors, also in terminals
  that are already open (Settings > Terminal > Oxide's prompt).
* Fixed: after unlocking, the shell was killed by a protocol error (the lock surface was unmapped with a NULL buffer) and the
  bar came back only after the restart.
* Fixed: settings that were lost when another change (control center profile, assistant, preset) was saved at the same time:
  Settings now merges with the file and takes over outside changes; writes no longer share one temporary file.
* Fixed: kitty, fish and GTK did not follow a theme changed by anything but Settings (the assistant, a preset, the file).
* Watch: pointer filtered (One Euro) and chased by the phone, pinch clicks go back to where the pointer was 90 ms earlier, an
  adaptive pinch detector with a live strength meter, taps on the touchpad and the back swipe work on a touch screen.
* Phone and watch apps log panics to `crash.log` and keep running when one frame fails.

* Watch: the gyro mouse points like a finger and thumb at the screen and follows your hand, a pinch clicks, and it keeps
  working with the screen off while the app is open (foreground service; ends when the PC is left or the app closed).
* Watch: icons are aligned for the eye (each icon centered by its ink and mass, measured; `scripts/gen_icon_metrics.py`).

* New: natural scrolling is set apart for the **touchpad and the mouse** (`mouse_natural_scroll`).
* New: **swipe between workspaces** with a set number of fingers on the touchpad (2, 3 or 4; Settings > Input).
* New: the bar's workspace highlight has a **delay and a move time** (Settings > Bar > Workspaces).
* Watch: made for the round screen (lists and rings that follow the circle, scrolling with momentum and the bezel), a
  smoother touchpad (pointer moves are joined on the Bluetooth link and glided by the phone), and the gyro mouse has
  two modes: *Move* (like a mouse) and *Point* (the pointer goes where the arm points).

* New: the **watch works without Wi-Fi**: it talks to the phone over Bluetooth and the phone passes everything to the PCs
  (phone app: Settings > My watch). The watch is paired with the phone by a 6-digit code and shows the phone's PCs.

* New: **Oxide Remote for Wear OS** (`wear/`, docs/WEAR.md): PC list with wake-up, touchpad or gyro mouse (pinch to
  click), controls and stats as swipeable pages, theme (watch, color, PC), updates.
* Fixed: X11 menus and dropdowns (Unity and others) keep the arrow cursor, and X11 popup windows appear at their own
  place and size instead of as a large empty floating window.
* Changed: phone app updates install through a broadcast receiver (as in Hearth), show a progress bar, and ask for
  no extra confirmation when Android allows it. PCs are found again by their MAC address on any network (also where
  broadcasts are blocked: the subnet is probed address by address).
* New: **performance profiles** Eco / Normal / Performance in the control center (and Settings > Power, the
  `set_profile` action, `[power] profile`). Eco turns off blur, shadows and telemetry, halves animation times and sets
  the system's power mode; it can switch on by itself under a battery level. Your own settings are never overwritten.
* New: **the lid and idle**: closing the lid locks and/or sleeps (separately on battery and on mains, not with an external
  screen, with a delay), idle lock and sleep timers, `lock` action. All in Settings > Power and `[power]`.
* New: the assistant knows Oxide (built-in handbook: actions, config keys, recipes), so it needs fewer steps.
* New: the phone app's **Assistant tab**: talk to the PC's assistant from the phone (answers word by word, confirmations
  on the phone).
* Faster workspace indicator animation in the bar.
* New: **Oxide Remote for Windows** (`oxide-remote-host`): the phone app's stream, control, stats and actions with a
  Windows PC, DXGI capture and a newest-frame-only pipeline.
* New: the phone app's **Remote tab**: a touchpad without a picture (acceleration, long-press drag, two-finger scroll,
  three-finger swipes between workspaces), workspace strip, click buttons and quick actions.
* Fixed: dragging and resizing windows has no delay (no animation while dragging), and tiled windows stay tiled:
  Super+drag swaps, Super+right-drag moves the split (like Hyprland).
* New: unlocking the phone from the PC (Super+Shift+P): Android hides its PIN pad from screen mirrors, so the PIN is asked
  on the PC and typed on the phone (never stored).
* Expressive everywhere: Settings (cards, colored titles, filter chips, Material switch), clipboard, calendar, HUD,
  notifications, overview tiles (rounded), bar modules.
* New: **your phone on the PC** (Super+P): its screen with very little delay, usable while it is locked in your pocket.
* New: Hearth's expressive motion: elastic presses with light and ring, staggered entrances, morphing chips.
* Faster panels: key binds reach the shell directly (no process start), the launcher searches a prepared index and
  loads icons in the background.
* New: **Material Expressive** style for the whole desktop and the phone app (Settings → Theme → Style).
* New: phone app finds a PC again on any network it moves to; encrypted notes work without port forwarding.
* Fixed: sliders in Settings (clean thick track, solid handle, nothing past the handle), the border color bar has rounded ends.
* New: **automatic updates** from the git repository (`oxide-ctl update`), with an "Oxide was updated" card
  after the next login; Settings → Config → Updates.
* New: the phone app reaches the PC **away from home** (UPnP, IPv6, VPN addresses, encrypted notes on ntfy),
  goes **full screen** with pinch zoom, follows the phone's **Material You** colors, updates itself, and wakes a PC
  through another one that is on.
* Fixed: Electron apps that place their own views (like Lodica) kept their default size inside a tiled window.
* New: **overview** (`Super+Tab`): a live map of all workspaces, drag windows between them.
* New: **macro scratchpads**: one key summons or dismisses a group of apps laid out side by side.
* New: **zero-bar mode** with a HUD while `Super` is held.
* New: **context-aware tiling** (windows with errors or calls grow) and **telemetry borders** (build pulse, error
  glow, call wave, CPU warmth).
* New: **config errors never break the session**: the last good config stays, a card shows the line and opens `$EDITOR`.
* New: the assistant is a **docked panel** that takes its own space instead of floating over windows.
* New: **Oxide Remote**: `oxide-remoted` plus an Android app in Rust (live screen, stats, touchpad, keyboard,
  media, notifications, Wake-on-LAN, several PCs). Settings → Phone.
* New: **window options** (`Super+O`): act on the window and remember rules per app, with undo.
* New: the theme can **follow the wallpaper** (default shell: the chosen picture; own shells: whatever the
  background layer shows).
* New: eight bundled **real photographs** as wallpapers (replacing the drawn scenes), cross-fading when changed.
* New: settings redesign (uppercase section labels, inset segmented controls, Lucide icons, palette check marks,
  photo grid), cross-fading theme changes, quick settings with tile switches and percentages.
* New: own shells hide the Bar and Launcher pages; switching to one selects the wallpaper palette.
* New: per-monitor popups and workspace highlight, the monitor under the pointer is the active one.
* New: `oxide-ctl terminal | files | ipc | doctor | rule | default-config`; portable default shortcuts.
* New: `make install` / `DESTDIR`, system-wide data directories, shell memory watchdog.
* Fixed: `Super+1…9` on layouts where the digit row needs Shift; Super shortcuts over open popups; animation
  frames repeating (animations now advance per frame); fullscreen now animates; many flicker/hover fixes.
* Changed: default keyboard layout is detected (was a fixed one); no default monitor entry.
