//! What the assistant has learned to do: short instructions it writes down after it found out how something works, one Markdown file
//! each in ~/.config/oxide/ai-skills. It knows their names all the time and reads one when it needs it. The user can write them too.
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::tools::ToolOutput;

fn dir() -> PathBuf {
    oxide_config::ai::path().with_file_name("ai-skills")
}

fn valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= 48 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn definition() -> Value {
    json!({
        "name": "skill",
        "description": "Your own how-to notes. When you worked out how to do something that took several tries (an app's menus, a website's steps, a device, a script), save it so that next time it goes at once: `name` (lowercase-with-dashes), `about` (one line: when to use it), `text` (the steps, commands, scripts). Before a job that fits a skill you have, read it. Update one that turns out wrong. Never put passwords in them.",
        "input_schema": {"type": "object", "properties": {
            "op": {"type": "string", "enum": ["read", "save", "remove"]}, "name": {"type": "string"}, "about": {"type": "string"}, "text": {"type": "string"}
        }, "required": ["op", "name"], "additionalProperties": false}
    })
}

/// name and first line of each
pub fn list() -> Vec<(String, String)> {
    let mut l: Vec<_> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().strip_suffix(".md")?.to_string();
            let text = std::fs::read_to_string(e.path()).ok()?;
            valid(&name).then(|| (name, text.lines().next().unwrap_or("").trim_start_matches('#').trim().chars().take(140).collect()))
        })
        .collect();
    l.sort();
    l.truncate(80);
    l
}

pub fn execute(input: &Value) -> ToolOutput {
    let name = input["name"].as_str().unwrap_or("");
    if !valid(name) {
        return ToolOutput::err("name: lowercase letters, digits and dashes");
    }
    let p = dir().join(format!("{name}.md"));
    match input["op"].as_str() {
        Some("read") => std::fs::read_to_string(p).map_or_else(|_| ToolOutput::err("no such skill"), |t| ToolOutput::ok(t.chars().take(20_000).collect::<String>())),
        Some("save") => {
            let (about, text) = (input["about"].as_str().unwrap_or("").replace('\n', " "), input["text"].as_str().unwrap_or(""));
            if about.trim().is_empty() || text.trim().is_empty() {
                return ToolOutput::err("give `about` and `text`");
            }
            let _ = std::fs::create_dir_all(dir());
            match std::fs::write(p, format!("# {}\n\n{text}\n", about.trim())) {
                Ok(()) => ToolOutput::ok("saved"),
                Err(e) => ToolOutput::err(e.to_string()),
            }
        }
        Some("remove") => std::fs::remove_file(p).map_or_else(|e| ToolOutput::err(e.to_string()), |_| ToolOutput::ok("removed")),
        _ => ToolOutput::err("unknown op"),
    }
}
