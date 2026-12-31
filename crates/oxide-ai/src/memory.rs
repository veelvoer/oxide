//! What the assistant has learned about the user: short facts in ~/.config/oxide/ai-memory.json.
use oxide_config::ai::AiConfig;

pub fn all() -> Vec<String> {
    std::fs::read_to_string(AiConfig::memory_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Write a file only the owner can read (memory, lessons and the chat are personal), also when it existed before.
pub fn write_private(p: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt, os::unix::fs::PermissionsExt};
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    // written next to it and renamed over it: a process that stops halfway never leaves an empty memory
    let tmp = p.with_file_name(format!(".{}.tmp", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
    {
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, p)
}

fn save(facts: &[String]) {
    let _ = write_private(&AiConfig::memory_path(), &serde_json::to_string_pretty(facts).unwrap_or_default());
}

/// Returns false for duplicates and nonsense.
pub fn add(fact: &str) -> bool {
    let f = fact.trim();
    if f.len() < 4 || f.len() > 200 {
        return false;
    }
    let mut facts = all();
    if facts.iter().any(|x| x.eq_ignore_ascii_case(f)) {
        return false;
    }
    facts.push(f.to_string());
    // a lot can be kept (only what matches a request is looked up), the newest 150
    let n = facts.len();
    if n > 150 {
        facts.drain(..n - 150);
    }
    save(&facts);
    let mut p = oxide_config::ai::Profile::load();
    p.added_since += 1;
    p.save();
    true
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 3).map(str::to_string).collect()
}

/// The facts that matter for this request: the ones that share words with it (and the newest two, for continuity), at most `k`.
/// Nothing is sent to a model for this; it is how the memory can grow without the requests growing.
pub fn relevant(text: &str, k: usize) -> Vec<String> {
    let facts = all();
    if facts.is_empty() || k == 0 {
        return vec![];
    }
    let q = words(text);
    let n = facts.len();
    let mut scored: Vec<(f32, usize)> = facts
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let fw = words(f);
            let hit = q.iter().filter(|w| fw.iter().any(|x| x == *w || (w.len() >= 5 && x.starts_with(&w[..5])))).count() as f32;
            (hit * 2.0 + 0.4 * (i as f32 + 1.0) / n as f32, i)
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<usize> = scored.iter().filter(|(s, _)| *s >= 2.0).take(k.saturating_sub(2)).map(|(_, i)| *i).collect();
    for i in (n.saturating_sub(2)..n).rev() {
        if out.len() < k && !out.contains(&i) {
            out.push(i);
        }
    }
    out.sort();
    out.into_iter().map(|i| facts[i].clone()).collect()
}

/// The lessons that match this request (at most `k`), not all of them.
pub fn relevant_lessons(text: &str, k: usize) -> Vec<String> {
    let l = lessons();
    let q = words(text);
    let mut scored: Vec<(usize, &String)> = l.iter().map(|x| (words(x).iter().filter(|w| q.contains(w)).count(), x)).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().filter(|(s, _)| *s > 0).take(k).map(|(_, x)| x.clone()).collect()
}

/// How many facts `forget(text)` would remove.
pub fn forget_count(text: &str) -> usize {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return 0;
    }
    all().iter().filter(|f| f.to_lowercase().contains(&t)).count()
}

/// Remove every fact containing `text` (case-insensitive); returns how many.
pub fn forget(text: &str) -> usize {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return 0;
    }
    let facts = all();
    let keep: Vec<String> = facts.iter().filter(|f| !f.to_lowercase().contains(&t)).cloned().collect();
    let removed = facts.len() - keep.len();
    if removed > 0 {
        save(&keep);
    }
    removed
}

/// The facts after a consolidation.
pub fn replace_all(facts: &[String]) {
    save(facts);
}

pub fn remove_exact(fact: &str) {
    let facts = all();
    let keep: Vec<String> = facts.into_iter().filter(|f| f != fact).collect();
    save(&keep);
}

// ---- lessons: how to do things on this computer with fewer steps, learned from earlier mistakes

/// What it had to learn about a shortcoming that is gone: following it now would do harm (scaling a position twice, refusing a flip).
fn outdated(lesson: &str) -> bool {
    let l = lesson.to_lowercase();
    let scale = (l.contains("coordinate") || l.contains("position")) && (l.contains("multipl") || l.contains("scal") || l.contains("1.25"));
    let flip = l.contains("flip") && (l.contains("only") || l.contains("cannot") || l.contains("do not promise"));
    let draw = l.contains("draw") && (l.contains("empty step") || l.contains("rejects an"));
    scale || flip || draw
}

pub fn lessons() -> Vec<String> {
    let all: Vec<String> = std::fs::read_to_string(AiConfig::lessons_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    all.into_iter().filter(|l| !outdated(l)).collect()
}

fn save_lessons(l: &[String]) {
    let _ = write_private(&AiConfig::lessons_path(), &serde_json::to_string_pretty(l).unwrap_or_default());
}

pub fn add_lesson(text: &str) -> bool {
    let t = text.trim();
    if t.len() < 8 || t.len() > 220 {
        return false;
    }
    let mut l = lessons();
    if l.iter().any(|x| x.eq_ignore_ascii_case(t)) {
        return false;
    }
    l.push(t.to_string());
    let n = l.len();
    if n > 40 {
        l.drain(..n - 40);
    }
    save_lessons(&l);
    true
}

pub fn remove_lesson(text: &str) {
    let l: Vec<String> = lessons().into_iter().filter(|x| x != text).collect();
    save_lessons(&l);
}

// ---- the chat itself: plain text turns, kept between sessions

pub fn chat() -> Vec<(String, String)> {
    let v: Vec<serde_json::Value> = std::fs::read_to_string(AiConfig::chat_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    v.iter().filter_map(|x| Some((x["role"].as_str()?.to_string(), x["text"].as_str()?.to_string()))).collect()
}

pub fn chat_push(role: &str, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    let mut v = chat();
    v.push((role.to_string(), text.to_string()));
    let n = v.len();
    if n > 200 {
        v.drain(..n - 200);
    }
    let out: Vec<serde_json::Value> = v.into_iter().map(|(r, t)| serde_json::json!({"role": r, "text": t})).collect();
    let _ = write_private(&AiConfig::chat_path(), &serde_json::to_string(&out).unwrap_or_default());
}

pub fn chat_clear() {
    let _ = std::fs::remove_file(AiConfig::chat_path());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lessons_about_what_was_fixed_are_dropped() {
        for l in ["Screenshots are 1536x864 px; multiply screenshot pixel coordinates by 1.25 to get input click coordinates.", "Scale screenshot pixel coordinates by 1.25 before sending input clicks.", "The gesture tool only performs a single flip and cannot choose its direction, so do not promise backflips or double flips.", "Give every draw step something to draw or say; an empty step makes the whole draw call fail."] {
            assert!(outdated(l), "{l}");
        }
        for l in ["Kitty windows for ytmusic-tui show up as 'ytmusic' in wait_window.", "Check click positions against a fresh screenshot before repeating a click that missed."] {
            assert!(!outdated(l), "{l}");
        }
    }

    #[test]
    fn the_lookup_finds_what_matches_and_stays_small() {
        let dir = std::env::temp_dir().join(format!("oxide-mem-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        for f in ["The user plays the cello on Sundays", "The user prefers dark themes", "The user's cat is called Moos", "The user codes in Rust and uses kitty", "The user lives in Leuven", "The user dislikes loud notification sounds", "The user drinks tea, not coffee"] {
            assert!(add(f));
        }
        let r = relevant("play something on my cello", 4);
        assert!(r.iter().any(|f| f.contains("cello")), "{r:?}");
        assert!(r.len() <= 4);
        let r = relevant("what is the weather", 3);
        assert!(r.len() <= 3);
        assert_eq!(forget_count("cello"), 1);
        {
            use std::os::unix::fs::PermissionsExt;
            chat_push("user", "hello");
            add_lesson("Use wpctl, pactl is not installed.");
            for p in [AiConfig::memory_path(), AiConfig::chat_path(), AiConfig::lessons_path()] {
                assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600, "{}", p.display());
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
