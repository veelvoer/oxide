//! Saved window layouts: `oxide-ctl layout save|load|list|delete <name>`. A layout remembers, per app, the workspace and whether
//! the window floats (and where). Loading moves the windows that are open now to those places; apps that are not open are left alone.
use oxide_ipc::{call, Request, Response};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Entry {
    app_id: String,
    workspace: u32,
    floating: bool,
    rect: [i32; 4],
}

fn dir() -> std::path::PathBuf {
    oxide_config::Config::path().with_file_name("layouts")
}

fn file(name: &str) -> Result<std::path::PathBuf, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == ' ') || name.len() > 40 {
        return Err("a layout name is letters, digits, spaces, - and _ (at most 40)".into());
    }
    Ok(dir().join(format!("{name}.json")))
}

fn windows() -> Result<Vec<oxide_ipc::WindowInfo>, String> {
    match call(&Request::GetState) {
        Ok(Response::State { state }) => Ok(state.windows),
        Ok(Response::Error { message }) => Err(message),
        Ok(_) => Err("unexpected answer".into()),
        Err(e) => Err(format!("cannot reach compositor: {e}")),
    }
}

pub fn run(a: &[String]) -> Result<String, String> {
    let name = a.get(1).map(String::as_str).unwrap_or("");
    match a.first().map(String::as_str) {
        Some("list") | None => {
            let mut v: Vec<String> = std::fs::read_dir(dir()).map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_string)).collect()).unwrap_or_default();
            v.sort();
            Ok(v.join("\n"))
        }
        Some("save") => {
            let f = file(name)?;
            let es: Vec<Entry> = windows()?
                .into_iter()
                .filter(|w| !w.app_id.is_empty() && w.workspace < 100)
                .map(|w| Entry { app_id: w.app_id, workspace: w.workspace, floating: w.floating, rect: w.target })
                .collect();
            let _ = std::fs::create_dir_all(dir());
            std::fs::write(&f, serde_json::to_string_pretty(&es).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            Ok(format!("saved \"{name}\" ({} windows)", es.len()))
        }
        Some("delete") => {
            let _ = std::fs::remove_file(file(name)?);
            Ok(format!("deleted \"{name}\""))
        }
        Some("load") => {
            let es: Vec<Entry> = serde_json::from_str(&std::fs::read_to_string(file(name)?).map_err(|_| format!("no layout called \"{name}\""))?).map_err(|e| e.to_string())?;
            let ws = windows()?;
            let mut used = vec![false; ws.len()];
            let mut moved = 0;
            for e in &es {
                let Some(i) = ws.iter().enumerate().position(|(i, w)| !used[i] && w.app_id == e.app_id) else { continue };
                used[i] = true;
                let uid = ws[i].uid;
                let op = |op: &str, workspace: Option<u32>, rect: Option<[i32; 4]>| call(&Request::WindowOp { uid, op: op.into(), workspace, rect });
                if ws[i].workspace != e.workspace {
                    let _ = op("move_to_workspace", Some(e.workspace), None);
                }
                if e.floating {
                    let _ = op("float", None, None);
                    let _ = op("place", None, Some(e.rect));
                } else if ws[i].floating {
                    let _ = op("tile", None, None);
                }
                moved += 1;
            }
            Ok(format!("\"{name}\": {moved} of {} windows put back", es.len()))
        }
        _ => Err("usage: oxide-ctl layout list | save <name> | load <name> | delete <name>".into()),
    }
}
