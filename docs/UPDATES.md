# Updates

Oxide keeps itself up to date from its git repository.

* A few minutes after you log in, and then every six hours, `oxide-ctl update auto` asks the repository whether
  there is a newer version (one small request). If there is, it fetches it into `~/.local/share/oxide/src`, builds it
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

Automatic updates are **off** by default. When you turn them on, Oxide fetches the newest commit of the repository's branch
(`[update] repo` and `branch`), builds it and installs it, with no signature check: turn it on only for a repository you
trust. Writing your own `repo` in the config points it at your fork.

## If something goes wrong

* **Go back to the version before:** every install and update keeps the previous one. Run `oxide-rollback` (from a TTY
  if the session does not start), then log in again.
* **The session crashed:** `oxide-session` starts the compositor again by itself (up to three times in a row) and writes
  the reasons to `~/.cache/oxide/crashes.log`; the compositor's own log, with the panic, is `~/.cache/oxide/oxide.log`.
* **The update itself failed:** `~/.local/state/oxide/update.log`.
* Which copy wins: `make install` and `contrib/install.sh` both put the programs in `~/.local/bin`; the last one you ran is
  the one in use.
