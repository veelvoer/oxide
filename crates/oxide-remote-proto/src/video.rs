//! Real video for PC-to-PC: the screen goes through H.264 tuned for delay (no frame is held back, no B-frames, a small
//! rate buffer), not a picture per frame. Encoding and decoding run in `ffmpeg` (hardware encoders are used when asked
//! for: `OXIDE_REMOTE_ENCODER=h264_vaapi|h264_nvenc|h264_qsv`), so what is sent is a plain byte stream of H.264 that
//! any decoder follows. Both sides need `ffmpeg` on the PATH; without it the JPEG stream is used.
use std::{
    io::{Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{channel, Receiver},
};

pub const KIND_VIDEO: u8 = 3;

/// A piece of the video stream. `start` marks the first piece after the picture size (re)started the encoder.
#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    pub width: u32,
    pub height: u32,
    pub start: bool,
    pub data: Vec<u8>,
}

impl Packet {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(self.data.len() + 10);
        v.push(KIND_VIDEO);
        v.extend_from_slice(&self.width.to_be_bytes());
        v.extend_from_slice(&self.height.to_be_bytes());
        v.push(self.start as u8);
        v.extend_from_slice(&self.data);
        v
    }
    pub fn decode(b: &[u8]) -> Option<Packet> {
        if b.len() < 10 || b[0] != KIND_VIDEO {
            return None;
        }
        Some(Packet { width: u32::from_be_bytes(b[1..5].try_into().ok()?), height: u32::from_be_bytes(b[5..9].try_into().ok()?), start: b[9] == 1, data: b[10..].to_vec() })
    }
}

/// Largest picture side accepted from the other side.
pub const MAX_SIDE: u32 = 8192;

/// Bytes of one RGBA picture of w x h, None for a size that is zero, too big or overflows.
pub fn picture_bytes(w: u32, h: u32) -> Option<usize> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    (w as usize).checked_mul(h as usize)?.checked_mul(4)
}

/// Is ffmpeg there?
pub fn available() -> bool {
    Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn quiet(c: &mut Command) -> &mut Command {
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
}

/// Raw RGB frames in, an H.264 byte stream out.
pub struct Encoder {
    child: Child,
    stdin: ChildStdin,
    out: Option<Receiver<Vec<u8>>>,
}

impl Encoder {
    pub fn start(w: u32, h: u32, fps: u32, kbps: u32) -> std::io::Result<Encoder> {
        // even sizes (yuv420)
        let (w, h) = (w & !1, h & !1);
        let enc = std::env::var("OXIDE_REMOTE_ENCODER").unwrap_or_else(|_| "libx264".into());
        let mut c = Command::new("ffmpeg");
        c.args(["-loglevel", "error", "-f", "rawvideo", "-pixel_format", "rgb24", "-video_size", &format!("{w}x{h}"), "-framerate", &fps.to_string(), "-i", "-"]);
        match enc.as_str() {
            "libx264" => {
                c.args(["-vf", "scale=in_range=full:out_range=tv,format=yuv420p", "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency"]);
                c.args(["-x264-params", &format!("keyint={}:repeat-headers=1:sliced-threads=1:bframes=0:rc-lookahead=0:sync-lookahead=0", fps * 2)]);
                c.args(["-b:v", &format!("{kbps}k"), "-maxrate", &format!("{}k", kbps * 3 / 2), "-bufsize", &format!("{}k", kbps / fps.max(1) * 3)]);
            }
            hw => {
                if hw.contains("vaapi") {
                    c.args(["-vaapi_device", "/dev/dri/renderD128", "-vf", "format=nv12,hwupload"]);
                } else {
                    c.args(["-vf", "format=yuv420p"]);
                }
                c.args(["-c:v", hw, "-bf", "0", "-g", &(fps * 2).to_string(), "-b:v", &format!("{kbps}k")]);
            }
        }
        c.args(["-fps_mode", "passthrough", "-f", "h264", "-flush_packets", "1", "-"]);
        let mut child = quiet(&mut c).spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?;
        let mut stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
        let (tx, out) = channel();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok(Encoder { child, stdin, out: Some(out) })
    }

    /// The stream the encoder makes (take it once, read it on its own thread).
    pub fn output(&mut self) -> Receiver<Vec<u8>> {
        self.out.take().expect("output taken once")
    }

    /// One frame of `w*h*3` RGB bytes. Blocks while the encoder is busy.
    pub fn frame(&mut self, rgb: &[u8]) -> std::io::Result<()> {
        self.stdin.write_all(rgb)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// An H.264 byte stream in, RGBA frames out.
pub struct Decoder {
    child: Child,
    stdin: ChildStdin,
    frames: Option<Receiver<Vec<u8>>>,
}

impl Decoder {
    pub fn start(w: u32, h: u32) -> std::io::Result<Decoder> {
        let (w, h) = (w & !1, h & !1);
        // the size comes from the other side: no zero, nothing above 8192x8192, no overflow
        let size = picture_bytes(w, h).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad video size"))?;
        let mut c = Command::new("ffmpeg");
        c.args(["-loglevel", "error", "-flags", "low_delay", "-threads", "1", "-probesize", "32", "-analyzeduration", "0", "-f", "h264", "-i", "-"]);
        c.args(["-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgba", "-"]);
        let mut child = quiet(&mut c).spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?;
        let mut stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
        let (tx, frames) = channel();
        std::thread::spawn(move || loop {
            let mut f = vec![0u8; size];
            if stdout.read_exact(&mut f).is_err() || tx.send(f).is_err() {
                break;
            }
        });
        Ok(Decoder { child, stdin, frames: Some(frames) })
    }

    /// The decoded RGBA pictures (take it once, read it on its own thread).
    pub fn pictures(&mut self) -> Receiver<Vec<u8>> {
        self.frames.take().expect("pictures taken once")
    }

    pub fn feed(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.stdin.write_all(data)?;
        self.stdin.flush()
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn packet_roundtrip() {
        let p = Packet { width: 1920, height: 1080, start: true, data: vec![0, 0, 1, 9] };
        assert_eq!(Packet::decode(&p.encode()), Some(p));
    }

    #[test]
    fn picture_sizes_are_checked() {
        assert_eq!(picture_bytes(1920, 1080), Some(1920 * 1080 * 4));
        assert_eq!(picture_bytes(0, 1080), None);
        assert_eq!(picture_bytes(65535, 65535), None);
        assert!(Decoder::start(u32::MAX, u32::MAX).is_err());
    }

    /// Frames go in, come out the other end with the right size and colors, and the delay of one frame is small.
    #[test]
    fn encode_decode_is_fast_and_right() {
        if !available() {
            eprintln!("no ffmpeg: skipped");
            return;
        }
        let (w, h, fps) = (1280u32, 720u32, 60u32);
        let mut enc = Encoder::start(w, h, fps, 12_000).unwrap();
        let mut dec = Decoder::start(w, h).unwrap();
        // a frame: left half red, right half blue, with a moving bar so every frame differs
        let make = |i: u32| {
            let mut f = vec![0u8; (w * h * 3) as usize];
            for y in 0..h {
                for x in 0..w {
                    let o = ((y * w + x) * 3) as usize;
                    let c = if x < w / 2 { [220, 30, 30] } else { [30, 30, 220] };
                    f[o..o + 3].copy_from_slice(&c);
                }
            }
            // the frame's number as two blocks (units, tens), 25 steps of red each, read back from the decoded picture
            for (blk, digit) in [(0u32, i % 10), (1, i / 10)] {
                for y in 300..364 {
                    for x in blk * 64..blk * 64 + 64 {
                        let o = ((y * w + x) * 3) as usize;
                        f[o..o + 3].copy_from_slice(&[(digit * 25) as u8, 0, 0]);
                    }
                }
            }
            let bx = (i * 8) % (w - 40);
            for y in 100..140 {
                for x in bx..bx + 40 {
                    let o = ((y * w + x) * 3) as usize;
                    f[o..o + 3].copy_from_slice(&[255, 255, 255]);
                }
            }
            f
        };
        use std::sync::{Arc, Mutex};
        let sent_at: Arc<Mutex<Vec<Instant>>> = Arc::new(Mutex::new(vec![]));
        let delays: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(vec![]));
        let last: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let number = move |f: &[u8]| -> usize {
            let red = |bx: u32| f[((330 * w + bx * 64 + 32) * 4) as usize] as f32;
            ((red(0) / 25.0).round() + 10.0 * (red(1) / 25.0).round()) as usize
        };
        // the stream goes to the decoder as it comes, and every decoded picture is stamped, each on its own thread (as in use)
        let out = enc.output();
        let frames = dec.pictures();
        let enc = Arc::new(Mutex::new(enc));
        let dec = Arc::new(Mutex::new(dec));
        let d2 = dec.clone();
        std::thread::spawn(move || {
            while let Ok(chunk) = out.recv() {
                if d2.lock().unwrap().feed(&chunk).is_err() {
                    break;
                }
            }
        });
        {
            let (sent_at, delays, last) = (sent_at.clone(), delays.clone(), last.clone());
            std::thread::spawn(move || {
                while let Ok(f) = frames.recv() {
                    let k = number(&f);
                    let s = sent_at.lock().unwrap();
                    if let Some(t) = s.get(k) {
                        delays.lock().unwrap().push(t.elapsed());
                    }
                    *last.lock().unwrap() = Some(f);
                }
            });
        }
        let n = 90u32;
        let start = Instant::now();
        for i in 0..n {
            sent_at.lock().unwrap().push(Instant::now());
            enc.lock().unwrap().frame(&make(i)).unwrap();
            let due = start + Duration::from_millis((i as u64 + 1) * 1000 / fps as u64);
            if let Some(d) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(d);
            }
        }
        let end = Instant::now() + Duration::from_secs(3);
        while delays.lock().unwrap().len() < n as usize && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        let delays = delays.lock().unwrap().clone();
        let last = last.lock().unwrap().clone();
        drop((enc, dec));
        assert!(delays.len() as u32 >= n - 4, "got {} of {n} frames", delays.len());
        let f = last.unwrap();
        assert_eq!(f.len(), (w * h * 4) as usize);
        let px = |x: u32, y: u32| {
            let o = ((y * w + x) * 4) as usize;
            [f[o] as i32, f[o + 1] as i32, f[o + 2] as i32]
        };
        let near = |a: [i32; 3], b: [i32; 3]| a.iter().zip(b).all(|(p, q)| (p - q).abs() < 30);
        assert!(near(px(100, 400), [220, 30, 30]), "{:?}", px(100, 400));
        assert!(near(px(1100, 400), [30, 30, 220]), "{:?}", px(1100, 400));
        let mut d: Vec<u128> = delays.iter().skip(10).map(|d| d.as_millis()).collect();
        d.sort();
        eprintln!("720p60 encode->decode delay: median {} ms, p95 {} ms", d[d.len() / 2], d[d.len() * 95 / 100]);
        // a speed limit only means something on the machine it was made for: set OXIDE_STRICT_TIMING there (a slow or busy CI box must not fail)
        if std::env::var_os("OXIDE_STRICT_TIMING").is_some() {
            assert!(d[d.len() / 2] < 120, "median delay {} ms", d[d.len() / 2]);
        }
    }
}
