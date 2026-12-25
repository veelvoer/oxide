//! A phone (made of the shared protocol code) against this daemon's real session loop, on localhost.
use super::*;
use oxide_remote_proto::files::{Acks, Link};
use std::{path::PathBuf, sync::OnceLock};

const KEY: [u8; 32] = [4; 32];

/// The daemon reads and writes the user's files: in the tests a folder of their own, set once before anything runs.
fn home() -> &'static PathBuf {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let h = std::env::temp_dir().join(format!("oxide-remote-test-{}", std::process::id()));
        std::fs::create_dir_all(h.join("run")).unwrap();
        std::env::set_var("HOME", &h);
        std::env::set_var("XDG_CONFIG_HOME", h.join("config"));
        std::env::set_var("XDG_RUNTIME_DIR", h.join("run"));
        std::env::set_var("OXIDE_SOCKET", h.join("run/none.sock"));
        std::env::remove_var("WAYLAND_DISPLAY");
        // no notifications from a test
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
        h
    })
}

struct Phone {
    out: Mutex<(TcpStream, Cipher)>,
    acks: Arc<Acks>,
    /// the PC's other messages
    msgs: Mutex<std::sync::mpsc::Receiver<ToPhone>>,
}

impl Phone {
    fn say(&self, m: &ToPc) {
        self.body(&json_body(m)).unwrap()
    }
}

impl Link for Phone {
    fn msg(&self, m: FileMsg) -> std::io::Result<()> {
        self.body(&json_body(&ToPc::File(m)))
    }
    fn body(&self, b: &[u8]) -> std::io::Result<()> {
        let mut g = self.out.lock().unwrap();
        let (c, seal) = &mut *g;
        write_frame(c, &seal.seal(b))
    }
}

/// The daemon and a phone connected to it. `receive`: where the phone puts files (none: an old app).
fn connected(id: &str, perms: oxide_remote_proto::perms::Permissions, receive: Option<PathBuf>) -> (Shared, Arc<Phone>) {
    home();
    let sh = Shared {
        store: Arc::new(Mutex::new(Store { pc_id: "pc".into(), pc_name: "Desk".into(), phones: vec![store::Phone { id: id.into(), name: "Pixel".into(), ltk: hex(&KEY), perms, ..Default::default() }], ..Default::default() })),
        pairing: Default::default(),
        sampler: Default::default(),
        reach: Default::default(),
        local_handshakes: Default::default(),
        live: Default::default(),
        peers: Default::default(),
        remote_handshakes: Default::default(),
    };
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let s2 = sh.clone();
    std::thread::spawn(move || handle(l.accept().unwrap().0, s2));
    let cs = hs::session_client(&mut c, id, &KEY).ok().expect("a session");
    let (tx, msgs) = std::sync::mpsc::channel();
    let phone = Arc::new(Phone { out: Mutex::new((c.try_clone().unwrap(), cs.seal)), acks: Default::default(), msgs: Mutex::new(msgs) });
    let (p, mut open) = (Arc::downgrade(&phone), cs.open);
    std::thread::spawn(move || {
        let mut place = receive.map(|dir| files::Receiver::new(Arc::new(files::Folder { dir, free: |_| None }), files::MAX_SIZE));
        while let Ok(f) = read_frame(&mut c) {
            let body = open.open(&f).unwrap();
            let Some(p) = p.upgrade() else { break };
            let answer = if body[0] == files::KIND_FILE {
                place.as_mut().and_then(|r| r.chunk(&body))
            } else {
                match serde_json::from_slice::<ToPhone>(&body[1..]).unwrap() {
                    ToPhone::File(m @ (FileMsg::Ack { .. } | FileMsg::Done { .. })) => {
                        p.acks.msg(&m);
                        None
                    }
                    ToPhone::File(m) => place.as_mut().and_then(|r| r.msg(&m)),
                    m => {
                        let _ = tx.send(m);
                        None
                    }
                }
            };
            if let Some(a) = answer {
                p.msg(a).unwrap();
            }
        }
    });
    (sh, phone)
}

#[test]
fn a_file_from_the_phone() {
    let (sh, phone) = connected("p1", Default::default(), None);
    phone.say(&ToPc::Info);
    let info = std::iter::from_fn(|| phone.msgs.lock().unwrap().recv_timeout(Duration::from_secs(20)).ok()).find_map(|m| if let ToPhone::Info(i) = m { Some(i) } else { None }).unwrap();
    assert!(info.features.iter().any(|f| f == files::FEATURE));
    let data = vec![42u8; 5_000_000];
    let send = |name: &str| files::send(&*phone, &phone.acks, name, Some(data.len() as u64), &mut &data[..], &mut |_| true);
    assert_eq!(send("../.photo.jpg"), Ok("photo.jpg".into()));
    let down = home().join("Downloads");
    assert!(std::fs::read(down.join("photo.jpg")).unwrap() == data);
    // the permission counts at once
    sh.store.lock().unwrap().phones[0].perms.files = false;
    assert!(send("b.jpg").unwrap_err().contains("may not send files"));
    // also in the middle of a file, and nothing of it stays
    sh.store.lock().unwrap().phones[0].perms.files = true;
    let store = sh.store.clone();
    let r = files::send(&*phone, &phone.acks, "c.jpg", None, &mut &data[..], &mut |got| {
        if got > 1_000_000 {
            store.lock().unwrap().phones[0].perms.files = false;
        }
        true
    });
    assert!(r.unwrap_err().contains("may not send files"));
    let names: Vec<_> = std::fs::read_dir(&down).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains("oxide-") || n.starts_with('b') || n.starts_with('c')).collect();
    assert!(names.is_empty(), "{names:?}");
}

#[test]
fn a_file_to_the_phone() {
    let src = home().join("report 1.pdf");
    std::fs::write(&src, vec![7u8; 3_000_000]).unwrap();
    let request = serde_json::json!({ "files": [src], "to": null }).to_string();
    let send = |sh: &Shared, request: &str| {
        let mut out = vec![];
        sh.peers.send(request, &mut |v| {
            out.push(v);
            true
        });
        out.pop().unwrap()
    };
    // an app that never said it can take files
    let (sh, _old) = connected("p2", Default::default(), None);
    let until = Instant::now() + Duration::from_secs(10);
    while sh.live.connected().is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200));
    assert!(send(&sh, &request)["error"].as_str().unwrap().contains("update it"));

    let dir = home().join("phone");
    // (what a phone may send to the PC has nothing to do with what the PC sends)
    let perms = oxide_remote_proto::perms::Permissions { files: false, ..Default::default() };
    let (sh, phone) = connected("p3", perms, Some(dir.clone()));
    phone.say(&ToPc::Features { list: vec![files::FEATURE.into()] });
    phone.say(&ToPc::Ping);
    while !matches!(phone.msgs.lock().unwrap().recv_timeout(Duration::from_secs(20)).unwrap(), ToPhone::Pong) {}
    let r = send(&sh, &request);
    assert_eq!(r["ok"], true, "{r}");
    assert!(std::fs::read(dir.join("report 1.pdf")).unwrap() == vec![7u8; 3_000_000]);
    let r = send(&sh, &serde_json::json!({ "files": [src], "to": "Nokia" }).to_string());
    assert!(r["error"].as_str().unwrap().contains("Nokia is not connected"));
    let r = send(&sh, &serde_json::json!({ "files": [home()] }).to_string());
    assert!(r["error"].as_str().unwrap().contains("not a file"));
}
