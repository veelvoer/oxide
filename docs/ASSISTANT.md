# Assistant

`Super+A` opens a chat panel with an AI assistant (it is named "Jef" by default; change that in *Settings →
Assistant*). It can use the computer for you, but you decide how much it may do on its own.

## Set up

1. Get an API key at the Anthropic console (*Settings → Assistant → Open console*).
2. Paste it in *Settings → Assistant → API key* (the **Paste** button reads your clipboard).
3. Pick a model (Haiku is the fast, cheap default) and a permission level.

The key is stored in `~/.config/oxide/ai.toml` with owner-only permissions and never leaves your machine except
in requests to the API.

## What it can do

Run commands, read and change Oxide settings, control windows and workspaces, open apps, adjust volume and
brightness, control media, read and set the clipboard, take screenshots, use the mouse and keyboard, fetch web
pages and search the web, set reminders, and remember things you tell it (`~/.config/oxide/ai-memory.json`; the chat is `ai-chat.json`).
The chat and its memory persist between sessions; the trash button in the panel clears the chat.

## It knows Oxide

The assistant carries a built-in handbook of the desktop (actions, config sections and keys, power profiles, `oxide-ctl`,
recipes such as "save battery" or "lock when I close the lid"), so it goes straight to the right tool.

## From your phone

The Oxide Remote app has an Assistant tab: type what the PC should do. The PC's assistant works on the PC; answers
appear word by word, and a confirmation (Permissions below) is asked on the phone. Not on Windows hosts.

## Permissions

| Level | Behavior |
|---|---|
| **Ask every time** (`ask`) | every action asks first, except looking at the desktop (window list, system info, waiting, the companion, panels, the to-do list). Screenshots, memory changes and avatars ask too. |
| **Safe** (`safe`, default) | asks before it reads files, runs commands or opens anything; only the actions in the table below run directly |
| **Never ask** (`full`) | everything runs; a warning shows in the settings. Changing Oxide itself (`extend_oxide`) and forgetting more than one stored fact still ask. |

What runs without asking in **safe** mode:

| Tool | Runs directly | Asks |
|---|---|---|
| desktop state, system info, wait, wait for a window, volume, brightness, media, reminder, notification, companion, panels, to-do list, arrange, remember | always | never |
| `window` | everything else | close |
| `avatar` | create, use, list, rename, delete | photo (reads a file) |
| `oxide_config`, `desktop_file` | get | patch |
| `mod` | list | everything else |
| `clipboard` | setting it | reading it |
| `oxide_dispatch` | workspace, focus and move (window, monitor, special), layout, `toggle_*`, overview, lock, `set_profile` | exec, close, quit, send_key, reload and anything else |
| `open_app` | a program in `/usr/bin` or `/bin`, or a `.desktop` id from `/usr/share/applications` or the flatpak export folders | files, folders, URLs, other paths, ids from `~/.local/share/applications` (also one that shadows a system app) |
| `files` | list/search inside your home (hidden folders are skipped); read inside Documents, Downloads, Desktop, Pictures, Music, Videos; write a *new* file there; mkdir there | anything in a hidden folder or outside those; overwriting, appending, move, copy, trash, delete |
| `shell` | one of the read-only commands below, optionally piped into `grep [-i -v -c -E -F] PATTERN`, `head -n N`, `tail -n N`, `wc -l\|-w` | everything else, including any shell syntax (`&`, `;`, backticks, `>`, `<`, `$`, quotes, `\`, `*`, `?`, brackets, braces, `~`, parentheses, `!`, `#`) or a new line |
| `fetch_url`, `screenshot`, `input`, `forget`, `extend_oxide` build/apply | never | always |

Read-only commands: `uptime`, `date`, `whoami`, `id`, `groups`, `locale`, `lscpu`, `lsblk`, `lspci`, `lsusb`, `sensors`,
`hostnamectl`, `free [-h]`, `df [-h]`, `uname [-a|-r]`, `ip [-br|-4|-6] addr|route|link`, `nmcli general status`,
`nmcli device status`, `nmcli device wifi list`, `nmcli connection show`, `bluetoothctl show|devices|info MAC`,
`wpctl status|get-volume X|inspect N`, `pactl info|get-default-sink|list short [sinks|sources]`,
`brightnessctl -m|get|info`, `playerctl status|metadata|-l`, `powerprofilesctl get|list`, `upower -e|-d`,
`loginctl show-session`, `systemctl [--user] status|is-active|is-enabled UNIT`, `systemctl [--user] list-units|list-unit-files`,
`oxide-ctl state|get-config`, `xdg-mime query default MIME`, `which NAME`, `ps aux`, `ps -eo FIELDS`. Reading files goes
through the `files` tool, so `cat`, `ls`, `grep FILE`, `rg`, `sort`, `jq`, `env` and friends ask.

Confirmations show the whole action in the panel with *Allow* and *Deny*: the full command, the path and the first
300 characters of what is written, the full URL or app, and for a change to Oxide the `git diff --stat` of the source.
A question nobody answers within 2 minutes counts as *Deny*.

Always, in every mode:

- `fetch_url` does not reach this computer, the local network, link-local (169.254/16, fe80::/10), CGNAT (100.64/10) or
  unique-local IPv6 addresses (checked after DNS, on every redirect) unless you approved that exact URL in the dialog.
- Web pages, the clipboard and window titles reach the model marked `[untrusted ...] ... [/untrusted]`, and nothing is
  learned for the memory from a request that used the web, the clipboard or a screenshot.
- Commands and apps the assistant starts do not get your API key or other `*_API_KEY` / `*TOKEN*` variables.
- The memory, the lessons and the chat history are files only you can read (0600).
- `extend_oxide apply` installs only the exact change that was built: the build records a sha256 of HEAD plus
  `git diff HEAD` in `~/.local/state/oxide/proposals/`, and apply refuses when the source changed since.

## Connection problems

Busy or failing API answers (429, 500, 502, 503, 504, 529) are retried up to 4 times after 2, 4, 8 and 16 seconds (or
what the API's `retry-after` asks); the panel shows *retrying*, *rate limited* or *no connection* under the name while
it waits. A reply that breaks off is reported as "Connection lost: the reply is incomplete" and the steps that finished
stay in the conversation, so "continue" picks up from there. A connection without data for a minute is given up, and
*Stop* ends a request at once. If the `oxide-ai` program stops, the panel says so and restarts it (2, 4, 8, 16 s); after
five failures it says the program is missing, and sending a message tries again.

## Use it in your own shell

The assistant is two files, `AIClient.qml` (talks to the `oxide-ai` process) and `AIPanel.qml` (a ready chat UI).
Copy them into your Quickshell config, add `AIClient { id: ai }` and `AIPanel { ai: ai; shown: open }`, and call
`ai.send("turn the volume down")` from anywhere. *Settings → Assistant → Use it in your own Quickshell* has the
snippet with a copy button.

## Privacy

Only what you type, tool results the assistant asks for, and screenshots it takes itself are sent. Nothing is
sent until you send a message.


## It stays when the shell reloads

The panel and the companion run as their own Quickshell (`assistant.qml` in the shell folder) with file watching off, so when you ask it to change your Quickshell or the Oxide shell and the shell reloads, the assistant and the conversation stay on screen. `oxide-ctl ipc ai toggle|open|ask <text>` and `oxide-ctl ipc companion ...` talk to it; it is started with the session and by the first key press if needed.


## It gets to know you (and stays small)

The assistant keeps three things: a **profile card** (who you are, at most 700 characters), **how you like it to behave** (250 characters) and a **personality** (humor, directness, warmth and length, each 0 to 5, moving one step at a time, at most every 8 requests, from how you talk to it), in `~/.config/oxide/ai-profile.json`; and **facts** (up to 150 short sentences, `ai-memory.json`) and **tips** (`ai-lessons.json`). Only the profile goes into every request, a block of a few hundred characters. The facts and tips are not sent: the ones that share words with your request (6 facts, 3 tips) ride along as one line, found on your computer without any model. After a request one small Haiku call may learn from it (only related facts go in), and every dozen new facts or a week another one merges and prunes the facts and rewrites the card. "Learn about me" in Settings > Assistant switches learning off; "What it knows about you" shows everything and can forget it.
