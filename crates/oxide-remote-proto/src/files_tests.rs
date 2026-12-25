use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oxide-files-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn receiver(d: &Path, limit: u64) -> Receiver {
    Receiver::new(Arc::new(Folder { dir: d.to_path_buf(), free: |_| None }), limit)
}

fn list(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

fn start(id: u64, name: &str, size: Option<u64>) -> FileMsg {
    FileMsg::Start { id, name: name.into(), size }
}

fn refused(m: Option<FileMsg>) -> String {
    match m {
        Some(FileMsg::Done { ok: false, message, .. }) => message,
        m => panic!("not refused: {m:?}"),
    }
}

#[test]
fn names_are_made_safe() {
    for (bad, good) in [
        ("photo.jpg", "photo.jpg"),
        ("../../.ssh/authorized_keys", "authorized_keys"),
        ("/etc/passwd", "passwd"),
        ("C:\\Windows\\x.dll", "x.dll"),
        (".bashrc", "bashrc"),
        ("...hidden.txt", "hidden.txt"),
        ("..", "file"),
        ("", "file"),
        ("a/", "file"),
        (" . ", "file"),
        ("a\nb\0c.txt", "abc.txt"),
        ("photo\u{202e}gpj.exe", "photogpj.exe"),
        ("what?*.txt", "what__.txt"),
        ("trailing. ", "trailing"),
        ("nul", "_nul"),
        ("Com1.txt", "_Com1.txt"),
        ("comma.txt", "comma.txt"),
        ("Zoë's résumé.pdf", "Zoë's résumé.pdf"),
        ("-rf", "-rf"),
    ] {
        assert_eq!(safe_name(bad), good, "{bad:?}");
    }
    let long = safe_name(&format!("{}.jpeg", "é".repeat(400)));
    assert!(long.len() <= MAX_NAME && long.ends_with("é.jpeg"), "{}", long.len());
    assert!(safe_name(&"x".repeat(5000)).len() <= MAX_NAME);
}

#[test]
fn a_taken_name_gets_a_number() {
    let d = dir("names");
    let mut r = receiver(&d, MAX_SIZE);
    for want in ["a.txt", "a (1).txt", "a (2).txt"] {
        assert_eq!(r.msg(&start(1, "x/a.txt", Some(2))), Some(FileMsg::Ack { id: 1, got: 0 }));
        assert_eq!(r.chunk(&chunk_body(1, 0, b"hi")), Some(FileMsg::Ack { id: 1, got: 2 }));
        assert_eq!(r.msg(&FileMsg::End { id: 1 }), Some(FileMsg::Done { id: 1, ok: true, message: want.into() }));
    }
    // a link with that name (even a dangling one) is not followed
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(d.join("elsewhere"), d.join("link")).unwrap();
        r.msg(&start(2, "link", None));
        r.chunk(&chunk_body(2, 0, b"x"));
        assert_eq!(r.msg(&FileMsg::End { id: 2 }), Some(FileMsg::Done { id: 2, ok: true, message: "link (1)".into() }));
        assert!(!d.join("elsewhere").exists());
    }
    assert_eq!(r.saved[..3], ["a.txt", "a (1).txt", "a (2).txt"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn nothing_is_left_of_a_file_that_failed() {
    let d = dir("fail");
    let mut r = receiver(&d, 100);
    // too big: said at once, or when it turns out to be
    assert!(refused(r.msg(&start(1, "a", Some(101)))).contains("too big"));
    r.msg(&start(2, "b", None));
    assert!(matches!(r.chunk(&chunk_body(2, 0, &[0; 100])), Some(FileMsg::Ack { got: 100, .. })));
    assert!(refused(r.chunk(&chunk_body(2, 100, &[0; 1]))).contains("too big"));
    // the rest of it is ignored
    assert_eq!(r.chunk(&chunk_body(2, 101, &[0; 1])), None);
    assert_eq!(r.msg(&FileMsg::End { id: 2 }), None);
    // a gap, more than announced, less than announced
    r.msg(&start(3, "c", Some(10)));
    refused(r.chunk(&chunk_body(3, 5, &[0; 5])));
    r.msg(&start(4, "d", Some(10)));
    refused(r.chunk(&chunk_body(4, 0, &[0; 11])));
    r.msg(&start(5, "e", Some(10)));
    r.chunk(&chunk_body(5, 0, &[0; 9]));
    refused(r.msg(&FileMsg::End { id: 5 }));
    // cancelled, permission taken away, too many at once, connection gone
    r.msg(&start(6, "f", None));
    assert_eq!(r.msg(&FileMsg::Cancel { id: 6 }), None);
    r.msg(&start(7, "g", None));
    assert_eq!(r.abort("no").len(), 1);
    for i in 10..14 {
        assert!(matches!(r.msg(&start(i, "h", None)), Some(FileMsg::Ack { .. })));
    }
    refused(r.msg(&start(14, "h", None)));
    assert!(r.saved.is_empty());
    drop(r);
    assert_eq!(list(&d), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_full_disk_is_said_before_it_is_full() {
    static FREE: AtomicU64 = AtomicU64::new(0);
    let d = dir("space");
    let mut r = Receiver::new(Arc::new(Folder { dir: d.clone(), free: |_| Some(FREE.load(Ordering::SeqCst)) }), MAX_SIZE);
    FREE.store(RESERVE + 1000, Ordering::SeqCst);
    assert!(refused(r.msg(&start(1, "a", Some(1001)))).contains("Not enough space"));
    assert!(matches!(r.msg(&start(2, "b", Some(1000))), Some(FileMsg::Ack { .. })));
    // a file of unknown size is watched while it comes
    assert!(matches!(r.msg(&start(3, "c", None)), Some(FileMsg::Ack { .. })));
    FREE.store(RESERVE - 1, Ordering::SeqCst);
    let piece = vec![0u8; 1024 * 1024];
    let mut last = None;
    for i in 0..65u64 {
        last = r.chunk(&chunk_body(3, i * piece.len() as u64, &piece));
        if matches!(last, Some(FileMsg::Done { .. })) {
            break;
        }
    }
    assert!(refused(last).contains("Not enough space"));
    drop(r);
    let _ = std::fs::remove_dir_all(&d);
}

/// Both sides in one process; the "wire" is a queue. Also the most that was on its way at once.
struct Wire {
    tx: std::sync::mpsc::Sender<Result<FileMsg, Vec<u8>>>,
    sent: AtomicU64,
}

impl Link for Wire {
    fn msg(&self, m: FileMsg) -> std::io::Result<()> {
        // as it goes over the real wire
        let m = match serde_json::from_slice(&serde_json::to_vec(&crate::ToPc::File(m)).unwrap()).unwrap() {
            crate::ToPc::File(m) => m,
            m => panic!("{m:?}"),
        };
        self.tx.send(Ok(m)).map_err(|_| std::io::ErrorKind::BrokenPipe.into())
    }
    fn body(&self, b: &[u8]) -> std::io::Result<()> {
        self.sent.fetch_add(b.len() as u64 - 17, Ordering::SeqCst);
        self.tx.send(Err(b.to_vec())).map_err(|_| std::io::ErrorKind::BrokenPipe.into())
    }
}

fn wire(mut r: Receiver) -> (Wire, Arc<Acks>, std::thread::JoinHandle<Receiver>) {
    let (tx, rx) = std::sync::mpsc::channel::<Result<FileMsg, Vec<u8>>>();
    let acks = Arc::new(Acks::default());
    let a = acks.clone();
    let t = std::thread::spawn(move || {
        for m in rx {
            let answer = match m {
                Ok(m) => r.msg(&m),
                Err(b) => r.chunk(&b),
            };
            if let Some(m) = answer {
                a.msg(&m);
            }
        }
        r
    });
    (Wire { tx, sent: AtomicU64::new(0) }, acks, t)
}

#[test]
fn a_file_goes_over_in_pieces() {
    let d = dir("send");
    let (w, acks, t) = wire(receiver(&d, MAX_SIZE));
    // sizes around the piece and window borders
    for (i, size) in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, WINDOW as usize + 3 * CHUNK + 7].into_iter().enumerate() {
        let data: Vec<u8> = (0..size).map(|b| (b * 7 + b / 251) as u8).collect();
        let name = format!("f{i}.bin");
        let start = w.sent.load(Ordering::SeqCst);
        let mut most = 0;
        let known = (i % 2 == 0).then_some(size as u64);
        let got = send(&w, &acks, &name, known, &mut &data[..], &mut |got| {
            most = most.max(w.sent.load(Ordering::SeqCst) - start - got);
            true
        });
        assert_eq!(got, Ok(name.clone()));
        assert!(most <= WINDOW, "{most} on its way");
        assert!(std::fs::read(d.join(&name)).unwrap() == data);
    }
    // it is not as long as was said; it is cancelled
    assert!(send(&w, &acks, "short", Some(5), &mut &b"abc"[..], &mut |_| true).is_err());
    assert_eq!(send(&w, &acks, "stop", None, &mut &b"abc"[..], &mut |_| false), Err("Cancelled.".into()));
    drop(w);
    assert_eq!(t.join().unwrap().saved.len(), 6);
    assert_eq!(list(&d).len(), 6);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_sender_hears_why_not() {
    let d = dir("why");
    let (w, acks, t) = wire(receiver(&d, 1000));
    assert!(send(&w, &acks, "a", Some(2000), &mut &[0u8; 2000][..], &mut |_| true).unwrap_err().contains("too big"));
    assert!(send(&w, &acks, "a", None, &mut &vec![0u8; 5 * CHUNK][..], &mut |_| true).unwrap_err().contains("too big"));
    acks.close("gone");
    drop(w);
    t.join().unwrap();
    // nobody answers
    let (tx, _rx) = std::sync::mpsc::channel();
    assert_eq!(send(&Wire { tx, sent: AtomicU64::new(0) }, &acks, "a", None, &mut &b"x"[..], &mut |_| true), Err("gone".into()));
    assert_eq!(Acks::default().wait(1, Duration::from_millis(50), |_| false).err().unwrap(), "The other side does not answer any more.");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn old_peers_do_not_break() {
    // an older app or PC reads the messages it does not know as an error and skips them; what it sends has no features
    #[derive(Deserialize)]
    #[serde(tag = "t", rename_all = "snake_case")]
    #[allow(dead_code)]
    enum Old {
        Ping,
    }
    for m in [crate::ToPc::File(FileMsg::End { id: u64::MAX }), crate::ToPc::Features { list: vec![FEATURE.into()] }] {
        let j = serde_json::to_string(&m).unwrap();
        assert!(serde_json::from_str::<Old>(&j).is_err());
        assert_eq!(serde_json::from_str::<crate::ToPc>(&j).unwrap(), m);
    }
    let info: crate::PcInfo = serde_json::from_str(r#"{"name":"a","hostname":"a","os":"x","macs":[],"outputs":[],"oxide":true,"can_capture":true}"#).unwrap();
    assert!(info.features.is_empty());
}
