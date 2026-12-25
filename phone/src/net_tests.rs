//! Fake PCs on localhost for the tests of the network side.
use super::*;
use oxide_remote_proto::handshake::{Opened, Pairing, PcHost};
use std::{
    net::TcpListener,
    sync::{Arc, Mutex},
};

/// A PC on localhost; it knows every phone when it has a key, none without.
pub struct FakePc {
    pub id: &'static str,
    pub ltk: Option<[u8; 32]>,
}

impl PcHost for FakePc {
    fn pc(&self) -> (String, String) {
        (self.id.into(), "Desk".into())
    }
    fn macs(&self) -> Vec<String> {
        vec![]
    }
    fn ltk(&self, _: &str) -> Option<[u8; 32]> {
        self.ltk
    }
    fn allow_legacy(&self) -> bool {
        false
    }
    fn paired(&self, _: &str, _: &str, _: [u8; 32], _: String) {}
}

/// Start it; `serve` gets each open session. Returns its port.
pub fn fake_pc(pc: FakePc, serve: impl Fn(TcpStream, Cipher, Cipher) + Send + Sync + 'static) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (pc, serve) = (Arc::new(pc), Arc::new(serve));
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let (pc, serve) = (pc.clone(), serve.clone());
            std::thread::spawn(move || {
                if let Ok(Opened::Session { from_phone, to_phone, .. }) = handshake::accept(&mut c, true, &Mutex::new(Pairing::default()), &*pc) {
                    let _ = c.set_read_timeout(Some(Duration::from_secs(20)));
                    serve(c, from_phone, to_phone);
                }
            });
        }
    });
    port
}

pub const KEY: [u8; 32] = [5; 32];

pub fn pc_at(port: u16) -> Pc {
    Pc { id: "right".into(), name: "Desk".into(), host: "127.0.0.1".into(), port, ltk: hex(&KEY), ..Default::default() }
}

fn go(pc: &Pc) -> Result<Reached, NotReached> {
    connect_with(pc, "p1", &|_| None, &|_| None)
}

#[test]
fn another_pc_at_the_address_does_not_end_the_search() {
    let right = fake_pc(FakePc { id: "right", ltk: Some(KEY) }, |_, _, _| {});
    // one that does not know this phone, and one that is paired with it too (with another key)
    for wrong in [FakePc { id: "wrong", ltk: None }, FakePc { id: "wrong", ltk: Some([9; 32]) }] {
        let wrong = fake_pc(wrong, |_, _, _| {});
        // at one of its other addresses, and the wrong one is among those too
        let pc = Pc { lan: vec![format!("127.0.0.1:{wrong}"), format!("127.0.0.1:{right}")], ..pc_at(wrong) };
        let r = go(&pc).ok().expect("found at its other address");
        assert_eq!((r.client.pc_id.as_str(), r.found.route), ("right", Route::Home));
        // with its note on the rendezvous server
        let note = Whereabouts { addrs: vec![format!("127.0.0.1:{right}")], ..Default::default() };
        let r = connect_with(&pc_at(wrong), "p1", &|_| None, &|_| Some(note.clone())).ok().expect("found with its note");
        assert!(r.found.route == Route::Away && r.found.moved.is_some());
        // nowhere: it tries again later, it does not stop for good
        let e = go(&pc_at(wrong)).err().unwrap();
        assert!(!e.stop && e.answered, "{e:?}");
    }
}

#[test]
fn stops_only_when_the_pc_itself_refuses() {
    let forgot = fake_pc(FakePc { id: "right", ltk: None }, |_, _, _| {});
    let e = go(&pc_at(forgot)).err().unwrap();
    assert!(e.stop && e.reason == handshake::REFUSE_NOT_PAIRED, "{e:?}");
    // nothing there at all
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let e = go(&pc_at(port)).err().unwrap();
    assert!(!e.stop && !e.answered, "{e:?}");
    // a PC that does not say who it is (an older Oxide): only when the network search says that it is this PC
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let _ = read_hello(&mut c);
            let _ = write_hello(&mut c, &Hello::Refused { reason: "no".into(), pc_id: String::new() });
        }
    });
    assert!(!go(&pc_at(port)).err().unwrap().stop);
    assert!(connect_with(&pc_at(port), "p1", &|_| Some("127.0.0.1".into()), &|_| None).err().unwrap().stop);
}

#[test]
fn one_shot_waits_for_the_answers() {
    // a slow PC: it answers each action after a while, and refuses the second
    let done = Arc::new(Mutex::new(0));
    let d = done.clone();
    let port = fake_pc(FakePc { id: "right", ltk: Some(KEY) }, move |mut c, mut from, mut to| {
        let _ = write_frame(&mut c, &to.seal(&json_body(&ToPhone::Whereabouts(Default::default()))));
        while let Ok(f) = read_frame(&mut c) {
            from.open(&f).unwrap();
            std::thread::sleep(Duration::from_millis(500));
            let n = {
                let mut n = d.lock().unwrap();
                *n += 1;
                *n
            };
            let _ = write_frame(&mut c, &to.seal(&json_body(&ToPhone::Done { ok: n != 2, message: if n == 2 { "no".into() } else { String::new() } })));
        }
    });
    let wake = || ToPc::Action { name: "wake".into(), arg: None };
    assert_eq!(one_shot(&pc_at(port), "p1", vec![wake(), wake()]), Err("no".into()));
    assert_eq!(*done.lock().unwrap(), 2);
    assert_eq!(one_shot(&pc_at(port), "p1", vec![wake()]), Ok(()));
}
