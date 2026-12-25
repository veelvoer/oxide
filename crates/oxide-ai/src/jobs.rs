//! Programs that run on while the assistant does something else, or that ask questions: each has a terminal of its own whose output
//! can be read and that can be typed into. When one ends, the assistant can go on with what was to happen then.
use std::{
    io::{Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use crate::tools::{untrusted, ToolOutput};

/// What is kept of a program's output.
const KEEP: usize = 400_000;

struct Job {
    id: u64,
    command: String,
    started: Instant,
    child: Child,
    stdin: Option<ChildStdin>,
    out: Arc<Mutex<String>>,
    /// how far the assistant has read
    read: usize,
    /// what to do when it ends
    then: Option<String>,
    ended: Option<i32>,
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(vec![]);

pub fn definition() -> Value {
    json!({
        "name": "job",
        "description": "Run a program in the background in its own terminal and keep working: long downloads, builds, installs, servers, or programs that ask questions (answer them with send). start returns an id; read gives new output (wait up to `seconds` for more, or until it ends); send types `text` and Enter (keys: \\u0003 is Ctrl+C); stop ends it. With `then` you are woken when it ends and do that, e.g. \"tell the user it is done and shut down\".",
        "input_schema": {"type": "object", "properties": {
            "op": {"type": "string", "enum": ["start", "read", "send", "stop", "list"]},
            "command": {"type": "string"}, "id": {"type": "integer"}, "text": {"type": "string"}, "enter": {"type": "boolean", "description": "send: press Enter after it (default true)"},
            "seconds": {"type": "number", "description": "read: wait this long at most (default 0, max 120)"}, "then": {"type": "string"}
        }, "required": ["op"], "additionalProperties": false}
    })
}

/// Terminal control codes out, progress lines that overwrite themselves reduced to their last state.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{1b}' => match it.peek() {
                Some('[') => {
                    it.next();
                    while let Some(x) = it.next() {
                        if ('@'..='~').contains(&x) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(x) = it.next() {
                        if x == '\u{7}' {
                            break;
                        }
                        if x == '\u{1b}' {
                            it.next();
                            break;
                        }
                    }
                }
                _ => {
                    it.next();
                }
            },
            '\r' => {
                if it.peek() != Some(&'\n') {
                    let keep = out.rfind('\n').map_or(0, |i| i + 1);
                    out.truncate(keep);
                }
            }
            '\u{8}' => {
                out.pop();
            }
            c if c == '\n' || c == '\t' || !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

fn tail(s: &str, n: usize) -> &str {
    let mut i = s.len().saturating_sub(n);
    while !s.is_char_boundary(i) {
        i += 1;
    }
    &s[i..]
}

fn start(input: &Value) -> ToolOutput {
    let Some(cmd) = input["command"].as_str().filter(|c| !c.trim().is_empty()) else { return ToolOutput::err("missing command") };
    let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    if jobs.iter().filter(|j| j.ended.is_none()).count() >= 12 {
        return ToolOutput::err("12 programs are running already: stop one first");
    }
    // `script` gives it a terminal: programs show progress, and those that ask questions can be answered
    let mut c = Command::new("script");
    c.args(["-qefc", cmd, "/dev/null"]).current_dir(std::env::var("HOME").unwrap_or_else(|_| "/".into())).env("TERM", "xterm").env("SHELL", "/bin/bash").env("COLUMNS", "160");
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    crate::tools::scrub_env(&mut c);
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => return ToolOutput::err(format!("could not start (is `script` from util-linux installed?): {e}")),
    };
    let out = Arc::new(Mutex::new(String::new()));
    if let Some(mut o) = child.stdout.take() {
        let out = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut rest: Vec<u8> = vec![];
            while let Ok(n) = o.read(&mut buf) {
                if n == 0 {
                    break;
                }
                rest.extend_from_slice(&buf[..n]);
                // a character cut in half waits for its other half
                let good = match std::str::from_utf8(&rest) {
                    Ok(_) => rest.len(),
                    Err(e) if e.error_len().is_none() => e.valid_up_to(),
                    Err(_) => rest.len(),
                };
                let text = String::from_utf8_lossy(&rest[..good]).into_owned();
                rest.drain(..good);
                let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
                // the beginning stays readable by position: only huge output is cut, with a note
                if o.len() < KEEP {
                    o.push_str(&text);
                    if o.len() >= KEEP {
                        o.push_str("\n[more output is not kept]\n");
                    }
                }
            }
        });
    }
    let id = jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let stdin = child.stdin.take();
    jobs.push(Job { id, command: cmd.into(), started: Instant::now(), child, stdin, out, read: 0, then: input["then"].as_str().map(str::to_string).filter(|t| !t.trim().is_empty()), ended: None });
    drop(jobs);
    // short ones are done at once: the first answer has their output already
    std::thread::sleep(Duration::from_millis(700));
    let r = read(id, 0.0);
    ToolOutput { text: format!("Started as job {id}.\n{}", r.text), ..r }
}

/// Look which programs ended; gives what was to be done after them.
pub fn finished() -> Vec<String> {
    let mut todo = vec![];
    for j in JOBS.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().filter(|j| j.ended.is_none()) {
        if let Ok(Some(st)) = j.child.try_wait() {
            let code = st.code().unwrap_or(-1);
            j.ended = Some(code);
            j.stdin = None;
            if let Some(t) = j.then.take() {
                let out = plain(&j.out.lock().unwrap_or_else(|e| e.into_inner()));
                todo.push(format!("Job {} ({}) ended with exit code {code}. You planned for this moment: {t}\n\n{}", j.id, j.command, untrusted("program output", tail(&out, 1500))));
            }
        }
    }
    todo
}

fn read(id: u64, seconds: f64) -> ToolOutput {
    let end = Instant::now() + Duration::from_secs_f64(seconds.clamp(0.0, 120.0));
    loop {
        {
            let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(j) = jobs.iter_mut().find(|j| j.id == id) else { return ToolOutput::err(format!("no job {id}")) };
            if j.ended.is_none() {
                if let Ok(Some(st)) = j.child.try_wait() {
                    j.ended = Some(st.code().unwrap_or(-1));
                }
            }
            let out = j.out.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let new = &out[j.read.min(out.len())..];
            if j.ended.is_some() || Instant::now() >= end {
                let text = plain(new);
                j.read = out.len();
                let state = match j.ended {
                    // it is being looked at now: `then` is not needed any more
                    Some(c) => {
                        j.then = None;
                        format!("[ended, exit code {c}]")
                    }
                    None => format!("[running for {} s]", j.started.elapsed().as_secs()),
                };
                let body = if text.trim().is_empty() { "(no new output)".to_string() } else { untrusted("program output", tail(&text, 9000)) };
                return ToolOutput { ok: j.ended.is_none_or(|c| c == 0), ..ToolOutput::ok(format!("{body}\n{state}")) };
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub fn execute(input: &Value) -> ToolOutput {
    let id = input["id"].as_u64();
    match input["op"].as_str() {
        Some("start") => start(input),
        Some("list") => {
            let jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
            if jobs.is_empty() {
                return ToolOutput::ok("no jobs");
            }
            ToolOutput::ok(jobs.iter().map(|j| format!("{}: {} ({})", j.id, j.command, j.ended.map_or(format!("running {} s", j.started.elapsed().as_secs()), |c| format!("ended, exit code {c}")))).collect::<Vec<_>>().join("\n"))
        }
        Some("read") => id.map_or(ToolOutput::err("which job?"), |i| read(i, input["seconds"].as_f64().unwrap_or(0.0))),
        Some("send") => {
            let Some(id) = id else { return ToolOutput::err("which job?") };
            {
                let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
                let Some(w) = jobs.iter_mut().find(|j| j.id == id).and_then(|j| j.stdin.as_mut()) else { return ToolOutput::err("that job is not running") };
                let mut t = input["text"].as_str().unwrap_or("").to_string();
                if input["enter"].as_bool().unwrap_or(!t.chars().any(|c| c.is_control())) {
                    t.push('\n');
                }
                if w.write_all(t.as_bytes()).and_then(|_| w.flush()).is_err() {
                    return ToolOutput::err("that job does not listen any more");
                }
            }
            std::thread::sleep(Duration::from_millis(600));
            read(id, 0.0)
        }
        Some("stop") => {
            let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(j) = jobs.iter_mut().find(|j| Some(j.id) == id) else { return ToolOutput::err("no such job") };
            j.then = None;
            // Ctrl+C in its terminal first, like a person; what does not listen is ended
            if let Some(w) = j.stdin.as_mut() {
                let _ = w.write_all(b"\x03").and_then(|_| w.flush());
            }
            for _ in 0..20 {
                if matches!(j.child.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = j.child.kill();
            let code = j.child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
            j.ended = Some(code);
            j.stdin = None;
            ToolOutput::ok("stopped")
        }
        _ => ToolOutput::err("unknown op"),
    }
}

/// The assistant ends: its programs too (they would hang on a terminal nobody reads).
pub fn shutdown() {
    for j in JOBS.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().filter(|j| j.ended.is_none()) {
        let _ = j.child.kill();
        let _ = j.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_codes_go() {
        assert_eq!(plain("\u{1b}[1;32mok\u{1b}[0m\r\n"), "ok\n");
        assert_eq!(plain("10%\r55%\r100%\ndone"), "100%\ndone");
        assert_eq!(plain("\u{1b}]0;title\u{7}x"), "x");
        assert_eq!(tail("aéb", 2), "b");
    }

    #[test]
    fn a_program_that_asks() {
        let r = execute(&json!({"op": "start", "command": "read -p 'name? ' n; echo \"hi $n\"; exit 3"}));
        assert!(r.text.contains("name?"), "{}", r.text);
        let id = JOBS.lock().unwrap().last().unwrap().id;
        let r = execute(&json!({"op": "send", "id": id, "text": "Jef"}));
        let more = execute(&json!({"op": "read", "id": id, "seconds": 5}));
        let all = format!("{}{}", r.text, more.text);
        assert!(all.contains("hi Jef") && all.contains("exit code 3"), "{all}");
    }
}
