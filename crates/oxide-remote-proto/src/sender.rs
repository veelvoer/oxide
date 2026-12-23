//! The PC's side of a session: one writer thread per connection, and the list of live sessions.
//!
//! Messages are sealed in order under a short lock and handed to the writer thread, which does the (possibly slow)
//! socket write with a write timeout. So no lock is ever held across a blocking write, a stuck phone ends its session
//! after [`WRITE_TIMEOUT`] instead of freezing every thread that wants to send, and the screen threads still get back
//! pressure (they wait while more than [`QUEUE_BYTES`] are queued).
use std::{
    net::{Shutdown, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Condvar, Mutex,
    },
    time::Duration,
};

use crate::{json_body, write_frame, Cipher, ToPhone};

pub const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// Queued bytes before senders wait.
pub const QUEUE_BYTES: usize = 4 * 1024 * 1024;

pub struct Sender {
    inner: Mutex<(Cipher, mpsc::Sender<Vec<u8>>)>,
    queued: Arc<(Mutex<usize>, Condvar)>,
    dead: Arc<AtomicBool>,
    stream: TcpStream,
}

fn closed() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::BrokenPipe, "session closed")
}

impl Sender {
    /// Start the writer thread for `stream` (a clone is kept to close it).
    pub fn start(stream: TcpStream, cipher: Cipher) -> std::io::Result<Arc<Sender>> {
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        let mut w = stream.try_clone()?;
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let queued: Arc<(Mutex<usize>, Condvar)> = Arc::new((Mutex::new(0), Condvar::new()));
        let dead = Arc::new(AtomicBool::new(false));
        {
            let (queued, dead) = (queued.clone(), dead.clone());
            std::thread::spawn(move || {
                while let Ok(frame) = rx.recv() {
                    let ok = write_frame(&mut w, &frame).is_ok();
                    {
                        let (m, cv) = &*queued;
                        let mut q = m.lock().unwrap();
                        *q = q.saturating_sub(frame.len());
                        cv.notify_all();
                    }
                    if !ok {
                        break;
                    }
                }
                dead.store(true, Ordering::SeqCst);
                queued.1.notify_all();
                // the reading side ends too
                let _ = w.shutdown(Shutdown::Both);
            });
        }
        Ok(Arc::new(Sender { inner: Mutex::new((cipher, tx)), queued, dead, stream }))
    }

    pub fn send(&self, body: &[u8]) -> std::io::Result<()> {
        // back pressure, without holding the cipher lock
        {
            let (m, cv) = &*self.queued;
            let mut q = m.lock().unwrap();
            while *q > QUEUE_BYTES && !self.dead.load(Ordering::SeqCst) {
                q = cv.wait_timeout(q, Duration::from_millis(200)).unwrap().0;
            }
        }
        if self.dead.load(Ordering::SeqCst) {
            return Err(closed());
        }
        // sealing and queueing under one short lock keeps the nonces in the order the frames go out
        let mut g = self.inner.lock().unwrap();
        let sealed = g.0.seal(body);
        let n = sealed.len();
        *self.queued.0.lock().unwrap() += n;
        g.1.send(sealed).map_err(|_| closed())
    }

    pub fn json(&self, m: &ToPhone) -> std::io::Result<()> {
        self.send(&json_body(m))
    }

    /// End the session (the reading side gets an error too).
    pub fn close(&self) {
        self.dead.store(true, Ordering::SeqCst);
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    pub fn is_closed(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }
}

/// The sessions that are open now, by phone id: for "connected now" in the settings and so Forget can end them.
#[derive(Clone, Default)]
pub struct Live {
    list: Arc<Mutex<Vec<(u64, String, Arc<Sender>)>>>,
    next: Arc<AtomicU64>,
}

/// Removes its session from [`Live`] when dropped.
pub struct LiveGuard {
    live: Live,
    id: u64,
}

impl Drop for LiveGuard {
    fn drop(&mut self) {
        if let Ok(mut l) = self.live.list.lock() {
            l.retain(|(i, _, _)| *i != self.id);
        }
    }
}

impl Live {
    pub fn add(&self, phone_id: &str, s: Arc<Sender>) -> LiveGuard {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        self.list.lock().unwrap().push((id, phone_id.to_string(), s));
        LiveGuard { live: self.clone(), id }
    }

    /// Close every session of this phone (after Forget).
    pub fn close(&self, phone_id: &str) {
        for (_, p, s) in self.list.lock().unwrap().iter() {
            if p == phone_id {
                s.close();
            }
        }
    }

    /// The phones connected now.
    pub fn connected(&self) -> Vec<String> {
        let mut v: Vec<String> = self.list.lock().unwrap().iter().filter(|(_, _, s)| !s.is_closed()).map(|(_, p, _)| p.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn frames_arrive_in_order_and_close_works() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (s, _) = l.accept().unwrap();
        let key = [3u8; 32];
        let (_, to_phone) = crate::session(&key, &[1; 16], &[2; 16]);
        let (_, mut open) = crate::session(&key, &[1; 16], &[2; 16]);
        let sender = Sender::start(s, to_phone).unwrap();
        let live = Live::default();
        let g = live.add("p1", sender.clone());
        for i in 0..50u8 {
            sender.send(&[i; 100]).unwrap();
        }
        for i in 0..50u8 {
            let f = crate::read_frame(&mut c).unwrap();
            assert_eq!(open.open(&f).unwrap(), vec![i; 100]);
        }
        assert_eq!(live.connected(), vec!["p1".to_string()]);
        live.close("p1");
        assert!(sender.send(b"x").is_err());
        assert!(live.connected().is_empty());
        drop(g);
    }
}
