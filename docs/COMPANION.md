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

Scenes work because the pieces compose: "prepare for gaming, close what I do not need, switch to my gaming workspace, set the sound and start the game" is a list of tool calls (state, open, wait for the window, arrange, volume, profile) that it plans and checks one by one.

### Safety

Looking, moving windows, arranging, settings of the shell, notifications and tasks happen at once (they can be undone). It asks first before closing a window, deleting files for good, overwriting a file that exists, changing compositor settings, running commands that are not read-only, and anything with `sudo`-like power (which it cannot do at all). The permission mode in Settings > Assistant (ask / safe / full) still applies. Each question shows in the bubble with Allow and No.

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
