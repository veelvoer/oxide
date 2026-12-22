# Updates

Oxide keeps itself up to date from its git repository.

* Half a minute after you log in, and then every six hours, `oxide-ctl update auto` asks the repository whether
  there is a newer **release** (one small request): by default (`tagged_only = true`) that is the newest `v1.2.3` tag, not
  whatever the branch holds. Only a version that comes after the installed one is offered; if the remote one is older
  (for example you installed a branch build after the last tag) it says "the remote version is older than yours,
  nothing to do". If there is a newer one, it fetches it into `~/.local/share/oxide/src`, builds it
  at the lowest CPU and disk priority and installs it like `contrib/install.sh` does. The build takes a few minutes
  and needs Rust (`cargo`) and `git`, the same as installing from source.
* The running session is not touched. The next time you log in, a card shows **Oxide was updated** with what
  changed; **Got it** hides it for good.
* *Settings → Config → Updates* shows the installed version and when it last looked, has **Check now** /
  **Update now**, and the **Update automatically** switch (`[update] auto`).
* A build from a copy with local changes, or from a commit that is not in the repository's history, is never
  replaced: it is marked as such in the settings and left alone.

From a terminal:

```sh
oxide-ctl update            # fetch, build and install now
oxide-ctl update check      # only look
oxide-ctl update status     # installed and newest version, last check, last error (JSON)
```

The log of the last build is `~/.local/state/oxide/update.log`; build files are kept in `~/.cache/oxide/build`
(delete it any time to free space).

The phone app updates itself from the GitHub releases: *Settings → Updates → Update* in the app.

## Automatic updates: what to know

Automatic updates are **off** by default. When you turn them on, Oxide fetches the newest release tag of the repository
(`[update] repo`; with `tagged_only = false` the head of `branch` instead), builds it and installs it. Writing your own
`repo` in the config points it at your fork. A preset or a synced setup never changes `[update]`: only you do.

* `repo` must be an `https://`, `ssh://` or `git@host:path` address and `branch` a plain branch name; anything else (a
  local path, `ext::`, a value starting with `-`) is refused. git runs with only the https and ssh transports allowed,
  no password prompts, and stops a transfer that stays under 1 KB/s for a minute (each git call also has an overall
  time limit).
* **Signed releases.** Without a key, signatures are not checked (the updater logs a one-line notice). Set
  `signing_key` to the full fingerprint (40 hex digits) of the key the releases are signed with, and import that key
  into your GnuPG keyring (`gpg --import`): a tag is then only installed when `git verify-tag` reports a valid signature by
  exactly that key, and the commit built is the one that verified tag points at. `verify_signatures = true` without a key
  accepts any key in your keyring.

```toml
[update]
auto = true
repo = "https://github.com/veelvoer/oxide"
tagged_only = true
signing_key = "0123456789ABCDEF0123456789ABCDEF01234567"   # example; use the real release key
```

Failures are told in plain words with what to do: offline or a very slow network (try again later), a full disk (free
space, for example `~/.cache/oxide/build`), a repository that moved or went private (check `repo`). Only one update runs
at a time (a lock that ends with the process, so a crashed update never blocks the next one).

## If something goes wrong

* **Go back to the version before:** every install and update keeps the previous one (programs, the bundled shell, the
  `Oxide` QML module and its version stamp). Run `oxide-rollback` (from a TTY if the session does not start), then log in
  again.
* **The session crashed:** `oxide-session` starts the compositor again by itself (up to three times in a row) and writes
  the reasons to `~/.cache/oxide/crashes.log`; the compositor's own log, with the panic, is `~/.cache/oxide/oxide.log`.
* **The update itself failed:** `~/.local/state/oxide/update.log`.
* Which copy wins: `make install` and `contrib/install.sh` both put the programs in `~/.local/bin`; the last one you ran is
  the one in use.
