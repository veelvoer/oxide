//! Other programs and services as tools: MCP servers (Home Assistant, Spotify, GitHub, databases, ...) that run on this computer and
//! talk over stdin / stdout. The list is ai-mcp.json, in the format every MCP program documents:
//! {"mcpServers": {"home": {"command": "npx", "args": ["-y", "..."], "env": {"TOKEN": "..."}}}}
use std::{
    collections::{BTreeMap, HashMap},
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::{untrusted, ToolOutput};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerCfg {
    pub command: String,
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpFile {
    #[serde(rename = "mcpServers")]
    pub servers: BTreeMap<String, ServerCfg>,
}

fn path() -> PathBuf {
    oxide_config::ai::path().with_file_name("ai-mcp.json")
}

pub fn load() -> McpFile {
    std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(f: &McpFile) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    // tokens can be in it
    let mut o = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path())?;
    o.write_all(serde_json::to_string_pretty(f).unwrap_or_default().as_bytes())
}

struct Server {
    cfg: ServerCfg,
    child: Child,
    stdin: ChildStdin,
    waiting: Arc<Mutex<HashMap<u64, Sender<Value>>>>,
    next: u64,
    /// our name for a tool -> (its own name, read only)
    tools: BTreeMap<String, (String, bool)>,
    defs: Vec<Value>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct State {
    running: BTreeMap<String, Server>,
    /// why one does not run (not tried again until its settings change)
    broken: BTreeMap<String, (ServerCfg, String)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// A name the API accepts: letters, digits, _ and -, at most 64.
fn tool_name(server: &str, tool: &str) -> String {
    let clean = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect::<String>();
    format!("mcp_{}_{}", clean(server), clean(tool)).chars().take(64).collect()
}

impl Server {
    fn start(name: &str, cfg: &ServerCfg) -> Result<Self, String> {
        let mut c = Command::new(&cfg.command);
        c.args(&cfg.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).current_dir(std::env::var("HOME").unwrap_or_else(|_| "/".into()));
        crate::tools::scrub_env(&mut c);
        c.envs(&cfg.env);
        let mut child = c.spawn().map_err(|e| format!("cannot start {}: {e}", cfg.command))?;
        let (stdin, stdout) = (child.stdin.take().ok_or("no pipe")?, child.stdout.take().ok_or("no pipe")?);
        let waiting: Arc<Mutex<HashMap<u64, Sender<Value>>>> = Default::default();
        let w = waiting.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                if v["method"].is_null() {
                    if let Some(tx) = v["id"].as_u64().and_then(|id| w.lock().unwrap_or_else(|e| e.into_inner()).remove(&id)) {
                        let _ = tx.send(v);
                    }
                }
            }
            w.lock().unwrap_or_else(|e| e.into_inner()).clear();
        });
        let mut s = Self { cfg: cfg.clone(), child, stdin, waiting, next: 0, tools: BTreeMap::new(), defs: vec![] };
        // the first start may download it (npx, uvx)
        s.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "oxide-ai", "version": env!("CARGO_PKG_VERSION")}}), Duration::from_secs(90))?;
        s.write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        let mut cursor = Value::Null;
        for _ in 0..10 {
            let r = s.request("tools/list", if cursor.is_string() { json!({"cursor": cursor}) } else { json!({}) }, Duration::from_secs(30))?;
            for t in r["tools"].as_array().into_iter().flatten() {
                let Some(own) = t["name"].as_str() else { continue };
                let ours = tool_name(name, own);
                let mut schema = t["inputSchema"].clone();
                if schema["type"] != "object" {
                    schema = json!({"type": "object", "properties": {}});
                }
                s.defs.push(json!({"name": ours, "description": format!("[{name}] {}", t["description"].as_str().unwrap_or("").chars().take(1000).collect::<String>()), "input_schema": schema}));
                s.tools.insert(ours, (own.into(), t["annotations"]["readOnlyHint"] == true));
            }
            cursor = r["nextCursor"].clone();
            if !cursor.is_string() {
                break;
            }
        }
        Ok(s)
    }

    fn write(&mut self, v: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{v}").and_then(|_| self.stdin.flush()).map_err(|_| "it has stopped".to_string())
    }

    fn request(&mut self, method: &str, params: Value, wait: Duration) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        let (tx, rx) = channel();
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let v = rx.recv_timeout(wait).map_err(|e| match e {
            std::sync::mpsc::RecvTimeoutError::Timeout => format!("no answer to {method}"),
            _ => "it has stopped".to_string(),
        })?;
        match v["error"]["message"].as_str() {
            Some(e) => Err(e.into()),
            None => Ok(v["result"].clone()),
        }
    }
}

/// Start what is in the list and not running, stop what was removed or changed.
fn sync(st: &mut State) {
    let want = load().servers;
    st.running.retain(|n, s| want.get(n) == Some(&s.cfg) && !s.cfg.disabled && matches!(s.child.try_wait(), Ok(None)));
    st.broken.retain(|n, (c, _)| want.get(n) == Some(c));
    for (name, cfg) in want {
        if cfg.disabled || st.running.contains_key(&name) || st.broken.contains_key(&name) {
            continue;
        }
        crate::emit(json!({"type": "status", "state": "connecting", "text": format!("Connecting to {name}...")}));
        match Server::start(&name, &cfg) {
            Ok(s) => {
                st.running.insert(name, s);
            }
            Err(e) => {
                crate::api::log(&format!("mcp {name}: {e}"));
                st.broken.insert(name, (cfg, e));
            }
        }
        crate::emit(json!({"type": "status", "text": ""}));
    }
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(STATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(State::default))
}

pub fn shutdown() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The tools of every connected service (called before each request to the model; quick when nothing changed).
pub fn definitions() -> Vec<Value> {
    if !path().exists() {
        return vec![];
    }
    with(|st| {
        sync(st);
        // more than this costs more attention than it gives
        st.running.values().flat_map(|s| s.defs.iter().cloned()).take(120).collect()
    })
}

pub fn is_tool(name: &str) -> bool {
    name.starts_with("mcp_")
}

pub fn read_only(name: &str) -> bool {
    with(|st| st.running.values().find_map(|s| s.tools.get(name)).is_some_and(|t| t.1))
}

pub fn call(name: &str, input: &Value) -> ToolOutput {
    with(|st| {
        let Some((server, s)) = st.running.iter_mut().find(|(_, s)| s.tools.contains_key(name)) else { return ToolOutput::err("this service is not connected any more") };
        let own = s.tools[name].0.clone();
        match s.request("tools/call", json!({"name": own, "arguments": input}), Duration::from_secs(300)) {
            Ok(r) => {
                let mut text = String::new();
                let mut image = None;
                for c in r["content"].as_array().into_iter().flatten() {
                    match c["type"].as_str() {
                        Some("text") => text.push_str(&format!("{}\n", c["text"].as_str().unwrap_or(""))),
                        Some("image") => image = c["data"].as_str().map(|d| (d.to_string(), c["mimeType"].as_str().unwrap_or("image/png").to_string())),
                        Some("resource") => text.push_str(&format!("{}\n", c["resource"]["text"].as_str().unwrap_or(""))),
                        _ => {}
                    }
                }
                if text.is_empty() && !r["structuredContent"].is_null() {
                    text = r["structuredContent"].to_string();
                }
                let said = untrusted(&format!("answer of {server}"), &crate::tools::cap(text));
                let ok = r["isError"] != true;
                match image {
                    Some((d, t)) if ok => ToolOutput::image(&said, d, &t),
                    _ => ToolOutput { ok, ..ToolOutput::ok(said) },
                }
            }
            Err(e) => ToolOutput::err(format!("{server}: {e}")),
        }
    })
}

pub fn definition() -> Value {
    json!({
        "name": "connect",
        "description": "Connect another program or service so that you get its tools: any MCP server, e.g. for Home Assistant, Spotify, GitHub, calendars, mail, databases, Blender. list shows them and what does not work; add starts one (find the right command on the web first; `env` holds its settings, let the user put secret tokens in themselves: ask for them with the ask tool, secret=true); remove. Its tools are there from your next step on.",
        "input_schema": {"type": "object", "properties": {
            "op": {"type": "string", "enum": ["list", "add", "remove"]}, "name": {"type": "string"}, "command": {"type": "string", "description": "the program, e.g. npx or uvx"},
            "args": {"type": "array", "items": {"type": "string"}}, "env": {"type": "object", "additionalProperties": {"type": "string"}}
        }, "required": ["op"], "additionalProperties": false}
    })
}

pub fn execute(input: &Value) -> ToolOutput {
    let name = input["name"].as_str().unwrap_or("").trim().to_string();
    match input["op"].as_str() {
        Some("list") => with(|st| {
            sync(st);
            let mut l: Vec<String> = st.running.iter().map(|(n, s)| format!("{n}: connected, {} tools ({})", s.defs.len(), s.tools.values().map(|t| t.0.as_str()).take(30).collect::<Vec<_>>().join(", "))).collect();
            l.extend(st.broken.iter().map(|(n, (_, e))| format!("{n}: does not work: {e}")));
            ToolOutput::ok(if l.is_empty() { "nothing connected".into() } else { l.join("\n") })
        }),
        Some("add") => {
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || name.len() > 24 {
                return ToolOutput::err("name: letters, digits, - and _, at most 24");
            }
            let Some(command) = input["command"].as_str().filter(|c| !c.is_empty()) else { return ToolOutput::err("missing command") };
            let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            let env = input["env"].as_object().map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
            let mut f = load();
            f.servers.insert(name.clone(), ServerCfg { command: command.into(), args: list(&input["args"]), env, disabled: false });
            if let Err(e) = save(&f) {
                return ToolOutput::err(format!("could not save: {e}"));
            }
            with(|st| {
                st.broken.remove(&name);
                sync(st);
                match (st.running.get(&name), st.broken.get(&name)) {
                    (Some(s), _) => ToolOutput::ok(format!("connected: {} tools ({})", s.defs.len(), s.tools.values().map(|t| t.0.as_str()).take(40).collect::<Vec<_>>().join(", "))),
                    (_, Some((_, e))) => ToolOutput::err(format!("saved, but it does not work: {e}")),
                    _ => ToolOutput::err("it did not start"),
                }
            })
        }
        Some("remove") => {
            let mut f = load();
            if f.servers.remove(&name).is_none() {
                return ToolOutput::err("no such service");
            }
            match save(&f) {
                Ok(()) => {
                    with(sync);
                    ToolOutput::ok("removed")
                }
                Err(e) => ToolOutput::err(e.to_string()),
            }
        }
        _ => ToolOutput::err("unknown op"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_api_takes() {
        assert_eq!(tool_name("home", "light.turn_on"), "mcp_home_light_turn_on");
        assert!(tool_name("a", &"x".repeat(100)).len() <= 64);
    }

    #[test]
    fn a_small_server() {
        let py = r#"
import sys, json
for l in sys.stdin:
    m = json.loads(l)
    if "id" not in m: continue
    r = {"initialize": {"capabilities": {}}, "tools/list": {"tools": [{"name": "add", "description": "adds", "inputSchema": {"type": "object"}, "annotations": {"readOnlyHint": True}}]}}.get(m["method"])
    if m["method"] == "tools/call":
        a = m["params"]["arguments"]; r = {"content": [{"type": "text", "text": str(a["x"] + a["y"])}]}
    print("a line that is not JSON"); print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}), flush=True)
"#;
        let cfg = ServerCfg { command: "python3".into(), args: vec!["-c".into(), py.into()], ..Default::default() };
        let s = Server::start("t", &cfg).unwrap();
        assert_eq!(s.defs[0]["name"], "mcp_t_add");
        with(|st| st.running.insert("t".into(), s));
        assert!(read_only("mcp_t_add"));
        let r = call("mcp_t_add", &json!({"x": 2, "y": 3}));
        assert!(r.ok && r.text.contains('5'), "{}", r.text);
        assert!(Server::start("x", &ServerCfg { command: "/nonexistent".into(), ..Default::default() }).is_err());
    }
}
