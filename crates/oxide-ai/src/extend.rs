//! "Anything is possible": when the assistant meets something no tool can do, it asks to change Oxide itself.
//! propose (asked) -> edit the source checkout with the usual tools -> build (asked) -> apply (asked) -> rollback.
//! Every step that changes something is confirmed, also in "full" mode (see safety.rs).
use std::{path::PathBuf, process::Command};

use serde_json::{json, Value};

use crate::tools::ToolOutput;

const REPO: &str = "https://github.com/veelvoer/oxide.git";

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}
fn src_dir() -> PathBuf {
    home().join(".local/share/oxide/src")
}
fn state_dir() -> PathBuf {
    home().join(".local/state/oxide/proposals")
}
fn log_path(slug: &str, what: &str) -> PathBuf {
    home().join(".cache/oxide").join(format!("{what}-{slug}.log"))
}

fn slug(title: &str) -> String {
    let s: String = title.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    s.chars().take(40).collect()
}

fn run(dir: &PathBuf, cmd: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(cmd).args(args).current_dir(dir).output().map_err(|e| format!("{cmd}: {e}"))?;
    let t = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if o.status.success() { Ok(t) } else { Err(t.lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")) }
}

fn have(tool: &str) -> bool {
    Command::new("sh").args(["-c", &format!("command -v {tool}")]).output().map(|o| o.status.success()).unwrap_or(false)
}

/// Start `cmd` detached (a build takes minutes); it writes its exit code to `exit` when done.
fn spawn(dir: &PathBuf, cmd: &str, log: &PathBuf, exit: &PathBuf) -> Result<(), String> {
    if let Some(p) = log.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let exit = exit.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&exit);
    let script = format!("({cmd}) > {l} 2>&1; echo $? > {e}", l = crate::tools::shell_quote(&log.to_string_lossy()), e = crate::tools::shell_quote(&exit));
    let mut c = Command::new("setsid");
    c.args(["sh", "-c", &script]).current_dir(dir);
    crate::tools::scrub_env(&mut c);
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// `git diff --stat HEAD` of the checkout (new files included), for the confirmation dialog. Best effort.
pub fn diff_stat() -> String {
    let src = src_dir();
    if !src.join(".git").exists() {
        return String::new();
    }
    let _ = run(&src, "git", &["add", "-A", "--intent-to-add"]);
    let t = run(&src, "git", &["diff", "--stat", "HEAD"]).unwrap_or_default();
    t.lines().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
}

/// What exactly would be built and installed: sha256 of HEAD plus `git diff HEAD` (new files included).
fn tree_hash(src: &PathBuf) -> Result<String, String> {
    use std::io::Write;
    let _ = run(src, "git", &["add", "-A", "--intent-to-add"]);
    let head = run(src, "git", &["rev-parse", "HEAD"])?;
    let o = Command::new("git").args(["diff", "--binary", "HEAD"]).current_dir(src).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).to_string());
    }
    let mut c = Command::new("sha256sum").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().map_err(|e| format!("sha256sum: {e}"))?;
    {
        let mut i = c.stdin.take().ok_or("sha256sum: no stdin")?;
        i.write_all(head.trim().as_bytes()).and_then(|_| i.write_all(b"\n")).and_then(|_| i.write_all(&o.stdout)).map_err(|e| e.to_string())?;
    }
    let out = c.wait_with_output().map_err(|e| e.to_string())?;
    let h = String::from_utf8_lossy(&out.stdout).split_whitespace().next().unwrap_or("").to_string();
    if h.len() != 64 {
        return Err("could not hash the change".into());
    }
    Ok(h)
}

/// The record of a build lives in the state folder (not the cache): what was built and how it ended.
fn build_record(slug: &str) -> PathBuf {
    state_dir().join(format!("{slug}.build"))
}
fn build_exit(slug: &str) -> PathBuf {
    state_dir().join(format!("{slug}.build-exit"))
}

fn progress(slug: &str, what: &str) -> String {
    let log = log_path(slug, what);
    let exit = if what == "build" { std::fs::read_to_string(build_exit(slug)).ok() } else { std::fs::read_to_string(format!("{}.exit", log.display())).ok() };
    let tail: String = std::fs::read_to_string(&log).unwrap_or_default().lines().rev().take(15).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
    match exit.as_deref().map(str::trim) {
        Some("0") => format!("{what}: finished OK\n{tail}"),
        Some(c) => format!("{what}: FAILED (exit {c})\n{tail}"),
        None if log.exists() => format!("{what}: still running (a build takes 5 to 15 minutes; check again later)\n{tail}"),
        None => format!("{what}: not started"),
    }
}

pub fn execute(input: &Value) -> ToolOutput {
    let op = input["op"].as_str().unwrap_or("");
    let title = input["title"].as_str().unwrap_or("");
    let slug = input["id"].as_str().map(slug).unwrap_or_else(|| slug(title));
    let src = src_dir();
    match op {
        "list" => {
            let mut out = vec![];
            if let Ok(rd) = std::fs::read_dir(state_dir()) {
                for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")) {
                    if let Ok(t) = std::fs::read_to_string(e.path()) {
                        out.push(t);
                    }
                }
            }
            ToolOutput::ok(if out.is_empty() { "no proposals".into() } else { out.join("\n") })
        }
        "propose" => {
            if slug.is_empty() {
                return ToolOutput::err("give a title");
            }
            if !have("git") || !have("cargo") {
                return ToolOutput::err("this needs git and the Rust toolchain (cargo) on this computer: tell the user to install them (https://rustup.rs) and try again");
            }
            if !src.join(".git").exists() {
                if let Some(p) = src.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                if let Err(e) = run(&home(), "git", &["clone", "--depth", "50", REPO, &src.to_string_lossy()]) {
                    return ToolOutput::err(format!("could not fetch the Oxide source: {e}"));
                }
            }
            let branch = format!("ai/{slug}");
            if let Err(e) = run(&src, "git", &["checkout", "-B", &branch]) {
                return ToolOutput::err(format!("could not start the branch (is there unsaved work in {}?): {e}", src.display()));
            }
            let _ = std::fs::create_dir_all(state_dir());
            let rec = json!({"id": slug, "title": title, "why": input["why"], "plan": input["plan"], "branch": branch, "source": src.to_string_lossy()});
            let _ = std::fs::write(state_dir().join(format!("{slug}.json")), rec.to_string());
            ToolOutput::ok(format!(
                "approved. The Oxide source is in {} on branch {branch}. Now make the change there with files/shell (compositor: crates/oxide-compositor, shell: contrib/shells/oxide, settings: crates/oxide-settings). Keep it small, then call extend_oxide op=build id={slug}.",
                src.display()
            ))
        }
        "status" => {
            let diff = run(&src, "git", &["diff", "--stat", "HEAD"]).unwrap_or_default();
            ToolOutput::ok(format!("changes:\n{}\n{}\n{}", if diff.trim().is_empty() { "(none yet)" } else { diff.trim() }, progress(&slug, "build"), progress(&slug, "apply")))
        }
        "build" => {
            if !src.join(".git").exists() {
                return ToolOutput::err("no source checkout: propose first");
            }
            if slug.is_empty() {
                return ToolOutput::err("give the id");
            }
            // what is built is pinned now: apply installs only this exact change
            let hash = match tree_hash(&src) {
                Ok(h) => h,
                Err(e) => return ToolOutput::err(format!("could not record the change: {e}")),
            };
            let _ = std::fs::create_dir_all(state_dir());
            if let Err(e) = std::fs::write(build_record(&slug), json!({"tree_sha256": hash}).to_string()) {
                return ToolOutput::err(format!("could not record the build: {e}"));
            }
            match spawn(&src, "cargo build --release -q && cargo test --release -q", &log_path(&slug, "build"), &build_exit(&slug)) {
                Ok(()) => ToolOutput::ok(format!("build started in the background; call extend_oxide op=status id={slug} to follow it")),
                Err(e) => ToolOutput::err(e),
            }
        }
        "apply" => {
            if !std::fs::read_to_string(build_exit(&slug)).map(|t| t.trim() == "0").unwrap_or(false) {
                return ToolOutput::err("the build has not finished OK: run op=build and wait for it first");
            }
            let built = std::fs::read_to_string(build_record(&slug)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["tree_sha256"].as_str().map(str::to_string));
            let now = tree_hash(&src).ok();
            if built.is_none() || built != now {
                return ToolOutput::err("the source changed after the build (or the build record is missing): run op=build again and wait for it");
            }
            {
                let apply_exit = PathBuf::from(format!("{}.exit", log_path(&slug, "apply").display()));
                match spawn(&src, "sh contrib/install.sh", &log_path(&slug, "apply"), &apply_exit) {
                    Ok(()) => ToolOutput::ok("installing (the previous version is kept: op=rollback undoes it). When status says finished, tell the user to log out and in (or restart Oxide) to use it."),
                    Err(e) => ToolOutput::err(e),
                }
            }
        }
        "rollback" => match Command::new("oxide-rollback").output() {
            Ok(o) => ToolOutput::ok(format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
            Err(e) => ToolOutput::err(format!("oxide-rollback: {e}")),
        },
        _ => ToolOutput::err("op must be propose, status, build, apply, rollback or list"),
    }
}

pub fn definition() -> Value {
    json!({
        "name": "extend_oxide",
        "description": "Use this when the user wants something that no tool, shell command or mod can do (a new compositor feature, a protocol, a Settings page, a deeper change to Oxide itself). Do not say it is impossible: say plainly that it needs a change to Oxide that has to be built, then op=propose (title, why: what the user wants, plan: what you will change). The user is asked to approve; only then you get the Oxide source (git checkout on a branch ai/<id>). Make the change in that checkout with files/shell (small, in the project's style, with a test where there is one), then op=build id (runs cargo build and test in the background; follow with op=status id), then op=apply id (installs it; the user is asked again; the previous version is kept), then tell the user to log out and in. op=rollback undoes the last install. op=list shows earlier proposals. Needs git and cargo on the computer. Prefer a mod (the `mod` tool) when QML is enough: it needs no build.",
        "input_schema": {"type": "object", "properties": {
            "op": {"type": "string", "enum": ["propose", "status", "build", "apply", "rollback", "list"]},
            "title": {"type": "string"}, "why": {"type": "string"}, "plan": {"type": "string"}, "id": {"type": "string"}
        }, "required": ["op"], "additionalProperties": false}
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slugs_are_safe() {
        assert_eq!(slug("Blur for clients!"), "blur-for-clients");
        assert_eq!(slug("../../etc"), "etc");
    }

    #[test]
    fn the_tree_hash_sees_every_change() {
        if !have("git") || !have("sha256sum") {
            return;
        }
        let d = std::env::temp_dir().join(format!("oxide-extend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let g = |a: &[&str]| run(&d, "git", a).unwrap();
        g(&["init", "-q"]);
        std::fs::write(d.join("a"), "1").unwrap();
        g(&["add", "a"]);
        g(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]);
        let h0 = tree_hash(&d).unwrap();
        assert_eq!(h0, tree_hash(&d).unwrap());
        std::fs::write(d.join("a"), "2").unwrap();
        let h1 = tree_hash(&d).unwrap();
        assert_ne!(h0, h1);
        std::fs::write(d.join("new.rs"), "x").unwrap();
        assert_ne!(h1, tree_hash(&d).unwrap(), "a new file counts");
        let _ = std::fs::remove_dir_all(&d);
    }
}
