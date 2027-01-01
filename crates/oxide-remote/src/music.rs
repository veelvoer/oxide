//! The PC's music (the shell's YouTube Music player) on the phone: what plays goes there as the same JSON the phone's own player
//! uses (`state` and `queue`), and the phone's commands go to the shell. What plays is read from the file the player keeps
//! (`~/.local/state/oxide/music.json`, written by the shell's ytmusic.py).
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use oxide_remote_proto::ToPhone;
use serde_json::{json, Value};

pub const FEATURE: &str = "music";

fn file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")).join("oxide/music.json")
}

/// The file as the phone's messages: (state, queue). `alive`: the player with this process id runs.
fn messages(d: &Value, alive: impl Fn(u64) -> bool) -> (Value, Value) {
    let queue = d["queue"].as_array().cloned().unwrap_or_default();
    let index = d["index"].as_i64().unwrap_or(-1);
    let song = usize::try_from(index).ok().and_then(|i| queue.get(i)).cloned().unwrap_or(Value::Null);
    let on = d["active"] == true && d["pid"].as_u64().is_some_and(&alive) && !song.is_null();
    let playing = on && d["paused"] != true;
    let n = |k: &str| d[k].as_f64().unwrap_or(0.0);
    // which queue this is: the same number as long as the songs are the same
    let rev = queue.iter().filter_map(|s| s["id"].as_str()).flat_map(str::bytes).fold(5381u64, |h, b| h.wrapping_mul(33) ^ u64::from(b)) >> 12;
    let state = json!({
        "t": "state", "page": "ready", "login": true, "active": on, "playing": playing, "wanted": playing, "buffering": false, "pos": n("pos"), "dur": n("dur"),
        "at": (n("time") * 1000.0) as u64, "index": index, "count": queue.len(), "shuffle": d["shuffle"] == true, "rev": rev, "song": song,
    });
    (state, json!({"t": "queue", "rev": rev, "items": queue}))
}

fn alive(pid: u64) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// Tell the phone what plays, now and whenever it changes, until `stop`.
pub fn watch(send: impl Fn(&ToPhone) -> std::io::Result<()> + Send + 'static, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let (mut last, mut rev) = (String::new(), None);
        while !stop.load(Ordering::Relaxed) {
            let d: Value = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let (mut state, queue) = messages(&d, alive);
            let text = state.to_string();
            if text != last {
                if rev != state["rev"].as_u64() {
                    rev = state["rev"].as_u64();
                    if send(&ToPhone::Music { json: queue.to_string() }).is_err() {
                        return;
                    }
                }
                // the file is a few seconds old while a song plays
                if state["playing"] == true {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64());
                    let (pos, dur) = (state["pos"].as_f64().unwrap_or(0.0), state["dur"].as_f64().unwrap_or(0.0));
                    state["pos"] = json!((pos + (now - d["time"].as_f64().unwrap_or(now)).clamp(0.0, 10.0)).min(dur.max(pos)));
                }
                if send(&ToPhone::Music { json: state.to_string() }).is_err() {
                    return;
                }
                last = text;
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    });
}

/// What the phone asks, as what the shell's player understands (Music.qml, `command`).
fn commands(c: &Value) -> Result<Vec<Value>, String> {
    let word = c["do"].as_str().unwrap_or("");
    Ok(match word {
        "play" => {
            let id_ok = |s: &&Value| s["id"].as_str().is_some_and(|i| (5..=20).contains(&i.len()) && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
            let text = |v: &Value| v.as_str().unwrap_or("").chars().take(300).collect::<String>();
            let items: Vec<Value> = c["items"].as_array().into_iter().flatten().filter(id_ok).take(300).map(|s| json!({"kind": "song", "id": s["id"], "title": text(&s["title"]), "sub": text(&s["sub"]), "art": text(&s["art"])})).collect();
            if items.is_empty() {
                return Err("nothing to play".into());
            }
            let index = items.iter().position(|s| s["id"] == c["id"]).unwrap_or(0);
            let mut v = vec![];
            if let Some(on) = c["shuffle"].as_bool() {
                v.push(json!({"do": "shuffle", "on": on}));
            }
            v.push(json!({"do": "play", "items": items, "index": index, "at": c["at"].as_f64().unwrap_or(0.0)}));
            v
        }
        "toggle" => vec![json!({"do": "pause"})],
        "prev" => vec![json!({"do": "previous"})],
        "next" | "stop" | "resume" => vec![json!({"do": word})],
        "seek" => vec![json!({"do": "seek", "to": c["to"].as_f64().filter(|n| n.is_finite()).unwrap_or(0.0).max(0.0)})],
        "jump" => vec![json!({"do": "jump", "index": c["index"].as_u64().ok_or("which song?")?})],
        "shuffle" => vec![json!({"do": "shuffle", "on": c["on"] == true})],
        _ => return Err(format!("the PC's player does not know \"{word}\"")),
    })
}

pub fn command(text: &str) -> Result<(), String> {
    let c: Value = serde_json::from_str(text).map_err(|_| "not understood")?;
    for m in commands(&c)? {
        let ok = Command::new("oxide-ctl").args(["ipc", "shell", "music", &m.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if !ok {
            return Err("The PC's player did not answer (it is part of the Oxide desktop)".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_plays() {
        let d = json!({"queue": [{"id": "aaaaaa", "title": "A"}, {"id": "bbbbbb", "title": "B"}], "index": 1, "pos": 12.5, "dur": 200, "time": 100, "shuffle": true, "active": true, "paused": false, "pid": 7});
        let (s, q) = messages(&d, |p| p == 7);
        assert_eq!((s["song"]["title"].as_str(), s["playing"].as_bool(), s["at"].as_u64(), s["rev"] == q["rev"]), (Some("B"), Some(true), Some(100_000), true));
        // the player was killed, or the PC was restarted: nothing plays, but it is known what did
        let (s, _) = messages(&d, |_| false);
        assert_eq!((s["playing"].as_bool(), s["active"].as_bool(), s["song"]["title"].as_str()), (Some(false), Some(false), Some("B")));
        assert!(messages(&Value::Null, |_| true).0["song"].is_null());
    }

    #[test]
    fn only_what_the_player_knows() {
        let p = commands(&json!({"do": "play", "id": "bbbbbb", "at": 9, "shuffle": false, "items": [{"id": "aaaaaa"}, {"id": "../etc"}, {"id": "bbbbbb", "title": "B", "evil": 1}]})).unwrap();
        assert_eq!(p[1], json!({"do": "play", "at": 9.0, "index": 1, "items": [{"kind": "song", "id": "aaaaaa", "title": "", "sub": "", "art": ""}, {"kind": "song", "id": "bbbbbb", "title": "B", "sub": "", "art": ""}]}));
        assert!(commands(&json!({"do": "login"})).is_err());
        assert!(commands(&json!({"do": "play", "items": []})).is_err());
    }
}
