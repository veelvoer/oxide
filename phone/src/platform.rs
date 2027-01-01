//! What the phone itself provides: system bar insets, the system colors (Material You), dark mode, full screen,
//! haptics, small HTTP requests and installing updates. On Android through the Java part (OxideActivity), on the
//! desktop test build with simple stand-ins.

#[cfg(target_os = "android")]
mod imp {
    use jni::{
        objects::{JIntArray, JObject, JString, JValue},
        JNIEnv, JavaVM,
    };
    use std::sync::OnceLock;

    static APP: OnceLock<android_activity::AndroidApp> = OnceLock::new();

    pub fn init(app: &android_activity::AndroidApp) {
        let _ = APP.set(app.clone());
    }

    fn call<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
        let app = APP.get()?;
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread_permanently().ok()?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        // this thread never returns to Java, so its local references have to be freed here
        let r = env.with_local_frame(16, |env| f(env, &activity));
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
            return None;
        }
        r.ok()
    }

    fn ints(env: &mut JNIEnv, obj: JObject) -> jni::errors::Result<Vec<i32>> {
        let arr = JIntArray::from(obj);
        let n = env.get_array_length(&arr)? as usize;
        let mut v = vec![0i32; n];
        env.get_int_array_region(&arr, 0, &mut v)?;
        Ok(v)
    }

    fn string(env: &mut JNIEnv, obj: JObject) -> jni::errors::Result<String> {
        let s = JString::from(obj);
        let text: String = env.get_string(&s)?.into();
        Ok(text)
    }

    pub fn insets() -> [i32; 5] {
        call(|env, a| {
            let o = env.call_method(a, "getInsets", "()[I", &[])?.l()?;
            ints(env, o)
        })
        .and_then(|v| v.try_into().ok())
        .unwrap_or([0; 5])
    }

    pub fn dark() -> Option<bool> {
        call(|env, a| env.call_method(a, "isDark", "()Z", &[])?.z())
    }

    /// Settings pages ask every frame; the answers come from system services (binder), so look once a second.
    fn cached(slot: &std::sync::Mutex<Option<(std::time::Instant, i32)>>, ask: impl FnOnce() -> i32) -> i32 {
        let mut g = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((t, v)) = *g {
            if t.elapsed() < std::time::Duration::from_secs(1) {
                return v;
            }
        }
        let v = ask();
        *g = Some((std::time::Instant::now(), v));
        v
    }
    static SHOW_SLOT: std::sync::Mutex<Option<(std::time::Instant, i32)>> = std::sync::Mutex::new(None);
    static BRIDGE_SLOT: std::sync::Mutex<Option<(std::time::Instant, i32)>> = std::sync::Mutex::new(None);

    pub fn can_show_on_pc() -> bool {
        cached(&SHOW_SLOT, || call(|env, a| env.call_method(a, "canShowOnPc", "()Z", &[])?.z()).unwrap_or(false) as i32) != 0
    }

    pub fn set_show_on_pc(on: bool) -> bool {
        call(|env, a| env.call_method(a, "setShowOnPc", "(Z)Z", &[JValue::Bool(on as u8)])?.z()).unwrap_or(false)
    }

    /// The watch connection: 0 off, 1 on, 2 waiting for the Bluetooth permission, 3 no Bluetooth.
    pub fn watch_bridge(on: bool) -> i32 {
        *BRIDGE_SLOT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        call(|env, a| env.call_method(a, "watchBridge", "(Z)I", &[JValue::Bool(on as u8)])?.i()).unwrap_or(0)
    }

    pub fn watch_bridge_state() -> i32 {
        cached(&BRIDGE_SLOT, || call(|env, a| env.call_method(a, "watchBridgeState", "()I", &[])?.i()).unwrap_or(0))
    }

    pub fn device_name() -> Option<String> {
        call(|env, a| {
            let o = env.call_method(a, "deviceName", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .filter(|s| !s.trim().is_empty())
    }

    pub fn system_colors() -> Vec<u32> {
        call(|env, a| {
            let o = env.call_method(a, "systemColors", "()[I", &[])?.l()?;
            ints(env, o)
        })
        .unwrap_or_default()
        .into_iter()
        .map(|c| c as u32)
        .collect()
    }

    fn void_bool(name: &str, on: bool) {
        call(|env, a| env.call_method(a, name, "(Z)V", &[JValue::Bool(on as u8)]).map(|_| ()));
    }

    pub fn light_bars(light: bool) {
        void_bool("lightBars", light)
    }

    pub fn set_fullscreen(on: bool) {
        void_bool("setFullscreen", on)
    }

    pub fn keep_screen_on(on: bool) {
        void_bool("keepScreenOn", on)
    }

    pub fn haptic(kind: i32) {
        call(|env, a| env.call_method(a, "haptic", "(I)V", &[JValue::Int(kind)]).map(|_| ()));
    }

    fn void_str(name: &str, s: &str) {
        call(|env, a| {
            let js = env.new_string(s)?;
            env.call_method(a, name, "(Ljava/lang/String;)V", &[JValue::Object(&js)]).map(|_| ())
        });
    }

    pub fn open_url(url: &str) {
        void_str("openUrl", url)
    }

    pub fn http_get(url: &str) -> Option<String> {
        call(|env, a| {
            let js = env.new_string(url)?;
            let o = env.call_method(a, "httpGet", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&js)])?.l()?;
            string(env, o)
        })
        .filter(|s| !s.is_empty())
    }

    pub fn install_update(url: &str) {
        void_str("installUpdate", url)
    }

    pub fn clipboard() -> String {
        call(|env, a| {
            let o = env.call_method(a, "clipboardText", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    /// The pairing link (QR code) the app was opened with, once.
    pub fn take_pair_link() -> String {
        call(|env, a| {
            let o = env.call_method(a, "takePairLink", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    /// The hour of the day where the phone is.
    pub fn hour() -> i32 {
        static SLOT: std::sync::Mutex<Option<(std::time::Instant, i32)>> = std::sync::Mutex::new(None);
        cached(&SLOT, || call(|env, a| env.call_method(a, "hour", "()I", &[])?.i()).unwrap_or(12))
    }

    /// A command for the phone's music player (MusicService.java), as JSON.
    pub fn music_send(json: &str) {
        void_str("musicSend", json)
    }

    /// What the music player said since the last call: one JSON text per line.
    pub fn music_poll() -> String {
        call(|env, a| {
            let o = env.call_method(a, "musicPoll", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    /// Google's sign-in page for YouTube Music; `consent`: only YouTube's question about cookies.
    pub fn music_login(consent: bool) {
        void_bool("musicLogin", consent)
    }

    pub fn music_permission() {
        call(|env, a| env.call_method(a, "musicPermission", "()V", &[]).map(|_| ()));
    }

    /// The app was opened from the music notification, once.
    pub fn take_open_music() -> bool {
        call(|env, a| env.call_method(a, "takeOpenMusic", "()Z", &[])?.z()).unwrap_or(false)
    }

    /// The phone plays music by itself (the desktop window only steers PCs).
    pub fn has_music() -> bool {
        true
    }

    /// A cover from YouTube Music's picture servers.
    pub fn fetch_picture(url: &str) -> Option<Vec<u8>> {
        call(|env, a| {
            let js = env.new_string(url)?;
            let o = env.call_method(a, "fetchPicture", "(Ljava/lang/String;)[B", &[JValue::Object(&js)])?.l()?;
            env.convert_byte_array(jni::objects::JByteArray::from(o))
        })
        .filter(|b| !b.is_empty())
    }

    pub fn to_background() {
        call(|env, a| env.call_method(a, "toBackground", "()V", &[]).map(|_| ()));
    }

    /// What another app shared with this one, once: JSON (`share::Shared`), "" for nothing, "wait" while it is looked at.
    pub fn take_share() -> String {
        call(|env, a| {
            let o = env.call_method(a, "takeShare", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }

    /// A method that takes text and a number and answers "fd\nrest", or "!why not".
    fn open_fd(method: &str, text: &str, n: i64) -> Result<(std::fs::File, String), String> {
        let r = call(|env, a| {
            let js = env.new_string(text)?;
            let o = env.call_method(a, method, "(Ljava/lang/String;J)Ljava/lang/String;", &[JValue::Object(&js), JValue::Long(n)])?.l()?;
            string(env, o)
        })
        .unwrap_or_default();
        if let Some(why) = r.strip_prefix('!') {
            return Err(why.to_string());
        }
        let (fd, rest) = r.split_once('\n').ok_or("Android did not answer")?;
        let fd: i32 = fd.parse().ok().filter(|f| *f >= 0).ok_or("no file")?;
        // the Java side gave it away (detachFd)
        let file = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
        Ok((file, rest.to_string()))
    }

    /// A file another app shared, to read. `about`: its size as that app said.
    pub fn open_shared(uri: &str, about: u64) -> Result<super::Source, String> {
        let (file, size) = open_fd("openShared", uri, 0)?;
        Ok(super::Source { exact: size.parse().ok(), about, read: Box::new(file) })
    }

    /// The phone's Downloads (MediaStore, Android 10+).
    struct Downloads;

    struct Download {
        file: Option<std::fs::File>,
        uri: String,
        done: bool,
    }

    impl Download {
        /// Keep it (its name), or throw it away.
        fn end(&mut self, keep: bool) -> String {
            self.done = true;
            drop(self.file.take());
            call(|env, a| {
                let js = env.new_string(&self.uri)?;
                let o = env.call_method(a, "saveEnd", "(Ljava/lang/String;Z)Ljava/lang/String;", &[JValue::Object(&js), JValue::Bool(keep as u8)])?.l()?;
                string(env, o)
            })
            .unwrap_or_default()
        }
    }

    impl oxide_remote_proto::files::Place for Downloads {
        fn create(&self, name: &str, size: Option<u64>) -> Result<Box<dyn oxide_remote_proto::files::Part>, String> {
            let (file, uri) = open_fd("saveBegin", name, size.map_or(-1, |s| s as i64))?;
            Ok(Box::new(Download { file: Some(file), uri, done: false }))
        }
    }

    impl oxide_remote_proto::files::Part for Download {
        fn write(&mut self, data: &[u8]) -> Result<(), String> {
            std::io::Write::write_all(self.file.as_mut().ok_or("closed")?, data).map_err(|e| e.to_string())
        }
        fn finish(mut self: Box<Self>) -> Result<String, String> {
            Some(self.end(true)).filter(|n| !n.is_empty()).ok_or_else(|| "Android did not save it.".into())
        }
    }

    impl Drop for Download {
        fn drop(&mut self) {
            if !self.done {
                self.end(false);
            }
        }
    }

    pub fn downloads() -> std::sync::Arc<dyn oxide_remote_proto::files::Place> {
        std::sync::Arc::new(Downloads)
    }

    pub fn set_clipboard(text: &str) {
        void_str("setClipboardText", text)
    }

    /// Ask for this phone's fingerprint, face, PIN or pattern; poll `auth_result`.
    pub fn authenticate(title: &str, text: &str) {
        call(|env, a| {
            let (t, x) = (env.new_string(title)?, env.new_string(text)?);
            env.call_method(a, "authenticate", "(Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&t), JValue::Object(&x)]).map(|_| ())
        });
    }

    /// 0 nothing new, 1 still asking, 2 passed, 3 failed or cancelled (2 and 3 are reported once).
    pub fn auth_result() -> i32 {
        call(|env, a| env.call_method(a, "authResult", "()I", &[])?.i()).unwrap_or(0)
    }

    /// (state, progress): 0 idle, 1 downloading, 2 waiting for the user's OK, 3 failed
    pub fn update_status() -> (i32, i32) {
        call(|env, a| {
            let o = env.call_method(a, "updateStatus", "()[I", &[])?.l()?;
            ints(env, o)
        })
        .map(|v| (v.first().copied().unwrap_or(0), v.get(1).copied().unwrap_or(0)))
        .unwrap_or((0, 0))
    }

    pub fn update_error() -> String {
        call(|env, a| {
            let o = env.call_method(a, "updateError", "()Ljava/lang/String;", &[])?.l()?;
            string(env, o)
        })
        .unwrap_or_default()
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    pub fn insets() -> [i32; 5] {
        // a phone-like status bar and gesture bar in the desktop test window (OXIDE_REMOTE_INSETS=top,bottom)
        std::env::var("OXIDE_REMOTE_INSETS")
            .ok()
            .and_then(|v| {
                let mut it = v.split(',').filter_map(|n| n.trim().parse().ok());
                Some([it.next()?, it.next()?, 0, 0, 0])
            })
            .unwrap_or([0; 5])
    }
    /// On a PC the name other PCs show for this one is its hostname.
    pub fn device_name() -> Option<String> {
        std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    pub fn can_show_on_pc() -> bool {
        false
    }
    pub fn set_show_on_pc(_: bool) -> bool {
        false
    }
    pub fn watch_bridge(on: bool) -> i32 {
        i32::from(on)
    }
    pub fn watch_bridge_state() -> i32 {
        1
    }
    pub fn dark() -> Option<bool> {
        std::env::var("OXIDE_REMOTE_LIGHT").ok().map(|_| false).or(Some(true))
    }
    pub fn system_colors() -> Vec<u32> {
        vec![]
    }
    pub fn light_bars(_: bool) {}
    pub fn set_fullscreen(_: bool) {}
    pub fn keep_screen_on(_: bool) {}
    pub fn haptic(_: i32) {}
    pub fn open_url(url: &str) {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    pub fn http_get(url: &str) -> Option<String> {
        let out = std::process::Command::new("curl").args(["-sfL", "--max-time", "10", "-H", "User-Agent: OxideRemote", url]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
    }
    pub fn install_update(url: &str) {
        open_url(url)
    }
    // on a PC (Oxide Remote as a window, to connect to other PCs) the clipboard is the Wayland or X11 one
    pub fn clipboard() -> String {
        let run = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).stderr(std::process::Stdio::null()).output().ok().filter(|o| o.status.success());
        run("wl-paste", &["-n", "-t", "text"])
            .or_else(|| run("xclip", &["-selection", "clipboard", "-o"]))
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default()
    }
    pub fn take_pair_link() -> String {
        String::new()
    }
    pub fn to_background() {}

    // ---- music: in the desktop window there is no player of its own. For trying the screens: OXIDE_MUSIC_FIXTURE is a file with
    // answers ({"key:arg:arg2": answer}), and a player that only pretends
    fn fixture() -> Option<&'static serde_json::Value> {
        static F: std::sync::OnceLock<Option<serde_json::Value>> = std::sync::OnceLock::new();
        F.get_or_init(|| serde_json::from_str(&std::fs::read_to_string(std::env::var("OXIDE_MUSIC_FIXTURE").ok()?).ok()?).ok()).as_ref()
    }

    pub fn hour() -> i32 {
        static H: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
        *H.get_or_init(|| std::process::Command::new("date").arg("+%H").output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(12))
    }

    pub fn has_music() -> bool {
        fixture().is_some()
    }

    #[derive(Default)]
    struct Fake {
        out: String,
        queue: Vec<serde_json::Value>,
        index: usize,
        playing: bool,
        pos: f64,
        since: Option<std::time::Instant>,
        shuffle: bool,
        repeat: i64,
        sleep: i64,
        rev: u64,
    }
    static FAKE: std::sync::Mutex<Option<Fake>> = std::sync::Mutex::new(None);

    pub fn music_send(json: &str) {
        use serde_json::{json, Value};
        let Some(fix) = fixture() else { return };
        let Ok(c) = serde_json::from_str::<Value>(json) else { return };
        let mut g = FAKE.lock().unwrap();
        let f = g.get_or_insert_with(Default::default);
        let at = f.pos + f.since.filter(|_| f.playing).map_or(0.0, |t| t.elapsed().as_secs_f64());
        (f.pos, f.since) = (at, Some(std::time::Instant::now()));
        match c["do"].as_str().unwrap_or("") {
            "list" => {
                let t = |k: &str| c[k].as_str().unwrap_or("").to_string();
                let k = [format!("{}:{}:{}", t("key"), t("arg"), t("arg2")), format!("{}:{}", t("key"), t("arg")), format!("{}:", t("key")), t("key")];
                let mut a = k.iter().find_map(|k| fix.get(k)).cloned().unwrap_or(json!({"t": "fail", "text": "Not in the test file"}));
                for k in ["key", "arg", "arg2"] {
                    a[k] = json!(t(k));
                }
                f.out += &format!("{a}\n");
            }
            "play" => {
                f.queue = c["items"].as_array().cloned().unwrap_or_default();
                f.index = f.queue.iter().position(|s| s["id"] == c["id"]).unwrap_or(0);
                f.shuffle = c["shuffle"].as_bool().unwrap_or(f.shuffle);
                (f.playing, f.pos, f.rev) = (true, c["at"].as_f64().unwrap_or(0.0), f.rev + 1);
            }
            "toggle" => f.playing = !f.playing,
            "pause" => f.playing = false,
            "seek" => f.pos = c["to"].as_f64().unwrap_or(0.0),
            "next" | "prev" | "jump" => {
                let n = f.queue.len().max(1);
                f.index = match c["do"].as_str() { Some("next") => (f.index + 1) % n, Some("prev") => (f.index + n - 1) % n, _ => c["index"].as_u64().unwrap_or(0) as usize % n };
                (f.playing, f.pos) = (true, 0.0);
            }
            "shuffle" => f.shuffle = c["on"] == true,
            "repeat" => f.repeat = c["mode"].as_i64().unwrap_or(0),
            "sleep" => f.sleep = c["minutes"].as_i64().unwrap_or(0),
            _ => {}
        }
        let login = fix["login"] == true;
        f.out += &format!("{}\n", json!({"t": "queue", "rev": f.rev, "items": f.queue}));
        f.out += &format!("{}\n", json!({"t": "state", "page": "ready", "login": login, "playing": f.playing, "wanted": f.playing, "pos": f.pos, "dur": 217.0, "index": f.index, "count": f.queue.len(),
            "shuffle": f.shuffle, "repeat": f.repeat, "endless": true, "sleep": f.sleep, "rev": f.rev, "song": f.queue.get(f.index), "ad": std::env::var_os("OXIDE_MUSIC_AD").is_some(), "skip": true}));
    }

    pub fn music_poll() -> String {
        FAKE.lock().unwrap().as_mut().map(|f| std::mem::take(&mut f.out)).unwrap_or_default()
    }
    pub fn music_login(_: bool) {}
    pub fn music_permission() {}
    pub fn take_open_music() -> bool {
        false
    }

    pub fn fetch_picture(url: &str) -> Option<Vec<u8>> {
        let host = url.strip_prefix("https://")?.split('/').next()?;
        if ![".googleusercontent.com", ".ytimg.com", ".ggpht.com"].iter().any(|d| host.ends_with(d)) {
            return None;
        }
        let out = std::process::Command::new("curl").args(["-sf", "--max-time", "12", "--max-filesize", "4000000", "-H", "Accept: image/jpeg", "--", url]).output().ok()?;
        out.status.success().then_some(out.stdout)
    }
    /// For trying the share sheet in the desktop window: OXIDE_REMOTE_SHARE is the JSON that Android would give.
    pub fn take_share() -> String {
        static ONCE: std::sync::Once = std::sync::Once::new();
        let mut s = String::new();
        ONCE.call_once(|| s = std::env::var("OXIDE_REMOTE_SHARE").unwrap_or_default());
        s
    }
    pub fn open_shared(path: &str, about: u64) -> Result<super::Source, String> {
        let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        Ok(super::Source { exact: f.metadata().ok().map(|m| m.len()), about, read: Box::new(f) })
    }
    pub fn downloads() -> std::sync::Arc<dyn oxide_remote_proto::files::Place> {
        let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Downloads");
        std::sync::Arc::new(oxide_remote_proto::files::Folder { dir, free: |_| None })
    }
    pub fn set_clipboard(text: &str) {
        use std::io::Write;
        for (cmd, args) in [("wl-copy", vec![]), ("xclip", vec!["-selection", "clipboard"])] {
            if let Ok(mut c) = std::process::Command::new(cmd).args(&args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
                if let Some(mut s) = c.stdin.take() {
                    let _ = s.write_all(text.as_bytes());
                }
                // wl-copy and xclip stay running to serve the clipboard: leave them
                return;
            }
        }
    }
    // the desktop test build has no biometrics: it passes at once
    pub fn authenticate(_: &str, _: &str) {}
    pub fn auth_result() -> i32 {
        2
    }
    pub fn update_status() -> (i32, i32) {
        (0, 0)
    }
    pub fn update_error() -> String {
        String::new()
    }
}

/// A file another app shared, opened to read. (Here and not in share.rs: the watch app uses this file too.)
pub struct Source {
    pub read: Box<dyn std::io::Read + Send>,
    /// its size, when that is certain
    pub exact: Option<u64>,
    /// its size as the app that shared it says (0: unknown)
    pub about: u64,
}

pub use imp::*;
