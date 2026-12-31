//! `oxide-ai`: an AI assistant that can control the computer.
//!
//! It is a small long-running process driven over stdin/stdout with JSON lines, so any Quickshell
//! (or other) UI can embed it. See `contrib/shells/oxide/AIClient.qml` for a client.
//!
//! stdin  (UI -> agent):  {"type":"user","text":"...","board":"what is drawn now"} | {"type":"confirm_reply","id":N,"allow":bool}
//!                        | {"type":"cancel"} | {"type":"reset"} | {"type":"reload"}
//! stdout (agent -> UI):  ready, turn_start, assistant_start, text_delta, assistant_end, thinking,
//!                        tool_start, confirm, tool_result, usage, done, error  (one JSON object per line)
mod api;
mod browser;
mod draw;
mod jobs;
mod mcp;
mod music;
mod schedule;
mod skills;
mod desktop;
mod extend;
mod memory;
mod safety;
mod voice;
mod tools;

use std::{
    io::{BufRead, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver},
        Arc,
    },
};

use serde_json::{json, Value};

use oxide_config::ai::AiConfig;

pub fn emit(v: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

pub enum Incoming {
    /// the request, and what the mascot's drawing board shows
    User(String, String),
    /// `all`: also what else this request needs (not what is risky)
    Confirm { id: u64, allow: bool, all: bool },
    /// the answer to a question of the `ask` tool
    Answer { id: u64, text: Option<String> },
    /// something that was planned for now (schedule, or the end of a job)
    Task(String),
    Reset,
    Reload,
    Quit,
}

pub struct Agent {
    pub cfg: AiConfig,
    pub rx: Receiver<Incoming>,
    pub cancel: Arc<AtomicBool>,
    pub messages: Vec<Value>,
    next_id: u64,
    /// dollars spent on the request that is running / since start
    pub turn_usd: f64,
    pub total_usd: f64,
    /// one line per tool call of the running request, for learning from mistakes
    pub trace: Vec<String>,
    /// features switched off for the rest of the session after the API rejected them
    pub no_cache: bool,
    pub no_web: bool,
    pub no_effort: bool,
    pub no_thinking: bool,
    /// the API does not know the setting that skips thinking it can no longer check
    pub no_binding: bool,
    /// the system prompt and the tools of the request in progress: they stay the same while it runs (thinking is tied to them, and
    /// what is learned in the background would change them halfway)
    pub frozen: Option<(String, Vec<serde_json::Value>)>,
    /// this request brought in text from outside (web, clipboard, screen): nothing is learned from it
    pub tainted: bool,
    /// "Allow all" was pressed for this request
    pub trusted: bool,
    /// what was allowed in this request (websites)
    pub allowed: std::collections::HashSet<String>,
    /// nobody asked for this right now: it was planned
    pub unattended: bool,
    /// the size of the last request to the model, in tokens
    pub context: u64,
    /// tasks that came up while another request ran
    later: std::collections::VecDeque<String>,
    /// the shell is gone: end after what is running
    quit: bool,
    /// dollars spent by background learning, added to the total at the next request
    pub bg_usd: Arc<std::sync::Mutex<f64>>,
    learning: Option<std::thread::JoinHandle<()>>,
}

impl Agent {
    fn new(rx: Receiver<Incoming>, cancel: Arc<AtomicBool>) -> Self {
        Self { cfg: AiConfig::load(), rx, cancel, messages: vec![], next_id: 1, turn_usd: 0.0, total_usd: 0.0, trace: vec![], no_cache: false, no_web: false, no_effort: false, no_thinking: false, no_binding: false, frozen: None, tainted: false, trusted: false, allowed: Default::default(), unattended: false, context: 0, later: Default::default(), quit: false, bg_usd: Arc::new(std::sync::Mutex::new(0.0)), learning: None }
    }

    pub fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Keep the last `history_turns` requests; shorten what is left of older tool output.
    fn trim_history(&mut self) {
        let starts: Vec<usize> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| m["role"] == "user" && m["content"].as_array().is_some_and(|c| c.iter().any(|b| b["type"] == "text")))
            .map(|(i, _)| i)
            .collect();
        let keep = self.cfg.history_turns.max(1) as usize;
        if starts.len() > keep {
            self.messages.drain(..starts[starts.len() - keep]);
        }
        api::slim_old_results(&mut self.messages);
    }

    fn ready(&self) {
        emit(json!({
            "type": "ready",
            "model": self.cfg.model,
            "name": self.cfg.name,
            "permission": self.cfg.permission,
            "has_key": self.cfg.key().is_some(),
        }));
    }

    /// Wait for the message that answers question `id`; None: cancelled, or no answer in time.
    fn wait_for<R>(&mut self, minutes: u64, mut pick: impl FnMut(&Incoming) -> Option<R>) -> Result<R, bool> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60);
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                return Err(true);
            }
            if std::time::Instant::now() > deadline {
                return Err(false);
            }
            match self.rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(m) => {
                    if let Some(r) = pick(&m) {
                        return Ok(r);
                    }
                    match m {
                        Incoming::Reset => {
                            self.messages.clear();
                            return Err(true);
                        }
                        // the shell is gone: nobody will answer, and the main loop must hear of it too
                        Incoming::Quit => {
                            self.quit = true;
                            return Err(true);
                        }
                        // not lost: done after this request
                        Incoming::Task(t) => self.later.push_back(t),
                        _ => {}
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return Err(true),
            }
        }
    }

    /// Block until the UI answers confirmation `id` (a cancel counts as a refusal). None: no answer in time, which counts as
    /// declined: 2 minutes, or an hour for something planned (the user gets a notification then).
    pub fn wait_confirm(&mut self, id: u64) -> Option<bool> {
        match self.wait_for(if self.unattended { 60 } else { 2 }, |m| match m {
            Incoming::Confirm { id: got, allow, all } if *got == id => Some((*allow, *all)),
            _ => None,
        }) {
            Ok((allow, all)) => {
                self.trusted |= allow && all;
                Some(allow)
            }
            Err(true) => Some(false),
            Err(false) => None,
        }
    }

    /// Block until the user answers question `id`.
    pub fn wait_answer(&mut self, id: u64) -> Option<String> {
        self.wait_for(60, |m| match m {
            Incoming::Answer { id: got, text } if *got == id => Some(text.clone()),
            _ => None,
        })
        .ok()
        .flatten()
    }

    /// `planned`: it was not typed now, the user may be away.
    fn run_turn(&mut self, text: String, planned: bool, board: &str) {
        self.cancel.store(false, Ordering::SeqCst);
        self.unattended = planned;
        self.trusted = false;
        self.allowed.clear();
        if planned {
            emit(json!({"type": "task_start", "text": text}));
        }
        // settings may have changed since the last turn
        let fresh = AiConfig::load();
        if fresh != self.cfg {
            self.cfg = fresh;
            self.ready();
        }
        emit(json!({"type": "turn_start"}));
        self.turn_usd = 0.0;
        self.frozen = None;
        self.trace.clear();
        self.tainted = false;
        if let Ok(mut s) = self.bg_usd.lock() {
            self.total_usd += *s;
            *s = 0.0;
        }
        api::repair(&mut self.messages);
        self.trim_history();
        let reply_start = self.messages.len() + 1;
        // what the desktop looks like now goes along, so the user never has to explain it
        let mut ctx = desktop::context();
        if !board.is_empty() {
            ctx.push_str("\n[board] ");
            ctx.push_str(board);
        }
        // what they know about the user that matches this request (a handful of short lines, not the whole memory)
        let rel = memory::relevant(&text, 6);
        if !rel.is_empty() {
            ctx.push_str("\n[memory] ");
            ctx.push_str(&rel.join(" | "));
        }
        let les = memory::relevant_lessons(&text, 3);
        if !les.is_empty() {
            ctx.push_str("\n[tips] ");
            ctx.push_str(&les.join(" | "));
        }
        {
            let mut p = oxide_config::ai::Profile::load();
            p.touch();
            p.save();
        }
        let sent = if ctx.trim().is_empty() { text.clone() } else { format!("{}\n\n{text}", ctx.trim_start()) };
        let sent = if planned { format!("[planned task: it is time for this now. The user planned it earlier and may not be at the computer; do it without questions where you can]\n{sent}") } else { sent };
        self.messages.push(json!({"role": "user", "content": [{"type": "text", "text": sent}]}));
        if let Err(e) = api::run(self) {
            emit(json!({"type": "error", "message": e}));
            // the request and the steps that finished stay (the next request can build on them); only dangling
            // tool calls are closed
            api::repair(&mut self.messages);
        }
        emit(json!({"type": "done"}));
        // (a long job may have been summed up on the way: then the list is shorter than it was)
        let reply = api::last_reply_text(self.messages.get(reply_start - 1..).filter(|m| !m.is_empty()).unwrap_or(&self.messages));
        if planned && !reply.trim().is_empty() {
            let name = if self.cfg.name.trim().is_empty() { "Assistant".to_string() } else { self.cfg.name.clone() };
            let _ = desktop::notify(&json!({"title": name, "text": reply.chars().take(300).collect::<String>()}));
        }
        memory::chat_push("user", &text);
        memory::chat_push("assistant", &reply);
        // the previous learning call must be done before the next starts (it runs in the background)
        if let Some(h) = self.learning.take() {
            if !h.is_finished() {
                api::log("learning still running; this request is not learned from");
                self.learning = Some(h);
                return;
            }
        }
        self.learning = api::learn(self, &text, &reply);
    }
}

/// Planned tasks and programs that ended. Several assistants can run (one per phone that is connected): the schedule belongs to
/// whichever holds the lock, normally the one of the desktop.
fn watch_the_clock(tx: std::sync::mpsc::Sender<Incoming>) {
    std::thread::spawn(move || {
        let lock = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("oxide-ai-schedule.lock");
        let file = std::fs::File::create(lock).ok();
        let mut mine = false;
        let mut n = 0u32;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            n += 1;
            let mut todo = jobs::finished();
            // the phone's assistant ends with its session: not the place for plans
            if n % 8 == 0 && std::env::var_os("OXIDE_AI_REMOTE").is_none() {
                mine = mine || file.as_ref().is_some_and(|f| f.try_lock().is_ok());
                if mine {
                    todo.extend(schedule::due());
                }
            }
            for t in todo {
                if tx.send(Incoming::Task(t)).is_err() {
                    return;
                }
            }
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--check") {
        let cfg = AiConfig::load();
        match api::check(&cfg) {
            Ok(model) => println!("{}", json!({"ok": true, "message": format!("Connected ({model})")})),
            Err(e) => println!("{}", json!({"ok": false, "message": e})),
        }
        return;
    }

    match args.first().map(String::as_str) {
        Some("--listen") => return voice::listen(),
        Some("--say") => return voice::say(&args[1..].join(" ")),
        Some("--voice-check") => return voice::check(),
        // run one tool by hand (tests and scripts): oxide-ai --tool window '{"uid":1,"op":"focus"}'
        Some("--tool") if args.len() >= 2 => {
            let input: Value = args.get(2).and_then(|a| serde_json::from_str(a).ok()).unwrap_or_else(|| json!({}));
            let out = tools::execute(&args[1], &input);
            println!("{}{}", if out.ok { "" } else { "ERROR: " }, out.text);
            return;
        }
        _ => {}
    }
    if args.first().map(String::as_str) == Some("--metrics") {
        desktop::metrics_loop();
        return;
    }
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel2 = cancel.clone();
    let tx2 = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            let msg = match v["type"].as_str() {
                Some("user") => Incoming::User(v["text"].as_str().unwrap_or("").to_string(), v["board"].as_str().unwrap_or("").chars().take(600).collect()),
                Some("confirm_reply") => Incoming::Confirm { id: v["id"].as_u64().unwrap_or(0), allow: v["allow"].as_bool().unwrap_or(false), all: v["all"].as_bool().unwrap_or(false) },
                Some("answer") => Incoming::Answer { id: v["id"].as_u64().unwrap_or(0), text: v["text"].as_str().map(str::to_string) },
                Some("cancel") => {
                    cancel2.store(true, Ordering::SeqCst);
                    continue;
                }
                Some("reset") => {
                    cancel2.store(true, Ordering::SeqCst);
                    Incoming::Reset
                }
                Some("reload") => Incoming::Reload,
                _ => continue,
            };
            if tx.send(msg).is_err() {
                return;
            }
        }
        // the shell is gone: stop what is running, then end
        cancel2.store(true, Ordering::SeqCst);
        let _ = tx.send(Incoming::Quit);
    });
    watch_the_clock(tx2);

    let mut agent = Agent::new(rx, cancel);
    agent.ready();
    // the chat from last time: shown again, and the last few turns count as context
    let chat = memory::chat();
    if !chat.is_empty() {
        emit(json!({"type": "restore", "items": chat.iter().map(|(r, t)| json!({"role": r, "text": t})).collect::<Vec<_>>()}));
        for (role, text) in chat.iter().rev().take(16).rev() {
            if text.trim().is_empty() {
                continue;
            }
            agent.messages.push(json!({"role": role, "content": [{"type": "text", "text": text}]}));
        }
        api::repair(&mut agent.messages);
    }
    while !agent.quit {
        let msg = match agent.later.pop_front() {
            Some(t) => Incoming::Task(t),
            None => match agent.rx.recv() {
                Ok(m) => m,
                Err(_) => break,
            },
        };
        match msg {
            Incoming::Quit => break,
            Incoming::User(text, board) if !text.trim().is_empty() => agent.run_turn(text, false, &board),
            Incoming::Task(text) => agent.run_turn(text, true, ""),
            Incoming::Reset => {
                memory::chat_clear();
                agent.messages.clear();
                agent.cancel.store(false, Ordering::SeqCst);
            }
            Incoming::Reload => {
                agent.cfg = AiConfig::load();
                agent.ready();
            }
            _ => {}
        }
    }
    // what it started ends with it: the browser window, programs in the background, connected services
    browser::shutdown();
    jobs::shutdown();
    mcp::shutdown();
    // let a learning call that is still running finish its writes
    if let Some(h) = agent.learning.take() {
        let _ = h.join();
    }
}
