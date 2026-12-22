# Presets and GitHub

**Settings > Presets** saves your whole setup under a name and brings it back later.

* A preset holds every settings file Oxide has: `oxide.toml` (windows, animations, input, keys, theme, power...), the bar,
  the launcher, the wallpaper, the look of Settings and the assistant's settings. **The assistant's API key is never in a
  preset** (and never sent anywhere): it is blanked in the copy, and when a preset is used the key of this computer stays.
  Phone pairing keys and the assistant's chat history are not part of it either.
* *Use* makes the setup what the preset holds. What was there before is kept as **Before &lt;date and time&gt;** (the last
  five are kept): press *Undo* on one to go back.
* *Replace with now* updates a preset with the setup of the moment. Presets are files in `~/.config/oxide/presets/`.
* From a terminal: `oxide-ctl preset list | save <name> | show <name> | use <name> [--yes | --safe] | delete <name>`.

## What a preset may run: the check before it is used

A preset can do more than change looks: run commands at login (`exec_once`), bind keys to commands, start programs from a
scratchpad, set environment variables (`BASH_ENV`, `LD_PRELOAD` or `PATH` can make every program run other code), use a
shell or config files from a folder, and change the assistant's server, permission, `allow_*` switches or instructions.

Before a preset is used, Oxide compares it with this computer and lists only what is **new or changed** among those. If the
list is not empty, Settings shows every command in full (*Runs at login*, *Keys that run commands*, *Environment*, *The
assistant will send your key to &lt;host&gt;*, *Shell from folder*) with **Apply everything**, **Apply without these** (the rest
of the preset, with this computer's values for those items) and **Cancel**. `oxide-ctl preset use` prints the same list and
applies only with `--yes` or after you answer `y`; `--safe` applies without these items; `oxide-ctl preset show` only shows.

Presets saved here (and the automatic *Before ...* copies) are trusted: their hash is in `presets/.trusted.json`, which is
never synced, so using them again does not ask. A preset dropped into the folder, a changed one, and everything from GitHub
(marked *from GitHub, not reviewed*) are checked.

Always, whatever you approve:

* this computer's `[update]` settings are kept (a preset never decides what gets built and installed here);
* the API key is only written into `ai.toml` when its server (`base_url`) is the one of this computer; for another server
  the key is left blank (note: `ANTHROPIC_API_KEY` from the environment would still be used by the assistant);
* `ai.toml` is written readable by you only (0600);
* invalid values are dropped: an accent that is not `#rrggbb`, a terminal font or cursor with control characters, bar
  modules whose id is not `a-z 0-9 -`, a web search address that is not http(s), an assistant server that is not https.

## GitHub

Sign in to keep your presets and your current setup on your own GitHub account, to use on another computer. They live in a
**private gist** called "Oxide configuration" (only `gist` permission is asked). *Save to GitHub* uploads, *Get from GitHub*
adds your presets here (and, if you choose, the setup itself). The setup from GitHub is kept as the preset **Setup from
GitHub**; it is applied at once only if it runs nothing new, otherwise review it in the list and press *Use*.

Two ways to sign in:

* **GitHub CLI**: when `gh` is installed and signed in, *Use the GitHub CLI* takes its sign-in.
* **Device flow** (for everybody): once, register an OAuth app on GitHub (Settings > Developer settings > OAuth Apps > New
  OAuth App, tick **Enable Device Flow**), paste its *client id* in Settings > Presets and press *Sign in*: GitHub shows a
  short code to type at github.com/login/device. The token is kept in `~/.config/oxide/github.json` (only readable by you);
  *Sign out* forgets it.

Needs `curl`. Settings changed by something else while Settings is open (the control center's performance profile, the
assistant, a preset) are merged with yours, not overwritten.
