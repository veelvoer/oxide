# The desktop companion

`Super+Shift+A` puts a small animated character on your desktop. `Super+A` still opens the text chat; both are the same assistant (same memory, same tools, same conversation).

## The character

A pebble of oxidized metal with a pilot-light ember on a stalk and the four Oxide tiles on its chest. It follows your theme and is drawn with plain shapes, so it costs nothing while it is still.

| Mood | What you see |
|---|---|
| idle | breathes, blinks, glances around, looks where you point the pointer or where a new window opened |
| thinking | eyes up and aside, the ember flares, tiles orbit |
| listening | wide eyes, a blue ember with rings spreading from it |
| working | focused squint, the chest tiles run round |
| happy | arched eyes, a smile, a hop and sparks |
| confused | one eye wider, a tilt, a question mark |
| sleeping | closed eyes, dimmed ember, floating z's (after a few idle minutes; wakes when touched) |

Click it to ask something, double-click to pet it, drag it anywhere (it remembers where), right-click for its menu (open the chat, nap, speak answers, suggestions, settings, send it away). It never takes clicks outside its own shape, so the desktop below stays usable.

## What it can do

It acts through tools, not words. The assistant sees a `[desktop]` block with every request (workspace, layout, focused window, every window with its `uid`, screens, load), so "put the editor on the left" needs no explaining.

* Windows: `window` (focus, close, float, tile, fullscreen, maximize, minimize, restore, move to workspace, move, resize, place), `arrange` (grid, columns, rows, main_side, cascade, custom permille rectangles; optionally gathers the windows on a workspace first), `wait_window` (waits for a new window after `open_app` and returns its uid). Every call checks the result and says where the windows really are.
* Desktop: `oxide_config` (all compositor settings), `desktop_file` (bar, launcher, wallpaper, companion), `oxide_dispatch` (workspaces, layouts, profile, overview, lock), `input`/`screenshot` as a last resort.
* Computer: `shell` (Wi-Fi, Bluetooth, services, packages, power), `files` (list, search, read, write, move, copy, trash, delete), `open_app`, `volume`, `brightness`, `media`, `clipboard`, `system_info`, `notify`, `reminder`, `tasks`, `fetch_url`, web search.
* Memory: `remember`/`forget`, plus what it learned from its own mistakes.
* Drawing: `show` puts panels next to the character: a live `dashboard` (processor, graphics, memory, temperature, storage, network, battery and the busiest programs), a `chart` (line or bar), your `tasks` (tap to tick), a `menu` of choices, `text`, a `diagram` of nodes and arrows, a `timer`. Panels can be dragged and closed; the assistant updates one by giving it the same id.
* Body: `companion` sets its mood, shows a few words in a bubble (and speaks them when voice is on) or moves it to a corner or to the focused window.
* Drawing: `draw` gives it a pen. It walks to a board (or draws straight on the screen, `on: "screen"`) and draws by hand while it
  explains: text, lines, arrows, waves, circles, boxes, dots, curves and any SVG path, in steps of words and shapes. See below.

Scenes work because the pieces compose: "prepare for gaming, close what I do not need, switch to my gaming workspace, set the sound and start the game" is a list of tool calls (state, open, wait for the window, arrange, volume, profile) that it plans and checks one by one.

### Safety

Looking, moving windows, arranging, settings of the shell, notifications and tasks happen at once (they can be undone). It asks first before closing a window, deleting files for good, overwriting a file that exists, changing compositor settings, running commands that are not read-only, and anything with `sudo`-like power (which it cannot do at all). The permission mode in Settings > Assistant (ask / safe / full) still applies; in the default *safe* mode the table in
[ASSISTANT.md](ASSISTANT.md) is what runs without asking, and everything else asks. Each question shows in the bubble with Allow and No.

## The drawing board

Ask it to explain something ("how does a quantum computer work?") or to draw something ("draw a cat", "circle the button I need").

* Every step is a sentence or two and the shapes that belong to it. The words stand under the drawing, and it says them when voice is on.
* The buttons: back, pause, next, show this step again, read aloud, **Ask**. A question stops the lesson; the answer is drawn after the
  step you were at, and then the lesson goes on where it was. The arrow in the top corner saves the page as a picture in `Pictures`.
* The board can be moved by its top. The windows around it stay usable.
* From a script: `oxide-ctl ipc companion draw '{"title": "Hi", "steps": [{"say": "A house.", "draw": [{"kind": "box", "x": 400, "y": 300, "w": 200, "h": 160}, {"kind": "path", "d": "M380 300 L500 200 L620 300"}]}]}'`
  and `oxide-ctl ipc companion board next|back|pause|again|close`. The page is 1000 x 600.
* The code: `Sketch.qml` (the board, the lesson), `Pen.js` (shapes to strokes), `PenFont.js` (letters as pen strokes),
  `crates/oxide-ai/src/draw.rs` (the tool).

## Voice

Speech runs on tools already on your computer; nothing is sent anywhere by Oxide for it.

* Listening: `pw-record` (or `parecord`, `arecord`) records until you stop talking, then `whisper-cli` (whisper.cpp with a ggml model in `~/.local/share/whisper`), `whisper` or `vosk-transcriber` turns it into text. Or set `stt_command` (with `{wav}`) in `~/.config/oxide/companion.json`.
* Speaking: `piper` (with `piper_model`), `espeak-ng`, `spd-say` or `espeak`, or `tts_command` (with `{text}`); `voice_lang` picks the language.
* Settings > Assistant > Companion > Voice shows what was found. Without a speech-to-text tool the microphone button tells you what to install instead of pretending.

Answers are spoken when you spoke the request ("Speak its answers" in Settings; "Also when you typed" for everything).

## Speaking up

Off by a switch, never in full screen, at most one note every three minutes, each kind quiet for half an hour after it spoke ("Not now" silences it for two hours):

* a program crashed (from `coredumpctl`), with "Why?" that has the assistant read the journal;
* a program uses most of the processor for half a minute;
* memory over 93 %, disk over 95 %, battery at 15 % and not charging;
* (off by default) windows lying on top of each other, with "Tidy up".

## Files

`~/.config/oxide/companion.json` (Settings writes it; part of presets): `autostart`, `proactiveEnabled`, `proactive {crashes, resources, battery, layout}`, `voiceReplies`, `voiceAlways`, `sleepMinutes`, `size`, `stt_command`, `tts_command`, `piper_model`, `voice_lang`, `homeX`/`homeY`. The to-do list is `ai-tasks.json` next to it.

`oxide-ctl ipc companion toggle|summon|hide|say <text>|ask <text>|listen|mood <name>` drives it from scripts; `oxide-ai --tool <name> '<json>'` runs any tool by hand; `oxide-ai --metrics [seconds]` prints the numbers the dashboard shows; `oxide-ai --voice-check` says what voice has.

## Avatars

The assistant can draw itself a new look and wear it instead of the robot: ask it ("draw yourself as a cat"). It uses its
`avatar` tool: `create` (a name and the text of an SVG, optionally a different drawing for the moods thinking, listening,
working, happy, confused and sleeping), `use`, `list` and `delete`. The drawings are kept in `~/.config/oxide/avatars/`, the one
in use is `avatar` in `companion.json`, and Settings > Assistant > Companion > Look switches between them and the original robot.
An avatar is one still picture that gets all the movement (hops, squash and stretch, tilt, breathing, being dragged and
thrown). The SVG may hold shapes and gradients only: scripts and links to anything outside the file are refused.

## How the tricks move

A gesture is a list of timed poses; the springs of the body do the moving. On top of that every performance varies a little in
pace and size, hands swing in arcs and overshoot, the eyes look where the body is going before it goes there, the face lags a
little behind the shell, the body stretches while it rises and squashes when it lands (with a puff of dust after a hard
landing), and a big move is often accompanied by a blink. Flips and spins last as long as the jump they are part of.

### Avatars with parts

`create` also takes `parts`: `{name: {svg, role, pivot: [x, y], loop: {prop, from, to, ms}, behind}}`. Each part's svg is the same 128 x 128 canvas with only that piece drawn (the main svg leaves it out). `role` ties the part to the body's own animation: `armL` / `armR` follow the hands (swing, wave, point, clap), `eyes` look and blink, `mouth` opens while it talks, `head` leans and lags, `tail` / `ear` / `antenna` swing with the movement. `loop` (`prop` is rotation, x, y or scale) makes a part move by itself all the time; `pivot` is the point it turns about. Draw order: parts marked `behind` first, then the main picture, then the others.

### Avatars from a photo

`avatar` with `op=photo`, `name` and `path` (or Settings > Assistant > Avatars, or drop a picture on the Settings window) makes an avatar from a photo: `shape` circle, rounded or square, `anim` none, gentle (breathing, swaying) or alive (also blinking and a mouth that moves while it talks), and `eyes` / `mouth` as `[x, y, w, h]` fractions of the picture for where they are (the defaults suit a portrait; adjust them in Settings). The photo is copied into `~/.config/oxide/avatars/`.
