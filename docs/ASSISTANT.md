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
| **Ask every time** | every action except looking (reading state, screenshots, memory) asks first |
| **Ask for risky** (default) | harmless actions run directly; anything that changes or deletes data, uses sudo, installs software, kills processes, uses the network to download-and-run, or is not clearly read-only asks first |
| **Never ask** | everything runs; a warning shows in the settings. Only for people who trust it fully. |

Confirmations show the exact command in the panel with *Allow* and *Deny*.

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
