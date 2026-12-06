//! Voice for the companion, with the tools the system has: `--listen` records from the microphone (pw-record, parecord or
//! arecord) until you stop talking and turns it into text (whisper.cpp, whisper or vosk); `--say` speaks (piper, espeak-ng,
//! spd-say or festival); `--voice-check` says what is available. Own commands go in ~/.config/oxide/companion.json:
//! `stt_command` (with {wav}) and `tts_command` (with {text}).
use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

fn have(cmd: &str) -> bool {
    Command::new("sh").args(["-c", &format!("command -v {cmd} >/dev/null 2>&1")]).status().map(|s| s.success()).unwrap_or(false)
}

fn companion_json() -> Value {
    let p = oxide_config::Config::path().with_file_name("companion.json");
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}))
}

fn recorder() -> Option<(&'static str, Vec<&'static str>)> {
    if have("pw-record") {
        Some(("pw-record", vec!["--rate", "16000", "--channels", "1", "--format", "s16", "-"]))
    } else if have("parecord") {
        Some(("parecord", vec!["--rate=16000", "--channels=1", "--format=s16le", "--raw"]))
    } else if have("arecord") {
        Some(("arecord", vec!["-q", "-r", "16000", "-c", "1", "-f", "S16_LE", "-t", "raw"]))
    } else {
        None
    }
}

fn whisper_model() -> Option<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [format!("{home}/.local/share/whisper"), format!("{home}/.local/share/whisper.cpp/models"), "/usr/share/whisper.cpp".into(), "/usr/share/whisper.cpp/models".into(), "/usr/share/whisper".into()];
    for d in dirs {
        if let Ok(rd) = std::fs::read_dir(&d) {
            let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bin") && p.file_name().is_some_and(|n| n.to_string_lossy().contains("ggml"))).collect();
            v.sort();
            // the smallest multilingual one is quick enough; prefer base/small
            if let Some(p) = v.iter().find(|p| p.to_string_lossy().contains("base") || p.to_string_lossy().contains("small")).cloned().or_else(|| v.first().cloned()) {
                return Some(p);
            }
        }
    }
    None
}

fn stt_engine() -> Option<String> {
    let c = companion_json();
    if let Some(s) = c["stt_command"].as_str().filter(|s| !s.trim().is_empty()) {
        return Some(s.to_string());
    }
    for bin in ["whisper-cli", "whisper-cpp"] {
        if have(bin) {
            if let Some(m) = whisper_model() {
                return Some(format!("{bin} -m '{}' -f {{wav}} -nt -np 2>/dev/null", m.display()));
            }
        }
    }
    if have("whisper") {
        return Some("whisper {wav} --model base --output_format txt --output_dir /tmp >/dev/null 2>&1 && cat /tmp/$(basename {wav} .wav).txt".into());
    }
    if have("vosk-transcriber") {
        return Some("vosk-transcriber -i {wav} 2>/dev/null".into());
    }
    None
}

fn tts_engine() -> Option<String> {
    let c = companion_json();
    if let Some(s) = c["tts_command"].as_str().filter(|s| !s.trim().is_empty()) {
        return Some(s.to_string());
    }
    let lang = c["voice_lang"].as_str().unwrap_or("");
    if have("piper") {
        if let Some(m) = c["piper_model"].as_str() {
            return Some(format!("printf %s {{text}} | piper --model '{m}' --output-raw | pw-play --rate 22050 --channels 1 --format s16 - 2>/dev/null"));
        }
    }
    if have("espeak-ng") {
        return Some(format!("espeak-ng {} -s 165 {{text}}", if lang.is_empty() { String::new() } else { format!("-v {lang}") }));
    }
    if have("spd-say") {
        return Some("spd-say -w {text}".into());
    }
    if have("espeak") {
        return Some("espeak {text}".into());
    }
    None
}

pub fn check() {
    let c = companion_json();
    println!(
        "{}",
        json!({
            "mic": recorder().map(|r| r.0),
            "stt": stt_engine().is_some(),
            "tts": tts_engine().is_some(),
            "stt_hint": if stt_engine().is_none() { "install whisper.cpp (whisper-cli plus a ggml model in ~/.local/share/whisper) or whisper, or set stt_command in companion.json" } else { "" },
            "tts_hint": if tts_engine().is_none() { "install espeak-ng, piper or speech-dispatcher, or set tts_command in companion.json" } else { "" },
            "voice_lang": c["voice_lang"],
        })
    );
}

/// Speak. Blocks until it has finished (the shell runs it as a process it can stop).
pub fn say(text: &str) {
    let Some(cmd) = tts_engine() else {
        eprintln!("no speech engine");
        std::process::exit(2)
    };
    let clean: String = text.chars().filter(|c| !matches!(c, '*' | '`' | '#' | '_')).collect();
    let quoted = crate::tools::shell_quote(&clean);
    let line = cmd.replace("{text}", &quoted);
    let _ = Command::new("sh").args(["-c", &line]).status();
}

fn write_wav(path: &std::path::Path, pcm: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    let len = pcm.len() as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // PCM
    f.write_all(&1u16.to_le_bytes())?; // mono
    f.write_all(&16000u32.to_le_bytes())?;
    f.write_all(&32000u32.to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&len.to_le_bytes())?;
    f.write_all(pcm)
}

fn rms(chunk: &[u8]) -> f32 {
    let n = chunk.len() / 2;
    if n == 0 {
        return 0.0;
    }
    let s: f64 = chunk.chunks_exact(2).map(|b| (i16::from_le_bytes([b[0], b[1]]) as f64).powi(2)).sum();
    (s / n as f64).sqrt() as f32
}

/// Where speech starts and ends in a recording: the index after the last loud block (a block is 50 ms), if any.
pub fn speech_span(levels: &[f32], threshold: f32, hang_blocks: usize) -> Option<(usize, usize)> {
    let start = levels.iter().position(|l| *l > threshold)?;
    let mut end = start;
    let mut quiet = 0;
    for (i, l) in levels.iter().enumerate().skip(start) {
        if *l > threshold {
            end = i;
            quiet = 0;
        } else {
            quiet += 1;
            if quiet >= hang_blocks {
                break;
            }
        }
    }
    Some((start, end + 1))
}

/// Record until you stop talking, then turn it into text. Prints JSON lines: {"state":"listening"}, {"state":"thinking"}, then
/// {"ok":true,"text":"..."} or {"ok":false,"error":"..."}.
pub fn listen() {
    let out = |v: Value| println!("{v}");
    let Some((bin, args)) = recorder() else { return out(json!({"ok": false, "error": "no microphone tool (pw-record, parecord or arecord) found"})) };
    let Some(stt) = stt_engine() else { return out(json!({"ok": false, "error": "no speech-to-text tool found: install whisper.cpp (whisper-cli plus a ggml model in ~/.local/share/whisper) or whisper, or set stt_command in ~/.config/oxide/companion.json"})) };
    let mut child = match Command::new(bin).args(&args).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
        Ok(c) => c,
        Err(e) => return out(json!({"ok": false, "error": format!("{bin}: {e}")})),
    };
    out(json!({"state": "listening"}));
    let mut so = child.stdout.take().expect("piped");
    let block = 1600; // 50 ms of 16 kHz 16 bit mono
    let mut pcm: Vec<u8> = vec![];
    let mut levels: Vec<f32> = vec![];
    let start = Instant::now();
    let mut buf = vec![0u8; block];
    // the room's noise level, from the first quarter second
    let mut floor = 0.0f32;
    loop {
        if so.read_exact(&mut buf).is_err() {
            break;
        }
        pcm.extend_from_slice(&buf);
        let l = rms(&buf);
        levels.push(l);
        if levels.len() == 5 {
            floor = levels.iter().sum::<f32>() / 5.0;
        }
        if levels.len() > 5 {
            let thr = (floor * 3.0).max(450.0);
            if let Some((_, end)) = speech_span(&levels[5..], thr, 24) {
                // spoke, then 1.2 s of quiet
                if levels.len() - 5 - end >= 24 {
                    break;
                }
            } else if start.elapsed() > Duration::from_secs(6) {
                break; // nobody spoke
            }
        }
        if start.elapsed() > Duration::from_secs(20) {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let thr = (floor * 3.0).max(450.0);
    if levels.len() <= 5 || speech_span(&levels[5..], thr, 24).is_none() {
        return out(json!({"ok": false, "error": "I did not hear anything"}));
    }
    out(json!({"state": "thinking"}));
    let wav = std::env::temp_dir().join(format!("oxide-listen-{}.wav", std::process::id()));
    if let Err(e) = write_wav(&wav, &pcm) {
        return out(json!({"ok": false, "error": e.to_string()}));
    }
    let line = stt.replace("{wav}", &format!("'{}'", wav.display()));
    let res = Command::new("sh").args(["-c", &line]).output();
    let _ = std::fs::remove_file(&wav);
    match res {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
            let text = text.trim().trim_matches(|c| c == '[' || c == ']').trim().to_string();
            if text.is_empty() || text.eq_ignore_ascii_case("blank_audio") {
                out(json!({"ok": false, "error": "I could not make out any words"}))
            } else {
                out(json!({"ok": true, "text": text}))
            }
        }
        Err(e) => out(json!({"ok": false, "error": format!("speech-to-text failed: {e}")})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_span_finds_talking_and_the_pause_after_it() {
        let mut l = vec![10.0; 10];
        l.extend([900.0; 8]);
        l.extend([20.0; 30]);
        assert_eq!(speech_span(&l, 450.0, 24), Some((10, 18)));
        assert_eq!(speech_span(&[5.0; 40], 450.0, 24), None);
    }

    #[test]
    fn wav_header_is_right() {
        let p = std::env::temp_dir().join("oxide-voice-test.wav");
        write_wav(&p, &[0u8; 3200]).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(b.len(), 44 + 3200);
        let _ = std::fs::remove_file(p);
    }
}
