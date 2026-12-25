//! Things to do later: once, every so often, on certain days, or when something becomes true. Kept in ai-schedule.json; the assistant
//! wakes up and does them, with the same permissions as when the user asks.
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::ToolOutput;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: u64,
    /// what the assistant is told when the time has come
    pub task: String,
    /// "HH:MM" for `days`
    pub time: String,
    /// 1 Monday .. 7 Sunday; empty: not weekly
    pub days: Vec<u8>,
    /// seconds between two times
    pub every: u64,
    /// a command: the task is done when it succeeds
    pub when: String,
    /// `when`: again each time it becomes true, not just once
    pub repeat: bool,
    pub next: u64,
    /// `when`: it was true at the last look
    pub was_true: bool,
}

pub fn definition() -> Value {
    json!({
        "name": "schedule",
        "description": "Do something later or again and again: you are woken and do `task` as if the user had asked. add with one of: `at` (a time `date -d` understands: \"tomorrow 08:00\", \"in 2 hours\", \"2026-05-01 14:00\"), `every_minutes`, `time` \"HH:MM\" with `days` (1 Monday .. 7 Sunday; all seven for daily), or `when` (a bash command looked at every minute: the task runs once it succeeds; repeat=true for each time it becomes true). For a plain reminder use reminder. list, remove (id). Write the task so that it can be understood without this conversation.",
        "input_schema": {"type": "object", "properties": {
            "op": {"type": "string", "enum": ["add", "list", "remove"]}, "task": {"type": "string"}, "at": {"type": "string"}, "every_minutes": {"type": "number"},
            "time": {"type": "string"}, "days": {"type": "array", "items": {"type": "integer"}}, "when": {"type": "string"}, "repeat": {"type": "boolean"}, "id": {"type": "integer"}
        }, "required": ["op"], "additionalProperties": false}
    })
}

fn path() -> PathBuf {
    oxide_config::ai::path().with_file_name("ai-schedule.json")
}

pub fn load() -> Vec<Entry> {
    std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(list: &[Entry]) -> bool {
    let p = path();
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(list).unwrap_or_default()).is_ok() && std::fs::rename(&tmp, &p).is_ok()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `date` knows the time zone and words like "tomorrow".
fn date(args: &[&str]) -> Option<String> {
    let o = Command::new("date").args(args).env("LC_ALL", "C").stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn epoch(text: &str) -> Option<u64> {
    // "in 2 hours" is "2 hours" for date
    let t = text.trim();
    let t = t.strip_prefix("in ").unwrap_or(t);
    date(&["-d", t, "+%s"])?.parse().ok()
}

fn clock(at: u64) -> String {
    date(&["-d", &format!("@{at}"), "+%a %d %b %H:%M"]).unwrap_or_default()
}

/// The next of `days` at `time` after `from`.
fn next_day(time: &str, days: &[u8], from: u64) -> Option<u64> {
    let today = date(&["-d", &format!("@{from}"), "+%Y-%m-%d"])?;
    (0..=7).find_map(|n| {
        // the day first, then the clock: "08:00 +1 day" would read +1 as a time zone, and days are not always 24 hours
        let on = date(&["-d", &format!("{today} 12:00 {n} days"), "+%Y-%m-%d"])?;
        let at: u64 = date(&["-d", &format!("{on} {time}"), "+%s"])?.parse().ok()?;
        let day: u8 = date(&["-d", &format!("@{at}"), "+%u"])?.parse().ok()?;
        (at > from && days.contains(&day)).then_some(at)
    })
}

fn describe(e: &Entry) -> String {
    let when = if !e.when.is_empty() {
        format!("when `{}`{}", e.when, if e.repeat { ", each time" } else { "" })
    } else if !e.days.is_empty() {
        format!("at {} on days {:?}, next {}", e.time, e.days, clock(e.next))
    } else if e.every > 0 {
        format!("every {} min, next {}", e.every / 60, clock(e.next))
    } else {
        clock(e.next)
    };
    format!("{}: {when}: {}", e.id, e.task)
}

fn valid_time(t: &str) -> bool {
    t.split_once(':').is_some_and(|(h, m)| h.len() <= 2 && m.len() == 2 && h.parse::<u8>().is_ok_and(|h| h < 24) && m.parse::<u8>().is_ok_and(|m| m < 60))
}

fn build(input: &Value, id: u64) -> Result<Entry, String> {
    let s = |k: &str| input[k].as_str().unwrap_or("").trim().to_string();
    let mut e = Entry { id, task: s("task"), repeat: input["repeat"].as_bool().unwrap_or(false), ..Default::default() };
    if e.task.is_empty() {
        return Err("what is to be done? give `task`".into());
    }
    if !s("when").is_empty() {
        e.when = s("when");
        e.next = now();
    } else if let Some(m) = input["every_minutes"].as_f64() {
        if !(m >= 1.0) {
            return Err("every_minutes: 1 or more".into());
        }
        e.every = (m * 60.0) as u64;
        e.next = now() + e.every;
    } else if !s("time").is_empty() {
        e.time = s("time");
        if !valid_time(&e.time) {
            return Err("time: like 08:30".into());
        }
        e.days = input["days"].as_array().map(|a| a.iter().filter_map(Value::as_u64).filter(|d| (1..=7).contains(d)).map(|d| d as u8).collect()).unwrap_or_default();
        if e.days.is_empty() {
            e.days = (1..=7).collect();
        }
        e.next = next_day(&e.time, &e.days, now()).ok_or("cannot work out the next time")?;
    } else if !s("at").is_empty() {
        e.next = epoch(&s("at")).ok_or("`at` is not a time I understand (try \"tomorrow 08:00\" or \"in 2 hours\")")?;
        if e.next <= now() {
            return Err(format!("{} is in the past", clock(e.next)));
        }
    } else {
        return Err("when? give at, every_minutes, time (with days) or when".into());
    }
    Ok(e)
}

pub fn execute(input: &Value) -> ToolOutput {
    let mut list = load();
    match input["op"].as_str() {
        Some("list") => ToolOutput::ok(if list.is_empty() { "nothing planned".into() } else { list.iter().map(describe).collect::<Vec<_>>().join("\n") }),
        Some("remove") => {
            let n = list.len();
            list.retain(|e| Some(e.id) != input["id"].as_u64());
            if list.len() == n {
                return ToolOutput::err("no such entry");
            }
            if save(&list) { ToolOutput::ok("removed") } else { ToolOutput::err("could not save") }
        }
        Some("add") => match build(input, list.iter().map(|e| e.id).max().unwrap_or(0) + 1) {
            Ok(e) => {
                let said = describe(&e);
                list.push(e);
                if save(&list) { ToolOutput::ok(format!("planned: {said}")) } else { ToolOutput::err("could not save") }
            }
            Err(e) => ToolOutput::err(e),
        },
        _ => ToolOutput::err("unknown op"),
    }
}

/// What is due now; the list is moved on (a computer that was off does a missed task once, not once per missed time).
pub fn due() -> Vec<String> {
    let mut list = load();
    if list.is_empty() {
        return vec![];
    }
    let t = now();
    let before = list.clone();
    let mut todo = vec![];
    list.retain_mut(|e| {
        if e.next > t {
            return true;
        }
        if !e.when.is_empty() {
            e.next = t + 60;
            let mut c = Command::new("timeout");
            c.args(["20s", "bash", "-c", &e.when]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            crate::tools::scrub_env(&mut c);
            let yes = c.status().is_ok_and(|s| s.success());
            let fire = yes && !e.was_true;
            e.was_true = yes;
            if fire {
                todo.push(e.task.clone());
            }
            return !fire || e.repeat;
        }
        todo.push(e.task.clone());
        if e.every > 0 {
            e.next = t + e.every;
            true
        } else if !e.days.is_empty() {
            match next_day(&e.time, &e.days, t) {
                Some(n) => {
                    e.next = n;
                    true
                }
                None => false,
            }
        } else {
            false
        }
    });
    // (the conversation may have added one in the meantime: only write what this look changed)
    if list != before && load() == before {
        save(&list);
    } else if list != before {
        return vec![];
    }
    todo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert!(valid_time("08:30") && valid_time("8:05") && !valid_time("24:00") && !valid_time("8") && !valid_time("08:3$(x)"));
        let t = now();
        let e = build(&json!({"task": "x", "at": "in 2 hours"}), 1).unwrap();
        assert!(e.next >= t + 7190 && e.next <= t + 7210);
        assert!(build(&json!({"task": "x", "at": "yesterday"}), 1).is_err());
        assert!(build(&json!({"task": "x"}), 1).is_err());
        assert!(build(&json!({"task": "", "at": "tomorrow"}), 1).is_err());
        let e = build(&json!({"task": "x", "time": "08:00"}), 1).unwrap();
        assert!(e.next > t && e.next <= t + 86400 + 3700, "{}", e.next - t);
        // only on one day: within a week, and on that day
        let e = build(&json!({"task": "x", "time": "23:59", "days": [3]}), 1).unwrap();
        assert_eq!(date(&["-d", &format!("@{}", e.next), "+%u"]).unwrap(), "3");
        assert!(e.next <= t + 8 * 86400);
    }
}
