//! `oxide-ctl update`: keep Oxide up to date from its git repository.
//!
//! A private clone lives in `~/.local/share/oxide/src`; a new version is built there at low priority and
//! installed with `contrib/install.sh`. What changed is written to `~/.local/state/oxide/whats-new.json`, which
//! the compositor shows once at the next login. A build that is not part of the repository's history (local work)
//! is never replaced.
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};

fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
        .join("oxide")
}

fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/state"))
        .join("oxide")
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The commit the installed binaries were built from (written by install.sh), if known.
pub fn installed() -> Option<String> {
    let v = std::fs::read_to_string(data_dir().join("version")).ok()?;
    let v = v.trim();
    let hash = v.strip_suffix("-dirty").unwrap_or(v);
    (hash.len() >= 7 && hash.chars().all(|c| c.is_ascii_hexdigit())).then(|| v.to_string())
}

fn cargo() -> Option<PathBuf> {
    let home_dir = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cargo"));
    let local = home_dir.join("bin/cargo");
    if local.exists() {
        return Some(local);
    }
    std::env::var_os("PATH")?.to_str()?.split(':').map(|d| PathBuf::from(d).join("cargo")).find(|p| p.exists())
}

/// How long one git call may take before it is stopped (a clone of the whole history gets longer).
const GIT_TIMEOUT: Duration = Duration::from_secs(300);
const CLONE_TIMEOUT: Duration = Duration::from_secs(1200);

/// Run git safely: only https and ssh transports, no prompts, a stalled transfer (under 1 KB/s for a minute) is
/// stopped, and the whole call ends after `timeout`. Returns (stdout, stderr).
fn git_full(dir: Option<&PathBuf>, args: &[&str], timeout: Duration) -> Result<(String, String), String> {
    use std::io::Read;
    let mut c = Command::new("git");
    c.args(["-c", "protocol.allow=never", "-c", "protocol.https.allow=always", "-c", "protocol.ssh.allow=always"]);
    if let Some(d) = dir {
        c.arg("-C").arg(d);
    }
    let mut child = c
        .args(args)
        .env("GIT_HTTP_LOW_SPEED_LIMIT", "1000")
        .env("GIT_HTTP_LOW_SPEED_TIME", "60")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=30")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "git is not installed. Install git and try again.".to_string() } else { format!("git: {e}") })?;
    let read = |mut r: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut b = vec![];
            let _ = r.read_to_end(&mut b);
            String::from_utf8_lossy(&b).trim().to_string()
        })
    };
    let out = read(Box::new(child.stdout.take().expect("stdout")));
    let err = read(Box::new(child.stderr.take().expect("stderr")));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("git took longer than {} s and was stopped. The network may be very slow or down; try again later.", timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("git: {e}")),
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        Ok((out, err))
    } else {
        Err(plain_error(&err))
    }
}

fn git(dir: Option<&PathBuf>, args: &[&str]) -> Result<String, String> {
    git_full(dir, args, GIT_TIMEOUT).map(|(o, _)| o)
}

/// git's error in plain words, with what to do about it.
fn plain_error(stderr: &str) -> String {
    let last = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("git failed").trim().to_string();
    let l = stderr.to_lowercase();
    if l.contains("could not resolve host") || l.contains("network is unreachable") || l.contains("failed to connect") || l.contains("connection timed out") || l.contains("operation too slow") || l.contains("temporary failure in name resolution") {
        format!("cannot reach the update server: this computer seems to be offline (or the network is too slow). Check the connection and try again. ({last})")
    } else if l.contains("no space left on device") {
        format!("the disk is full. Free some space (for example empty ~/.cache/oxide/build) and try again. ({last})")
    } else if l.contains("repository not found") || l.contains("not found") && l.contains("repository") || l.contains("does not appear to be a git repository") || l.contains("returned error: 404") || l.contains("moved permanently") {
        format!("the repository was not found: it may have moved or been made private. Check update.repo in Settings > About (or oxide.toml). ({last})")
    } else if l.contains("couldn't find remote ref") {
        format!("the branch does not exist in the repository. Check update.branch. ({last})")
    } else if l.contains("authentication failed") || l.contains("permission denied") || l.contains("could not read username") {
        format!("the repository asks for a sign-in; Oxide only updates from a public repository or with an ssh key that needs no passphrase prompt. ({last})")
    } else {
        last
    }
}

/// The update settings, refused when the repository or branch could be read by git as something else.
fn settings() -> Result<oxide_config::UpdateCfg, String> {
    let cfg = oxide_config::Config::load().map_err(|e| format!("oxide.toml cannot be read ({}); fix it first", e.short()))?.update;
    if !oxide_config::UpdateCfg::repo_ok(&cfg.repo) {
        return Err(format!("update.repo {:?} is not an https://, ssh:// or git@host:path address; not updating", cfg.repo));
    }
    if !oxide_config::UpdateCfg::branch_ok(&cfg.branch) {
        return Err(format!("update.branch {:?} is not a valid branch name; not updating", cfg.branch));
    }
    Ok(cfg)
}

fn is_commit(h: &str) -> bool {
    (h.len() == 40 || h.len() == 64) && h.bytes().all(|b| b.is_ascii_hexdigit())
}

fn status_path() -> PathBuf {
    state_dir().join("update.json")
}

fn read_status() -> Value {
    std::fs::read_to_string(status_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}))
}

fn write_json(path: PathBuf, v: &Value) {
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&state_dir()));
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, serde_json::to_string_pretty(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(tmp, path);
    }
}

fn set_status(f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
    let mut s = read_status();
    if !s.is_object() {
        s = json!({});
    }
    f(s.as_object_mut().unwrap());
    write_json(status_path(), &s);
}

/// The newest commit on the configured branch, asked from the remote without downloading anything.
fn latest(repo: &str, branch: &str) -> Result<String, String> {
    let out = git(None, &["ls-remote", "--", repo, &format!("refs/heads/{branch}")])?;
    out.split_whitespace().next().filter(|h| is_commit(h)).map(str::to_string).ok_or_else(|| format!("branch {branch} not found in the repository; check update.branch"))
}

/// The newest release tag (`v1.2.3`) of the repository and the commit it points at, asked from the remote.
fn latest_tag(repo: &str) -> Result<(String, String), String> {
    let out = git(None, &["ls-remote", "--tags", "--", repo, "refs/tags/v*"])?;
    let mut best: Option<(Vec<u64>, String, String)> = None;
    let mut peeled: std::collections::HashMap<String, String> = Default::default();
    let mut direct: Vec<(String, String)> = vec![];
    for line in out.lines() {
        let mut it = line.split_whitespace();
        let (Some(hash), Some(name)) = (it.next(), it.next()) else { continue };
        let Some(tag) = name.strip_prefix("refs/tags/") else { continue };
        // only names that are safe to hand to git again, and real commit ids
        if !is_commit(hash) || !oxide_config::UpdateCfg::branch_ok(tag.strip_suffix("^{}").unwrap_or(tag)) {
            continue;
        }
        // an annotated tag lists the tag object and, with ^{}, the commit it points at
        match tag.strip_suffix("^{}") {
            Some(t) => {
                peeled.insert(t.to_string(), hash.to_string());
            }
            None => direct.push((tag.to_string(), hash.to_string())),
        }
    }
    for (tag, hash) in direct {
        let ver: Vec<u64> = tag.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect();
        let commit = peeled.get(&tag).cloned().unwrap_or(hash);
        if best.as_ref().is_none_or(|b| ver > b.0) {
            best = Some((ver, tag, commit));
        }
    }
    best.map(|(_, t, c)| (t, c)).ok_or_else(|| "no release tag (v1.2.3) found in the repository".to_string())
}

/// The commit an update would install: the newest tagged release (default), or the head of the branch.
fn target_commit(cfg: &oxide_config::UpdateCfg) -> Result<String, String> {
    if cfg.tagged_only {
        latest_tag(&cfg.repo).map(|(_, c)| c)
    } else {
        latest(&cfg.repo, &cfg.branch)
    }
}

/// Ok(Some(commit)) when a newer version exists.
pub fn check() -> Result<Option<String>, String> {
    let cfg = settings()?;
    let head = target_commit(&cfg)?;
    let have = installed();
    set_status(|s| {
        s.insert("checked".into(), json!(now()));
        s.insert("latest".into(), json!(head));
        s.insert("installed".into(), json!(have));
        s.remove("error");
    });
    // a build with local changes is never replaced, so there is nothing to offer for it
    if have.as_deref().is_some_and(|h| h.ends_with("-dirty")) {
        return Ok(None);
    }
    if have.as_deref() == Some(head.as_str()) {
        return Ok(None);
    }
    // only a newer version is offered: when the clone knows both commits, the installed one must come before it
    if let Some(h) = &have {
        let src = data_dir().join("src");
        if src.join(".git").exists() && known(&src, h) && known(&src, &head) && !is_ancestor(&src, h, &head) {
            set_status(|s| {
                s.insert("note".into(), json!(OLDER));
            });
            return Ok(None);
        }
    }
    Ok(Some(head))
}

const OLDER: &str = "the remote version is older than yours (or not after it), nothing to do";

fn known(src: &PathBuf, commit: &str) -> bool {
    git(Some(src), &["cat-file", "-e", "--end-of-options", &format!("{commit}^{{commit}}")]).is_ok()
}

fn is_ancestor(src: &PathBuf, old: &str, new: &str) -> bool {
    git(Some(src), &["merge-base", "--is-ancestor", "--", old, new]).is_ok()
}

/// Single run at a time: an flock on a file in the user's runtime folder. The kernel lets go of it when the process
/// ends, however it ends, so a crashed update never blocks the next one.
struct Lock(#[allow(dead_code)] std::fs::File);

fn lock_dir() -> PathBuf {
    // the runtime dir belongs to this user (mode 0700); without it the lock sits in a private folder of its own, never in a shared /tmp
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| {
        let d = std::env::temp_dir().join(format!("oxide-{}", std::env::var("USER").unwrap_or_default()));
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::set_permissions(&d, std::os::unix::fs::PermissionsExt::from_mode(0o700));
        d
    })
}

impl Lock {
    fn take() -> Option<Lock> {
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock_dir().join("oxide-update.lock")).ok()?;
        if f.try_lock().is_err() {
            return None;
        }
        Some(Lock(f))
    }
}

/// A `"running": true` left by an update that was killed: nobody holds the lock, so it is not running.
fn clear_stale_running() {
    if read_status()["running"] == json!(true) {
        if let Some(_l) = Lock::take() {
            set_status(|s| {
                s.insert("running".into(), json!(false));
            });
        }
    }
}

/// How an update ended.
pub enum Outcome {
    Updated(String),
    UpToDate,
    /// the remote version is older than (or beside) the installed one
    Older,
}

/// Fetch, build and install the newest version. Returns the installed commit.
/// Check that `tag` carries a valid signature by exactly the key `fpr` (its primary key or the subkey that signed).
fn verify_tag_by(src: &PathBuf, tag: &str, fpr: &str) -> Result<(), String> {
    if fpr.is_empty() {
        return Err("update.signing_key is not a full key fingerprint (40 hex digits); not updating".into());
    }
    let (_, status) = git_full(Some(src), &["-c", "gpg.program=gpg", "verify-tag", "--raw", "--", tag], GIT_TIMEOUT)
        .map_err(|e| format!("the release tag {tag} has no valid signature: {e}"))?;
    let signed_by = status.lines().filter_map(|l| l.strip_prefix("[GNUPG:] VALIDSIG ")).any(|rest| {
        let f: Vec<&str> = rest.split_whitespace().collect();
        // field 1: the fingerprint of the key that signed; field 10: its primary key
        let ok = [f.first(), f.get(9)].into_iter().flatten().any(|k| k.eq_ignore_ascii_case(fpr));
        ok
    });
    if signed_by {
        Ok(())
    } else {
        Err(format!("the release tag {tag} is not signed by the key in update.signing_key ({fpr}); not updating"))
    }
}

/// Fetch, build and install the newest version.
pub fn run() -> Result<Outcome, String> {
    let Some(_lock) = Lock::take() else { return Err("an update is already running".into()) };
    let cfg = settings()?;
    let src = data_dir().join("src");
    if !src.join(".git").exists() {
        let _ = std::fs::create_dir_all(data_dir());
        let dest = src.to_str().ok_or("the data folder has a name git cannot use")?;
        git_full(None, &["clone", "--quiet", "--branch", &cfg.branch, "--", &cfg.repo, dest], CLONE_TIMEOUT)?;
    } else {
        git(Some(&src), &["remote", "set-url", "--", "origin", &cfg.repo])?;
        git_full(Some(&src), &["fetch", "--quiet", "--", "origin", &cfg.branch], CLONE_TIMEOUT)?;
    }
    let fpr = cfg.signing_fpr();
    let head = if cfg.tagged_only {
        // the newest release tag, fetched with its history; the commit built is the one the (verified) tag points at
        let (tag, _) = latest_tag(&cfg.repo)?;
        git_full(Some(&src), &["fetch", "--quiet", "--force", "--", "origin", &format!("+refs/tags/{tag}:refs/tags/{tag}")], CLONE_TIMEOUT)?;
        match &fpr {
            Some(k) => verify_tag_by(&src, &tag, k)?,
            None if cfg.verify_signatures => {
                git(Some(&src), &["verify-tag", "--", &tag]).map_err(|e| format!("the release tag {tag} has no valid signature: {e}"))?;
            }
            None => eprintln!("update: release signatures are not checked (set update.signing_key to the release key's fingerprint)"),
        }
        let c = git(Some(&src), &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("refs/tags/{tag}^{{commit}}")])?;
        if !is_commit(&c) {
            return Err(format!("the release tag {tag} does not point at a commit"));
        }
        c
    } else {
        if cfg.verify_signatures || fpr.is_some() {
            return Err("verify_signatures and signing_key need tagged_only (signatures are checked on release tags)".into());
        }
        git(Some(&src), &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("refs/remotes/origin/{}^{{commit}}", cfg.branch)])?
    };
    let have = installed();
    if have.as_deref() == Some(head.as_str()) {
        set_status(|s| {
            s.insert("checked".into(), json!(now()));
            s.insert("latest".into(), json!(head));
        });
        return Ok(Outcome::UpToDate);
    }
    // never replace a build that is not part of this history (local work, another fork)
    if have.as_deref().is_some_and(|h| h.ends_with("-dirty")) {
        return Err("the installed build has local changes; not replacing it".into());
    }
    if let Some(h) = &have {
        if !is_ancestor(&src, h, &head) {
            // the remote one is older than what is installed (a tag before your branch build): nothing to do
            if known(&src, h) && is_ancestor(&src, &head, h) {
                set_status(|s| {
                    s.insert("checked".into(), json!(now()));
                    s.insert("note".into(), json!(OLDER));
                });
                return Ok(Outcome::Older);
            }
            return Err("the installed build is not from this repository (local changes?); not replacing it".into());
        }
    }
    git(Some(&src), &["reset", "--quiet", "--hard", "--end-of-options", &head])?;
    set_status(|s| {
        s.insert("running".into(), json!(true));
        s.insert("started".into(), json!(now()));
    });
    let cargo = cargo().ok_or("cargo is not installed")?;
    let log_path = state_dir().join("update.log");
    let _ = std::fs::create_dir_all(state_dir());
    let log = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
    let target_dir = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cache")).join("oxide/build");
    let mut path = cargo.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    if let Ok(p) = std::env::var("PATH") {
        path = format!("{path}:{p}");
    }
    // the build takes a while: lowest CPU and disk priority so the desktop stays smooth
    let ok = Command::new("nice")
        .args(["-n", "19", "ionice", "-c", "3", "bash", "contrib/install.sh"])
        .current_dir(&src)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("PATH", &path)
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    set_status(|s| {
        s.insert("running".into(), json!(false));
    });
    if !ok {
        let tail = std::fs::read_to_string(&log_path).unwrap_or_default().to_lowercase();
        if tail.contains("no space left on device") {
            return Err(format!("the disk is full, the build stopped. Free some space (for example delete {}) and try again.", target_dir.display()));
        }
        return Err(format!("the build failed; the old version is still installed. See {}", log_path.display()));
    }
    // install.sh writes the version stamp itself after its backup; this one covers an older install.sh
    std::fs::write(data_dir().join("version"), format!("{head}\n")).map_err(|e| e.to_string())?;
    // what changed, for the note at the next login
    let range = match &have {
        Some(h) => format!("{h}..{head}"),
        None => format!("{head}~10..{head}"),
    };
    let log = git(Some(&src), &["log", "--no-merges", "--format=%s%n%b%x1e", "--end-of-options", &range]).unwrap_or_default();
    let mut changes: Vec<String> = vec![];
    for entry in log.split('\u{1e}') {
        let mut lines = entry.lines().filter(|l| !l.trim().is_empty() && !l.trim().starts_with("Co-Authored-By"));
        let Some(subject) = lines.next().map(str::trim) else { continue };
        // "* item" lines, with their wrapped continuation lines joined back on
        let mut bullets: Vec<String> = vec![];
        for l in lines {
            let t = l.trim();
            if let Some(b) = t.strip_prefix("* ").or_else(|| t.strip_prefix("- ")) {
                bullets.push(b.to_string());
            } else if let Some(last) = bullets.last_mut().filter(|_| l.starts_with(' ')) {
                last.push(' ');
                last.push_str(t);
            }
        }
        if bullets.is_empty() {
            changes.push(subject.to_string());
        } else {
            changes.extend(bullets);
        }
    }
    let version = git(Some(&src), &["describe", "--tags", "--always", "--end-of-options", &head]).unwrap_or_else(|_| head[..7].to_string());
    // notes that were not shown yet are kept: two updates before a login show both
    let old = std::fs::read_to_string(state_dir().join("whats-new.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    if let Some(o) = old.filter(|o| o["shown"] == json!(false)) {
        if let Some(prev) = o["changes"].as_array() {
            changes.extend(prev.iter().filter_map(|c| c.as_str().map(str::to_string)));
        }
    }
    write_json(
        state_dir().join("whats-new.json"),
        &json!({ "version": version, "from": have, "to": head, "at": now(), "changes": changes, "shown": false }),
    );
    set_status(|s| {
        s.insert("installed".into(), json!(head));
        s.insert("latest".into(), json!(head));
        s.insert("updated".into(), json!(now()));
        s.remove("error");
        s.remove("note");
    });
    Ok(Outcome::Updated(head))
}

pub fn cmd(args: &[String]) -> ! {
    let r = match args.first().map(String::as_str) {
        Some("check") => check().map(|n| match n {
            Some(c) => println!("a new version is available: {}", &c[..7.min(c.len())]),
            None if installed().is_some_and(|h| h.ends_with("-dirty")) => println!("this build has local changes; it is not updated automatically"),
            None if read_status()["note"] == json!(OLDER) => println!("{OLDER}"),
            None => println!("Oxide is up to date"),
        }),
        // what the compositor runs now and then: only when automatic updates are on
        Some("auto") => {
            if !oxide_config::Config::load().map(|c| c.update.auto).unwrap_or(false) {
                std::process::exit(0)
            }
            match check() {
                Ok(Some(_)) => run().map(|_| ()),
                Ok(None) => Ok(()),
                Err(e) => Err(e),
            }
        }
        Some("seen") => {
            // the compositor forgets the note and marks it read; without one, mark the file directly
            if matches!(oxide_ipc::call(&oxide_ipc::Request::WhatsNewSeen), Ok(oxide_ipc::Response::Ok)) {
                std::process::exit(0)
            }
            let p = state_dir().join("whats-new.json");
            if let Some(mut v) = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                v["shown"] = json!(true);
                write_json(p, &v);
            }
            Ok(())
        }
        Some("status") => {
            clear_stale_running();
            let mut s = read_status();
            s["installed"] = json!(installed());
            println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default());
            Ok(())
        }
        None | Some("run") => run().map(|n| match n {
            Outcome::Updated(c) => println!("updated to {}; log out and back in to use it", &c[..7.min(c.len())]),
            Outcome::Older => println!("{OLDER}"),
            Outcome::UpToDate => println!("Oxide is up to date"),
        }),
        _ => Err("usage: oxide-ctl update [run|check|auto|status|seen]".into()),
    };
    if let Err(e) = r {
        let busy = e.contains("already running");
        set_status(|s| {
            if busy {
                return;
            }
            s.insert("error".into(), json!(e));
            s.insert("running".into(), json!(false));
        });
        eprintln!("update: {e}");
        std::process::exit(1)
    }
    std::process::exit(0)
}
