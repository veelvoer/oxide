//! Checksums for what is downloaded and run: a file is used only when its SHA-256 matches what its publisher says.
use sha2::{Digest, Sha256};

/// The SHA-256 of a file, as lowercase hex.
pub fn sha256_file(path: &std::path::Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).ok()?;
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The first 64-digit hex number in `text`, from the first place `name` appears (release notes list a file and, next to it, its hash).
pub fn hash_after(text: &str, name: &str) -> Option<String> {
    let from = text.find(name)? + name.len();
    let rest = &text[from..];
    let b = rest.as_bytes();
    let mut i = 0;
    while i + 64 <= b.len() {
        let run = b[i..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
        if run == 64 {
            return Some(rest[i..i + 64].to_lowercase());
        }
        i += run.max(1);
    }
    None
}

/// A `.sha256` file as `sha256sum` writes it ("<hash>  <name>"): the hash.
pub fn first_hash(text: &str) -> Option<String> {
    let t = text.split_whitespace().next()?;
    (t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit())).then(|| t.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_hash_next_to_a_file_name() {
        let h = "a".repeat(64);
        let notes = format!("- [scrcpy-win64-v3.zip](https://x/y)\n  `{h}`\n- other");
        assert_eq!(hash_after(&notes, "scrcpy-win64-v3.zip"), Some(h.clone()));
        assert_eq!(hash_after(&notes, "missing.zip"), None);
        assert_eq!(first_hash(&format!("{h}  file.exe\n")), Some(h));
        assert_eq!(first_hash("not a hash"), None);
    }
}
