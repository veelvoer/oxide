//! Measures the PC-to-PC video path on this machine without any network: screen capture -> H.264 encoder -> decoder, with
//! every picture stamped so the time from grabbing to the decoded picture is exact. Run it in the session you want to test:
//!     cargo run --release --example video_probe [width] [fps]
//! (it looks at the screen like the remote host does, keeps nothing and sends nothing).
#[path = "../src/capture.rs"]
#[allow(dead_code)]
mod capture;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use oxide_remote_proto::video::{Decoder, Encoder};

fn main() {
    let max_w: u32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(1920);
    let fps: u32 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(60);
    let mut cap = capture::Capturer::new().expect("screen capture");
    let first = cap.grab(None, max_w).expect("grab");
    let (w, h) = (first.width & !1, first.height & !1);
    println!("capture {}x{}  encode {}x{} @ {} fps", first.width, first.height, w, h, fps);
    let kbps = (w * h / 1000 * fps / 4).clamp(3000, 40_000);
    let mut enc = Encoder::start(w, h, fps, kbps).expect("ffmpeg (encoder)");
    let mut dec = Decoder::start(w, h).expect("ffmpeg (decoder)");
    let out = enc.output();
    let pics = dec.pictures();
    let dec = Arc::new(Mutex::new(dec));
    let d2 = dec.clone();
    let bytes = Arc::new(Mutex::new(0usize));
    let b2 = bytes.clone();
    std::thread::spawn(move || {
        while let Ok(c) = out.recv() {
            *b2.lock().unwrap() += c.len();
            if d2.lock().unwrap().feed(&c).is_err() {
                break;
            }
        }
    });
    let stamps: Arc<Mutex<Vec<Instant>>> = Arc::new(Mutex::new(vec![]));
    let delays: Arc<Mutex<Vec<u128>>> = Arc::new(Mutex::new(vec![]));
    {
        let (stamps, delays) = (stamps.clone(), delays.clone());
        std::thread::spawn(move || {
            while let Ok(f) = pics.recv() {
                // the stamp: two blocks in the top left, 25 steps of red per digit
                let red = |bx: u32| f[((32 * w + bx * 64 + 32) * 4) as usize] as f32;
                let k = ((red(0) / 25.0).round() + 10.0 * (red(1) / 25.0).round()) as usize;
                if let Some(t) = stamps.lock().unwrap().get(k) {
                    delays.lock().unwrap().push(t.elapsed().as_millis());
                }
            }
        });
    }
    let n = 100usize;
    let start = Instant::now();
    let mut grab_ms = vec![];
    for i in 0..n {
        let t0 = Instant::now();
        let mut img = cap.grab(None, max_w).expect("grab");
        grab_ms.push(t0.elapsed().as_millis());
        let row = img.width as usize * 3;
        for (blk, digit) in [(0u32, i % 10), (1, i / 10)] {
            for y in 0..64usize {
                for x in blk as usize * 64..blk as usize * 64 + 64 {
                    img.rgb[(y + 0) * row + x * 3..(y + 0) * row + x * 3 + 3].copy_from_slice(&[(digit * 25) as u8, 0, 0]);
                }
            }
        }
        // (the stamp sits in rows 0..64; read back in rows 32)
        let rgb = if img.width == w && img.height == h {
            img.rgb
        } else {
            let mut v = Vec::with_capacity((w * h * 3) as usize);
            for y in 0..h as usize {
                v.extend_from_slice(&img.rgb[y * row..y * row + w as usize * 3]);
            }
            v
        };
        stamps.lock().unwrap().push(Instant::now());
        enc.frame(&rgb).expect("encode");
        let due = start + Duration::from_micros((i as u64 + 1) * 1_000_000 / fps as u64);
        if let Some(d) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(d);
        }
    }
    let end = Instant::now() + Duration::from_secs(3);
    while delays.lock().unwrap().len() < n - 3 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut d = delays.lock().unwrap().clone();
    d.sort();
    grab_ms.sort();
    if d.is_empty() {
        println!("no pictures came out");
        return;
    }
    println!("pictures out: {} of {n}", d.len());
    println!("grab: median {} ms", grab_ms[grab_ms.len() / 2]);
    println!("grab-stamped -> decoded: median {} ms, p95 {} ms, max {} ms", d[d.len() / 2], d[d.len() * 95 / 100], d[d.len() - 1]);
    println!("stream: {:.1} Mbit/s", *bytes.lock().unwrap() as f64 * 8.0 / 1e6 / start.elapsed().as_secs_f64());
}
