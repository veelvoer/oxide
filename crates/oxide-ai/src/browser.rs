//! A real browser the assistant operates: any Chromium-based one, with a profile of its own, driven over the DevTools protocol
//! through a pipe (nothing listens on the network). The user sees the window and can take over: log in, solve a captcha.
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use crate::tools::{untrusted, ToolOutput};

const BROWSERS: &[&str] = &["chromium", "google-chrome-stable", "google-chrome", "chromium-browser", "brave", "brave-browser", "vivaldi-stable", "microsoft-edge-stable", "thorium-browser", "ungoogled-chromium"];
/// Characters of a page that go into one answer.
const PAGE: usize = 9_000;

pub fn definition() -> Value {
    json!({
        "name": "browser",
        "description": "A real browser window you operate, with its own profile that stays logged in. For everything on websites that fetch_url cannot do: pages that need JavaScript or a login, forms, bookings, orders, web apps (mail, calendar, shops, maps, documents). `open` gives the page as text in which everything usable has a number, e.g. [12] button \"Add to cart\"; use the numbers with click, type and choose. Every action answers with the page as it is afterwards. Numbers change with every answer: use the newest. When a login, captcha or payment detail is needed, use the ask tool to let the user do it in the window, never ask for a password in the chat.",
        "input_schema": {"type": "object", "properties": {
            "op": {"type": "string", "enum": ["open", "read", "click", "type", "choose", "key", "scroll", "back", "forward", "tabs", "tab", "new_tab", "close_tab", "screenshot", "click_at", "upload", "wait", "close", "install"],
                "description": "read: the page again (`from` = character position for the next part of a long page). type: text into field `n` (replaces what is there; enter=true submits). choose: option `text` of select `n`. key: press e.g. Enter, Escape, ArrowDown, Tab. scroll: `dy` pixels. tab: go to tab `n`. click_at: `x`,`y` in screenshot pixels, for things without a number. upload: file `path` into file field `n`. wait: up to `seconds` until `text` is on the page."},
            "url": {"type": "string"}, "n": {"type": "integer"}, "text": {"type": "string"}, "enter": {"type": "boolean"}, "key": {"type": "string"},
            "dy": {"type": "number"}, "x": {"type": "number"}, "y": {"type": "number"}, "path": {"type": "string"}, "seconds": {"type": "number"}, "from": {"type": "integer"}
        }, "required": ["op"], "additionalProperties": false}
    })
}

type Waiting = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

struct Browser {
    child: Child,
    stdin: ChildStdin,
    waiting: Waiting,
    next: u64,
    /// the tab in use: (target, session)
    tab: Option<(String, String)>,
    /// what a page asked with alert/confirm/prompt since the last answer
    dialogs: Arc<Mutex<Vec<(String, String)>>>,
    downloads: Arc<Mutex<Vec<String>>>,
}

static BROWSER: Mutex<Option<Browser>> = Mutex::new(None);

fn find() -> Option<std::path::PathBuf> {
    if let Some(b) = std::env::var_os("OXIDE_AI_BROWSER") {
        return Some(b.into());
    }
    BROWSERS.iter().find_map(|b| crate::tools::on_path(b)).or_else(own)
}

// ---- its own browser: on a computer without a Chromium-based one (only Firefox) it gets Google's "Chrome for Testing", in a folder
// of its own, without administrator rights
const VERSIONS: &str = "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";
const FROM: &str = "https://storage.googleapis.com/chrome-for-testing-public/";

fn own_dir() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| crate::tools::expand_home("~/.local/share").into());
    base.join("oxide/browser")
}

fn own() -> Option<std::path::PathBuf> {
    let (dir, next) = (own_dir(), own_dir().with_extension("next"));
    // a newer one was fetched while the last one was in use
    if next.join("ready").exists() {
        let old = dir.with_extension("old");
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::rename(&dir, &old);
        let _ = std::fs::rename(&next, &dir);
        let _ = std::fs::remove_dir_all(&old);
    }
    Some(dir.join("chrome-linux64/chrome")).filter(|p| p.is_file() && dir.join("ready").exists())
}

/// Fetch it into `<dir>.next`; it is moved into place when it is used next.
fn fetch_own() -> Result<String, String> {
    if !cfg!(target_arch = "x86_64") {
        return Err("there is no ready browser for this processor; install the package `chromium`".into());
    }
    let net = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).build();
    let v: Value = net.get(VERSIONS).call().map_err(|e| format!("the browser could not be looked up: {e}"))?.into_json().map_err(|e| e.to_string())?;
    let stable = &v["channels"]["Stable"];
    let version = stable["version"].as_str().unwrap_or("?").to_string();
    let url = stable["downloads"]["chrome"].as_array().and_then(|l| l.iter().find(|d| d["platform"] == "linux64")).and_then(|d| d["url"].as_str()).filter(|u| u.starts_with(FROM)).ok_or("the browser's address was not found")?.to_string();
    let dir = own_dir().with_extension("next");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let zip = dir.join("chrome.zip");
    let r = (|| {
        let resp = net.get(&url).call().map_err(|e| format!("the download failed: {e}"))?;
        let size: u64 = resp.header("content-length").and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut f = std::fs::File::create(&zip).map_err(|e| e.to_string())?;
        let got = std::io::copy(&mut resp.into_reader(), &mut f).map_err(|e| format!("the download stopped: {e}"))?;
        if size > 0 && got != size {
            return Err("the download is not complete".to_string());
        }
        let (z, d) = (zip.display().to_string(), dir.display().to_string());
        let unpacked = [("unzip", vec!["-q", &z, "-d", &d]), ("bsdtar", vec!["-xf", &z, "-C", &d])].iter().any(|(bin, args)| crate::tools::on_path(bin).is_some() && Command::new(bin).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()));
        if !unpacked || !dir.join("chrome-linux64/chrome").is_file() {
            return Err("it could not be unpacked (install `unzip`)".to_string());
        }
        let _ = std::fs::remove_file(&zip);
        std::fs::write(dir.join("ready"), &version).map_err(|e| e.to_string())
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(version)
}

/// An old browser is not safe on the web: after two weeks a new one is fetched in the background, for the next time.
fn renew_own() {
    let old = std::fs::metadata(own_dir().join("ready")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(14 * 86400));
    if old && !own_dir().with_extension("next").exists() {
        std::thread::spawn(|| {
            let _ = fetch_own();
        });
    }
}

fn profile_dir() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| crate::tools::expand_home("~/.local/share").into());
    base.join("oxide/ai-browser")
}

impl Browser {
    fn start() -> Result<Self, String> {
        let bin = find().ok_or("There is no browser here that you can operate (Firefox cannot be). Call browser with op install: the user is asked, then you get one of your own in under a minute. After that go on with what you were doing.")?;
        let dir = profile_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // logins live here
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        // the browser reads commands from descriptor 3 and answers on 4: the shell moves our two pipes there
        let mut c = Command::new("sh");
        c.args(["-c", "exec \"$@\" 3<&0 4>&1 </dev/null >/dev/null 2>&1", "sh"]).arg(&bin);
        c.arg("--remote-debugging-pipe").arg(format!("--user-data-dir={}", dir.display()));
        c.args(["--no-first-run", "--no-default-browser-check", "--hide-crash-restore-bubble", "--disable-session-crashed-bubble", "--ozone-platform-hint=auto"]);
        if let Some(extra) = std::env::var_os("OXIDE_AI_BROWSER_ARGS") {
            c.args(extra.to_string_lossy().split_whitespace());
        }
        c.arg("about:blank").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        crate::tools::scrub_env(&mut c);
        let mut child = c.spawn().map_err(|e| format!("cannot start {}: {e}", bin.display()))?;
        let (stdin, stdout) = (child.stdin.take().ok_or("no pipe")?, child.stdout.take().ok_or("no pipe")?);
        let waiting: Waiting = Default::default();
        let dialogs: Arc<Mutex<Vec<(String, String)>>> = Default::default();
        let downloads: Arc<Mutex<Vec<String>>> = Default::default();
        let (w, d, dl) = (waiting.clone(), dialogs.clone(), downloads.clone());
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            let mut buf = vec![];
            while r.read_until(0, &mut buf).is_ok_and(|n| n > 0) {
                if buf.last() == Some(&0) {
                    buf.pop();
                }
                if let Ok(v) = serde_json::from_slice::<Value>(&buf) {
                    match (v["id"].as_u64(), v["method"].as_str()) {
                        (Some(id), _) => {
                            if let Some(tx) = w.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
                                let _ = tx.send(v);
                            }
                        }
                        (None, Some("Page.javascriptDialogOpening")) => {
                            let p = &v["params"];
                            d.lock().unwrap_or_else(|e| e.into_inner()).push((v["sessionId"].as_str().unwrap_or("").into(), format!("{}: {}", p["type"].as_str().unwrap_or(""), p["message"].as_str().unwrap_or(""))));
                        }
                        (None, Some("Browser.downloadWillBegin")) => {
                            dl.lock().unwrap_or_else(|e| e.into_inner()).push(v["params"]["suggestedFilename"].as_str().unwrap_or("a file").into());
                        }
                        _ => {}
                    }
                }
                buf.clear();
            }
            // gone: nobody waits for ever
            w.lock().unwrap_or_else(|e| e.into_inner()).clear();
        });
        let mut b = Self { child, stdin, waiting, next: 1, tab: None, dialogs, downloads };
        b.send(None, "Target.setDiscoverTargets", json!({"discover": true}))?;
        let to = crate::tools::downloads_dir();
        let _ = std::fs::create_dir_all(&to);
        let _ = b.send(None, "Browser.setDownloadBehavior", json!({"behavior": "allow", "downloadPath": to, "eventsEnabled": true}));
        Ok(b)
    }

    fn send(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
        self.send_for(session, method, params, Duration::from_secs(30))
    }

    fn send_for(&mut self, session: Option<&str>, method: &str, params: Value, wait: Duration) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        let mut m = json!({"id": id, "method": method, "params": params});
        if let Some(s) = session {
            m["sessionId"] = json!(s);
        }
        let (tx, rx) = channel();
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        let mut bytes = m.to_string().into_bytes();
        bytes.push(0);
        self.stdin.write_all(&bytes).and_then(|_| self.stdin.flush()).map_err(|_| "the browser window was closed".to_string())?;
        let v = rx.recv_timeout(wait).map_err(|e| {
            self.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            if matches!(e, std::sync::mpsc::RecvTimeoutError::Timeout) { format!("the browser did not answer ({method})") } else { "the browser window was closed".into() }
        })?;
        match v["error"]["message"].as_str() {
            Some(e) => Err(e.to_string()),
            None => Ok(v["result"].clone()),
        }
    }

    fn pages(&mut self) -> Result<Vec<(String, String, String)>, String> {
        let v = self.send(None, "Target.getTargets", json!({}))?;
        Ok(v["targetInfos"].as_array().into_iter().flatten().filter(|t| t["type"] == "page").map(|t| {
            let s = |k: &str| t[k].as_str().unwrap_or("").to_string();
            (s("targetId"), s("title"), s("url"))
        }).collect())
    }

    fn attach(&mut self, target: &str) -> Result<String, String> {
        if let Some((t, s)) = &self.tab {
            if t == target {
                return Ok(s.clone());
            }
        }
        let v = self.send(None, "Target.attachToTarget", json!({"targetId": target, "flatten": true}))?;
        let s = v["sessionId"].as_str().ok_or("cannot use this tab")?.to_string();
        self.send(Some(&s), "Page.enable", json!({}))?;
        let _ = self.send(None, "Target.activateTarget", json!({"targetId": target}));
        self.tab = Some((target.into(), s.clone()));
        Ok(s)
    }

    /// The session of the tab in use; when it was closed, another one, or a new one.
    fn session(&mut self) -> Result<String, String> {
        let pages = self.pages()?;
        let target = match &self.tab {
            Some((t, _)) if pages.iter().any(|p| &p.0 == t) => t.clone(),
            _ => {
                self.tab = None;
                match pages.last() {
                    Some(p) => p.0.clone(),
                    None => self.send(None, "Target.createTarget", json!({"url": "about:blank"}))?["targetId"].as_str().unwrap_or("").to_string(),
                }
            }
        };
        self.attach(&target)
    }

    fn eval(&mut self, js: &str) -> Result<Value, String> {
        let s = self.session()?;
        let v = self.send(Some(&s), "Runtime.evaluate", json!({"expression": js, "returnByValue": true, "awaitPromise": true, "userGesture": true}))?;
        if v["exceptionDetails"].is_object() {
            return Err(v["exceptionDetails"]["exception"]["description"].as_str().or(v["exceptionDetails"]["text"].as_str()).unwrap_or("script error").lines().next().unwrap_or("").to_string());
        }
        Ok(v["result"]["value"].clone())
    }

    /// Dialogs of the page are answered (with yes for a question the assistant caused) so that they do not block it.
    fn dialogs(&mut self) -> String {
        let list = std::mem::take(&mut *self.dialogs.lock().unwrap_or_else(|e| e.into_inner()));
        let mut said = String::new();
        for (s, text) in list {
            let _ = self.send_for(Some(&s), "Page.handleJavaScriptDialog", json!({"accept": !text.starts_with("beforeunload") || self.tab.is_some()}), Duration::from_secs(5));
            said.push_str(&format!("The page asked ({text}); answered OK.\n"));
        }
        said
    }

    /// Wait until the page is loaded and quiet for a moment.
    fn settle(&mut self) -> String {
        let end = Instant::now() + Duration::from_secs(12);
        let mut said = String::new();
        let (mut quiet, mut last) = (0, -1i64);
        std::thread::sleep(Duration::from_millis(250));
        while Instant::now() < end && quiet < 2 {
            said.push_str(&self.dialogs());
            match self.eval("document.readyState === 'loading' ? -2 : (document.body ? document.body.innerText.length + document.querySelectorAll('*').length : 0)") {
                Ok(v) => {
                    let n = v.as_i64().unwrap_or(-3);
                    quiet = if n >= 0 && n == last { quiet + 1 } else { 0 };
                    last = n;
                }
                // in between two pages
                Err(_) => quiet = 0,
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        said
    }

    fn page(&mut self, from: usize) -> Result<String, String> {
        let js = format!("({})({PAGE}, {from})", include_str!("snapshot.js").trim());
        let v: Value = serde_json::from_str(self.eval(&js)?.as_str().unwrap_or("{}")).unwrap_or_default();
        let total = v["total"].as_u64().unwrap_or(0) as usize;
        let mut s = format!("{}\n{}\n\n{}", v["title"].as_str().unwrap_or(""), v["url"].as_str().unwrap_or(""), v["text"].as_str().unwrap_or(""));
        if from + PAGE < total {
            s.push_str(&format!("\n\n(there is more: read with from={})", from + PAGE));
        } else if v["h"].as_i64().unwrap_or(0) > v["y"].as_i64().unwrap_or(0) + 50 && total < 400 {
            s.push_str("\n\n(the page goes on below: scroll)");
        }
        Ok(s)
    }

    /// Scroll element `n` into view and give the middle of it; None when something lies over it.
    fn spot(&mut self, n: i64) -> Result<Option<(f64, f64)>, String> {
        let v = self.eval(&format!(
            "(() => {{ const e = (window.__ox || [])[{n}]; if (!e || !e.isConnected) return 'gone'; e.scrollIntoView({{block: 'center', inline: 'center', behavior: 'instant'}});
               let r = e.getClientRects()[0] || e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
               const top = e.getRootNode().elementFromPoint ? e.getRootNode().elementFromPoint(x, y) : null, free = top && (top === e || e.contains(top) || top.contains(e));
               for (let w = e.ownerDocument.defaultView; w !== window && w.frameElement; w = w.parent) {{ const f = w.frameElement.getBoundingClientRect(); x += f.x; y += f.y; }}
               return free ? [x, y] : 'covered'; }})()"
        ))?;
        match v.as_str() {
            Some("gone") => Err(format!("there is no [{n}] any more: the page changed, look at the newest numbers (op read)")),
            Some(_) => Ok(None),
            None => Ok(v[0].as_f64().zip(v[1].as_f64())),
        }
    }

    fn click_at(&mut self, x: f64, y: f64) -> Result<(), String> {
        let s = self.session()?;
        for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
            // a dialog that opens on the click holds back the answer: not an error
            let r = self.send_for(Some(&s), "Input.dispatchMouseEvent", json!({"type": kind, "x": x, "y": y, "button": if kind == "mouseMoved" { "none" } else { "left" }, "buttons": buttons, "clickCount": 1}), Duration::from_secs(3));
            if r.is_err() && self.dialogs.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
                r?;
            }
        }
        Ok(())
    }

    fn click(&mut self, n: i64) -> Result<(), String> {
        match self.spot(n)? {
            Some((x, y)) => self.click_at(x, y),
            None => self.eval(&format!("window.__ox[{n}].click()")).map(|_| ()),
        }
    }

    fn key(&mut self, name: &str) -> Result<(), String> {
        let (key, code, text) = match name.to_ascii_lowercase().as_str() {
            "enter" | "return" => ("Enter", 13, "\r"),
            "escape" | "esc" => ("Escape", 27, ""),
            "tab" => ("Tab", 9, ""),
            "backspace" => ("Backspace", 8, ""),
            "delete" => ("Delete", 46, ""),
            "arrowdown" | "down" => ("ArrowDown", 40, ""),
            "arrowup" | "up" => ("ArrowUp", 38, ""),
            "arrowleft" | "left" => ("ArrowLeft", 37, ""),
            "arrowright" | "right" => ("ArrowRight", 39, ""),
            "pagedown" => ("PageDown", 34, ""),
            "pageup" => ("PageUp", 33, ""),
            "home" => ("Home", 36, ""),
            "end" => ("End", 35, ""),
            "space" | " " => (" ", 32, " "),
            other => return Err(format!("unknown key {other:?}")),
        };
        let s = self.session()?;
        let mut down = json!({"type": if text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": key, "code": if key == " " { "Space" } else { key }, "windowsVirtualKeyCode": code});
        if !text.is_empty() {
            down["text"] = json!(text);
        }
        self.send(Some(&s), "Input.dispatchKeyEvent", down)?;
        self.send(Some(&s), "Input.dispatchKeyEvent", json!({"type": "keyUp", "key": key, "windowsVirtualKeyCode": code})).map(|_| ())
    }

    fn picture(&mut self) -> Result<String, String> {
        let s = self.session()?;
        // in CSS pixels, so that click_at uses the same numbers
        let m = self.send(Some(&s), "Page.getLayoutMetrics", json!({}))?;
        let v = &m["cssVisualViewport"];
        let (w, h) = (v["clientWidth"].as_f64().unwrap_or(1280.0), v["clientHeight"].as_f64().unwrap_or(800.0));
        let ratio = self.eval("devicePixelRatio")?.as_f64().unwrap_or(1.0).max(0.1);
        let r = self.send(Some(&s), "Page.captureScreenshot", json!({"format": "png", "clip": {"x": v["pageX"].as_f64().unwrap_or(0.0), "y": v["pageY"].as_f64().unwrap_or(0.0), "width": w, "height": h, "scale": 1.0 / ratio}}))?;
        r["data"].as_str().map(str::to_string).ok_or_else(|| "no picture".into())
    }
}

pub fn shutdown() {
    *BROWSER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.send_for(None, "Browser.close", json!({}), Duration::from_secs(3));
        // it writes its cookies (the logins) while it closes: give it a moment before it is ended the hard way
        for _ in 0..40 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The address `open` really goes to; None when it is not one the assistant may open.
pub fn web_url(url: &str) -> Option<String> {
    let u = url.trim();
    let low = u.to_ascii_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") {
        return Some(u.to_string());
    }
    // file:, chrome:, javascript:, data: ... are not websites ("localhost:8080" and "example.com:443" are)
    if let Some((scheme, rest)) = low.split_once(':') {
        if !scheme.contains('.') && !rest.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
    }
    (!u.is_empty() && !u.contains(char::is_whitespace)).then(|| format!("https://{u}"))
}

/// Words on a button that spend money, tell somebody something or cannot be undone.
const FINAL_WORDS: &[&str] = &[
    "buy", "pay", "order", "purchase", "checkout", "check out", "subscribe", "book now", "reserve", "donate", "send", "submit", "post", "publish", "tweet", "reply", "delete", "remove", "cancel",
    "confirm", "transfer", "sign up", "register", "accept offer", "koop", "kopen", "betaal", "betal", "bestel", "afrekenen", "verstuur", "verzend", "verwijder", "bevestig", "boek", "plaats", "schrijf in", "acheter", "payer",
    "commander", "envoyer", "supprimer", "kaufen", "bezahlen", "bestellen", "senden", "löschen", "buchen",
];

pub fn is_final(label: &str) -> bool {
    let l = label.to_lowercase();
    // a menu entry or a heading can hold such a word in a long text; a button that does it is short
    l.chars().count() <= 60 && FINAL_WORDS.iter().any(|w| l.contains(w))
}

/// What a browser action needs the user's word for: (key it is remembered under for this request, text, high risk).
/// Reading is free once the site is allowed; the last step (buy, send, delete) is asked every time.
pub fn gate(input: &Value) -> Option<(String, String, bool)> {
    let op = input["op"].as_str().unwrap_or("");
    match op {
        "open" | "new_tab" => {
            let url = web_url(input["url"].as_str()?)?;
            let Some(host) = crate::tools::url_host(&url.to_ascii_lowercase()) else { return Some((String::new(), format!("Open {url}"), true)) };
            if crate::tools::host_is_internal(&host) {
                return Some((format!("internal:{host}"), format!("Open {url} (a device in your own network) in the assistant's browser"), true));
            }
            Some((format!("site:{host}"), format!("Use the website {host}: {url}"), false))
        }
        "click" | "key" | "type" | "click_at" | "upload" => {
            let mut g = BROWSER.lock().unwrap_or_else(|e| e.into_inner());
            let b = g.as_mut()?;
            let n = input["n"].as_i64().unwrap_or(-1);
            let js = format!(
                "(() => {{ const e = (window.__ox || [])[{n}] || document.activeElement, f = e && e.form; const t = x => x ? (x.innerText || x.value || x.getAttribute('aria-label') || x.title || '') : '';
                   return JSON.stringify([location.hostname, t(e), f ? t(f.querySelector('[type=submit], button:not([type=button])')) : '']); }})()"
            );
            let v: Value = b.eval(&js).ok().and_then(|v| serde_json::from_str(v.as_str().unwrap_or("")).ok()).unwrap_or_default();
            let (host, label, submit) = (v[0].as_str().unwrap_or("?"), v[1].as_str().unwrap_or(""), v[2].as_str().unwrap_or(""));
            if op == "upload" {
                return Some((String::new(), format!("Upload {} to {host}", input["path"].as_str().unwrap_or("?")), true));
            }
            // Enter in a form does what its button does
            let enter = op == "type" && input["enter"].as_bool().unwrap_or(false) || op == "key" && input["key"].as_str().is_some_and(|k| k.eq_ignore_ascii_case("enter"));
            let what = if enter { submit } else { label };
            if (op == "click" || enter) && is_final(what) {
                return Some((String::new(), format!("Press \"{}\" on {host}", what.trim().chars().take(80).collect::<String>()), true));
            }
            // where a picture is clicked cannot be told
            if op == "click_at" {
                return Some((format!("site:{host}"), format!("Click in the page of {host}"), false));
            }
            Some((format!("site:{host}"), format!("Use the website {host}"), false))
        }
        "install" => Some((String::new(), "Download a browser for the assistant (Chrome for Testing from Google, about 170 MB, in your home folder)".into(), false)),
        _ => None,
    }
}

pub fn execute(input: &Value) -> ToolOutput {
    let mut g = BROWSER.lock().unwrap_or_else(|e| e.into_inner());
    let op = input["op"].as_str().unwrap_or("");
    if op == "close" {
        *g = None;
        return ToolOutput::ok("closed");
    }
    if op == "install" {
        if let Some(p) = find() {
            return ToolOutput::ok(format!("there is a browser already: {}", p.display()));
        }
        return match fetch_own() {
            Ok(v) => ToolOutput::ok(format!("installed (version {v}); go on with op open")),
            Err(e) => ToolOutput::err(e),
        };
    }
    // the user closed the window: start again
    if g.as_mut().is_some_and(|b| b.child.try_wait().ok().flatten().is_some() || b.send_for(None, "Browser.getVersion", json!({}), Duration::from_secs(5)).is_err()) {
        *g = None;
    }
    if g.is_none() {
        if !matches!(op, "open" | "new_tab") {
            return ToolOutput::err("the browser is not open: start with op open and a url");
        }
        match Browser::start() {
            Ok(b) => {
                *g = Some(b);
                renew_own();
            }
            Err(e) => return ToolOutput::err(e),
        }
    }
    let Some(b) = g.as_mut() else { return ToolOutput::err("no browser") };
    match run(b, op, input) {
        Ok(o) => o,
        Err(e) => {
            if e.contains("window was closed") {
                *g = None;
            }
            ToolOutput::err(e)
        }
    }
}

fn run(b: &mut Browser, op: &str, input: &Value) -> Result<ToolOutput, String> {
    let n = || input["n"].as_i64().ok_or("which one? give `n`, the number in brackets".to_string());
    let text = input["text"].as_str().unwrap_or("");
    let before: Vec<String> = b.pages()?.into_iter().map(|p| p.0).collect();
    match op {
        "open" | "new_tab" => {
            let url = web_url(input["url"].as_str().unwrap_or("")).ok_or("give a web address (http or https)")?;
            if op == "new_tab" {
                let t = b.send(None, "Target.createTarget", json!({"url": "about:blank"}))?["targetId"].as_str().unwrap_or("").to_string();
                b.attach(&t)?;
            }
            let s = b.session()?;
            let r = b.send_for(Some(&s), "Page.navigate", json!({"url": url}), Duration::from_secs(45))?;
            if let Some(e) = r["errorText"].as_str().filter(|e| !e.is_empty() && *e != "net::ERR_ABORTED") {
                return Err(format!("{url}: {e}"));
            }
        }
        "read" => return Ok(ToolOutput::ok(untrusted("web page", &b.page(input["from"].as_u64().unwrap_or(0) as usize)?))),
        "click" => b.click(n()?)?,
        "type" => {
            let n = n()?;
            b.spot(n)?;
            b.eval(&format!(
                "(() => {{ const e = window.__ox[{n}]; e.focus(); if (e.select) e.select(); else {{ const r = document.createRange(); r.selectNodeContents(e); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }} }})()"
            ))?;
            let s = b.session()?;
            if text.is_empty() {
                b.key("Backspace")?;
            } else {
                b.send(Some(&s), "Input.insertText", json!({"text": text}))?;
            }
            if input["enter"].as_bool().unwrap_or(false) {
                b.key("Enter")?;
            }
        }
        "choose" => {
            let ok = b.eval(&format!(
                "(() => {{ const e = (window.__ox || [])[{}]; if (!e || !e.options) return 'this is not a list to choose from: click it instead'; const w = {}.toLowerCase().trim();
                   const o = Array.from(e.options), f = o.find(x => x.text.toLowerCase().trim() === w) || o.find(x => x.text.toLowerCase().includes(w)); if (!f) return 'no such choice';
                   e.value = f.value; f.selected = true; e.dispatchEvent(new Event('input', {{bubbles: true}})); e.dispatchEvent(new Event('change', {{bubbles: true}})); return ''; }})()",
                n()?,
                json!(text)
            ))?;
            if let Some(e) = ok.as_str().filter(|e| !e.is_empty()) {
                return Err(e.into());
            }
        }
        "key" => b.key(input["key"].as_str().unwrap_or("Enter"))?,
        "scroll" => {
            b.eval(&format!("window.scrollBy(0, {})", input["dy"].as_f64().unwrap_or(600.0)))?;
        }
        "back" => {
            b.eval("history.back()")?;
        }
        "forward" => {
            b.eval("history.forward()")?;
        }
        "tabs" | "tab" | "close_tab" => {
            let pages = b.pages()?;
            if op == "tabs" {
                let cur = b.tab.as_ref().map(|t| t.0.clone());
                let list: Vec<String> = pages.iter().enumerate().map(|(i, p)| format!("{i}: {} ({}){}", p.1, p.2, if cur.as_ref() == Some(&p.0) { " <- in use" } else { "" })).collect();
                return Ok(ToolOutput::ok(untrusted("web page", &list.join("\n"))));
            }
            let t = match input["n"].as_u64() {
                Some(i) => pages.get(i as usize).ok_or("no such tab")?.0.clone(),
                None => b.tab.as_ref().ok_or("which tab?")?.0.clone(),
            };
            if op == "close_tab" {
                b.send(None, "Target.closeTarget", json!({"targetId": t}))?;
                b.tab = None;
            } else {
                b.attach(&t)?;
            }
        }
        "screenshot" => {
            let p = b.picture()?;
            return Ok(ToolOutput::image("The page as it looks. For click_at use the pixels of this picture.", p, "image/png"));
        }
        "click_at" => b.click_at(input["x"].as_f64().ok_or("x?")?, input["y"].as_f64().ok_or("y?")?)?,
        "upload" => {
            let path = crate::tools::expand_home(input["path"].as_str().unwrap_or(""));
            if !std::path::Path::new(&path).is_file() {
                return Err(format!("no such file: {path}"));
            }
            let s = b.session()?;
            let o = b.send(Some(&s), "Runtime.evaluate", json!({"expression": format!("window.__ox[{}]", n()?)}))?;
            let id = o["result"]["objectId"].as_str().ok_or("no such field")?.to_string();
            b.send(Some(&s), "DOM.setFileInputFiles", json!({"files": [path], "objectId": id}))?;
        }
        "wait" => {
            let end = Instant::now() + Duration::from_secs_f64(input["seconds"].as_f64().unwrap_or(10.0).clamp(0.5, 60.0));
            let js = format!("document.body && document.body.innerText.toLowerCase().includes({}.toLowerCase())", json!(text));
            while Instant::now() < end && !(!text.is_empty() && b.eval(&js).is_ok_and(|v| v == true)) {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        other => return Err(format!("unknown op {other:?}")),
    }
    let mut said = b.settle();
    // a click can open a new tab: go there
    if matches!(op, "click" | "click_at" | "key" | "type") {
        if let Some(t) = b.pages()?.into_iter().map(|p| p.0).find(|t| !before.contains(t)) {
            b.attach(&t)?;
            said.push_str(&b.settle());
        }
    }
    let mut out = said;
    for f in std::mem::take(&mut *b.downloads.lock().unwrap_or_else(|e| e.into_inner())) {
        out.push_str(&format!("Downloading {f} to {}\n", crate::tools::downloads_dir().display()));
    }
    out.push_str(&untrusted("web page", &b.page(0)?));
    Ok(ToolOutput::ok(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_websites() {
        assert_eq!(web_url("example.com/a").as_deref(), Some("https://example.com/a"));
        assert_eq!(web_url("example.com:8080").as_deref(), Some("https://example.com:8080"));
        assert_eq!(web_url(" HTTP://x.org ").as_deref(), Some("HTTP://x.org"));
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "chrome://settings", "data:text/html,x", "view-source:https://x", ""] {
            assert_eq!(web_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_last_step_is_asked() {
        for yes in ["Buy now", "Place order", "Bestelling plaatsen", "SEND", "Delete account", "Nu betalen"] {
            assert!(is_final(yes), "{yes}");
        }
        for no in ["Search", "Next page", "Add to cart", "Menu", ""] {
            assert!(!is_final(no), "{no}");
        }
        let v = json!({"op": "open", "url": "http://192.168.1.1/admin"});
        assert!(gate(&v).is_some_and(|g| g.2));
        assert!(gate(&json!({"op": "open", "url": "https://example.org"})).is_some_and(|g| !g.2 && g.0 == "site:example.org"));
        assert!(gate(&json!({"op": "read"})).is_none());
    }
}
