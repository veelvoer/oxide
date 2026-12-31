//! `music`: YouTube Music, with the user's own login, played by the shell (Music.qml). The lists come from the shell's helper
//! (ytmusic.py), asked once per call; playing goes through the shell, so the music stays when this program ends.
use crate::tools::ToolOutput;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

pub fn definition() -> (&'static str, &'static str, Value) {
    (
        "music",
        "The user's YouTube Music (their login, playlists and liked songs). op: play (`query` = a song, artist or mood to search, or `playlist` = a name from their playlists, or \"liked\"; `shuffle` true mixes the order), playlists (their names), search (`query`, only lists), pause (or go on), next, previous, stop, shuffle (`on`), resume (what played before the PC was turned off), now (what plays), login (opens the sign-in page for them). For other players use media.",
        json!({"op": {"type": "string", "enum": ["play", "playlists", "search", "pause", "next", "previous", "stop", "shuffle", "resume", "now", "login"]}, "query": {"type": "string"}, "playlist": {"type": "string"}, "shuffle": {"type": "boolean"}, "on": {"type": "boolean"}}),
    )
}

/// One question to the helper: the list that comes back, or why not.
fn ask(cmd: &Value, key: &str) -> Result<Vec<Value>, String> {
    let script = oxide_config::active_shell_link().join("ytmusic.py");
    if !script.exists() {
        return Err("this shell has no YouTube Music (it needs the Oxide shell)".into());
    }
    let mut c = Command::new("python3").arg("-I").arg(&script).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| "python3 is not installed".to_string())?;
    let mut stdin = c.stdin.take().ok_or("no connection to the music helper")?;
    let out = c.stdout.take().ok_or("no connection to the music helper")?;
    let _ = writeln!(stdin, "{cmd}");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if tx.send(v).is_err() {
                    return;
                }
            }
        }
    });
    let end = std::time::Instant::now() + Duration::from_secs(30);
    let answer = loop {
        match rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
            Ok(v) if v["key"] == key && v["ev"] == "list" => break Ok(v["items"].as_array().cloned().unwrap_or_default()),
            Ok(v) if v["key"] == key && v["ev"] == "error" => {
                let t = v["text"].as_str().unwrap_or("it did not work");
                break Err(if v["login"] == true { "The user is not signed in to YouTube Music. Use op login (it opens Google's sign-in page for them), then try again.".to_string() } else { t.to_string() });
            }
            Ok(_) => {}
            Err(_) => break Err("YouTube Music did not answer".into()),
        }
    };
    // its input closes: the helper ends by itself
    drop(stdin);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let _ = c.kill();
        let _ = c.wait();
    });
    answer
}

/// Hand something to the player in the shell.
fn tell(v: &Value) -> Result<(), String> {
    let r = Command::new("oxide-ctl").args(["ipc", "shell", "music", &v.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if r.is_ok_and(|s| s.success()) { Ok(()) } else { Err("the shell did not take it (is the Oxide shell running?)".into()) }
}

fn name(i: &Value) -> String {
    let (t, s) = (i["title"].as_str().unwrap_or("?"), i["sub"].as_str().unwrap_or(""));
    if s.is_empty() { t.to_string() } else { format!("{t} ({s})") }
}

fn songs(items: Vec<Value>) -> Vec<Value> {
    items.into_iter().filter(|i| i["kind"] == "song").take(200).collect()
}

/// The playlist that is meant: the same name, else one that holds the words.
fn pick<'a>(lists: &'a [Value], want: &str) -> Option<&'a Value> {
    let w = want.trim().to_lowercase();
    let t = |l: &&Value| l["title"].as_str().unwrap_or("").to_lowercase();
    lists.iter().find(|l| t(l) == w).or_else(|| lists.iter().find(|l| !w.is_empty() && t(l).contains(&w))).or_else(|| lists.iter().find(|l| { let t = t(l); !w.is_empty() && w.split_whitespace().all(|p| t.contains(p)) }))
}

fn run(input: &Value) -> Result<String, String> {
    let query = input["query"].as_str().unwrap_or("").trim();
    let playlist = input["playlist"].as_str().unwrap_or("").trim();
    let state = || -> Value {
        let base = std::env::var_os("XDG_STATE_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| crate::tools::expand_home("~/.local/state").into());
        std::fs::read_to_string(base.join("oxide/music.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    };
    match input["op"].as_str().unwrap_or("") {
        "playlists" => {
            let l = ask(&json!({"cmd": "library"}), "library")?;
            Ok(if l.is_empty() { "no playlists".into() } else { l.iter().map(name).collect::<Vec<_>>().join("\n") })
        }
        "search" => {
            if query.is_empty() {
                return Err("search needs `query`".into());
            }
            let l = ask(&json!({"cmd": "search", "q": query}), "search")?;
            Ok(l.iter().take(15).map(name).collect::<Vec<_>>().join("\n"))
        }
        "play" => {
            let (what, list) = if matches!(playlist.to_lowercase().as_str(), "liked" | "liked songs" | "liked music") {
                ("your liked songs".to_string(), ask(&json!({"cmd": "liked"}), "liked")?)
            } else if !playlist.is_empty() {
                let lists = ask(&json!({"cmd": "library"}), "library")?;
                let l = pick(&lists, playlist).ok_or_else(|| format!("no playlist called \"{playlist}\". They have: {}", lists.iter().map(|l| l["title"].as_str().unwrap_or("?")).collect::<Vec<_>>().join(", ")))?;
                (l["title"].as_str().unwrap_or("").to_string(), ask(&json!({"cmd": "open", "id": l["id"], "title": l["title"]}), "open")?)
            } else if !query.is_empty() {
                (format!("\"{query}\""), ask(&json!({"cmd": "search", "q": query}), "search")?)
            } else {
                return tell(&json!({"do": "resume"})).map(|()| "going on with what played last".into());
            };
            let list = songs(list);
            let first = list.first().map(name).ok_or("nothing to play was found")?;
            let n = list.len();
            if let Some(on) = input["shuffle"].as_bool() {
                tell(&json!({"do": "shuffle", "on": on}))?;
            }
            let mix = input["shuffle"] == true;
            // mixed: not always the same first song
            let at = if mix { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize) % n } else { 0 };
            tell(&json!({"do": "play", "items": list, "index": at}))?;
            Ok(format!("playing {what}: {n} songs{}", if mix { ", shuffled".to_string() } else { format!(", first {first}") }))
        }
        "shuffle" => {
            let on = input["on"].as_bool().or(input["shuffle"].as_bool()).unwrap_or(true);
            tell(&json!({"do": "shuffle", "on": on})).map(|()| format!("shuffle {}", if on { "on" } else { "off" }))
        }
        "now" => {
            let s = state();
            let i = s["index"].as_u64().unwrap_or(0) as usize;
            Ok(match s["queue"].get(i) {
                Some(song) => format!("last known: {} at {} s, song {} of {}, shuffle {}", name(song), s["pos"].as_f64().unwrap_or(0.0) as u64, i + 1, s["queue"].as_array().map_or(0, Vec::len), if s["shuffle"] == true { "on" } else { "off" }),
                None => "nothing has been played yet".into(),
            })
        }
        o @ ("pause" | "next" | "previous" | "stop" | "resume" | "login") => tell(&json!({"do": o})).map(|()| if o == "login" { "the sign-in page is opening; tell the user to sign in there".into() } else { "done".into() }),
        _ => Err("op must be play, playlists, search, pause, next, previous, stop, shuffle, resume, now or login".into()),
    }
}

pub fn execute(input: &Value) -> ToolOutput {
    match run(input) {
        Ok(t) => crate::desktop::ok(t),
        Err(e) => crate::desktop::err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_playlist_that_is_meant() {
        let l = [json!({"title": "Gym mix"}), json!({"title": "Gym"}), json!({"title": "Late night drive"})];
        assert_eq!(pick(&l, "gym").unwrap()["title"], "Gym");
        assert_eq!(pick(&l, "MIX").unwrap()["title"], "Gym mix");
        assert_eq!(pick(&l, "drive late").unwrap()["title"], "Late night drive");
        assert!(pick(&l, "").is_none());
        assert!(pick(&l, "jazz").is_none());
    }
}
