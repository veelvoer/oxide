//! Shell (Quickshell configs: install, switch, share) and Assistant (the AI) pages.
use std::path::{Path, PathBuf};

use eframe::egui::{self, vec2, Color32, RichText, Sense, Stroke, Ui};
use oxide_config::{ai::AiConfig, shells_dir};

use crate::{icons, system as sys, theme::*, widgets::*, App};

#[derive(Clone, Debug)]
pub struct ShellInfo {
    pub dir_name: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub preview: Option<PathBuf>,
}

#[derive(Default)]
pub struct ShellState {
    pub list: Vec<ShellInfo>,
    pub import_input: String,
    pub confirm_delete: Option<String>,
    pub drop_hover: bool,
    pub ai: Option<AiState>,
}

pub struct AiState {
    pub cfg: AiConfig,
    pub saved: AiConfig,
    pub show_key: bool,
    pub paste_failed: Option<String>,
}

pub fn scan() -> Vec<ShellInfo> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(shells_dir()) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.join("shell.qml").is_file() {
            continue;
        }
        let dir_name = e.file_name().to_string_lossy().into_owned();
        let meta: serde_json::Value = std::fs::read_to_string(p.join("shell.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let preview = ["preview.png", "preview.jpg"].iter().map(|f| p.join(f)).find(|f| f.is_file());
        out.push(ShellInfo {
            name: meta["name"].as_str().unwrap_or(&dir_name).to_string(),
            author: meta["author"].as_str().unwrap_or("").to_string(),
            description: meta["description"].as_str().unwrap_or("").to_string(),
            dir_name,
            preview,
        });
    }
    out.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    out
}

// ------------------------------------------------------------------ importing

fn sanitize(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "shell".into() } else { s }
}

fn find_shell_root(dir: &Path, depth: u32) -> Option<PathBuf> {
    if dir.join("shell.qml").is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find_shell_root(&e.path(), depth - 1))
}

fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest),
        None => PathBuf::from(p),
    }
}

/// Install a shell from a folder, archive (.zip, .tar.gz), download URL or git repository.
pub fn import_shell(src: &str) -> Result<String, String> {
    let src = src.trim().trim_matches('\'').trim_matches('"');
    if src.is_empty() {
        return Err("Nothing to import".into());
    }
    let tmp = std::env::temp_dir().join(format!("oxide-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = (|| -> Result<String, String> {
        let (root_candidates, stem): (PathBuf, String);
        if src.starts_with("http://") || src.starts_with("https://") {
            let url = src.trim_end_matches('/');
            let last = url.rsplit('/').next().unwrap_or("shell").to_string();
            let is_archive = [".zip", ".tar.gz", ".tgz", ".tar"].iter().any(|e| url.ends_with(e));
            if is_archive {
                let file = tmp.join(&last);
                sys::run("curl", &["-fsSL", "-o", &file.to_string_lossy(), url])?;
                let out = tmp.join("x");
                extract(&file, &out)?;
                stem = last.split('.').next().unwrap_or("shell").to_string();
                root_candidates = out;
            } else {
                let out = tmp.join("repo");
                sys::run("git", &["clone", "--depth", "1", url, &out.to_string_lossy()])?;
                let _ = std::fs::remove_dir_all(out.join(".git"));
                stem = last.trim_end_matches(".git").to_string();
                root_candidates = out;
            }
        } else {
            let p = expand(src);
            if p.is_dir() {
                stem = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "shell".into());
                root_candidates = p;
            } else if p.is_file() {
                let out = tmp.join("x");
                extract(&p, &out)?;
                stem = p.file_name().map(|n| n.to_string_lossy().split('.').next().unwrap_or("shell").to_string()).unwrap_or_else(|| "shell".into());
                root_candidates = out;
            } else {
                return Err(format!("{} does not exist", p.display()));
            }
        }
        let root = find_shell_root(&root_candidates, 2).ok_or("No shell.qml found in there. A shell is a folder with a shell.qml file.")?;
        // prefer the name from shell.json, then the folder / archive name
        let meta_name = std::fs::read_to_string(root.join("shell.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["name"].as_str().map(str::to_string));
        let base = sanitize(&meta_name.unwrap_or(stem));
        let mut name = base.clone();
        let mut n = 2;
        while shells_dir().join(&name).exists() {
            name = format!("{base}-{n}");
            n += 1;
        }
        std::fs::create_dir_all(shells_dir()).map_err(|e| e.to_string())?;
        sys::run("cp", &["-a", &root.to_string_lossy(), &shells_dir().join(&name).to_string_lossy()])?;
        let _ = std::fs::remove_dir_all(shells_dir().join(&name).join(".git"));
        Ok(name)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

fn extract(file: &Path, out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let name = file.to_string_lossy().to_lowercase();
    if name.ends_with(".zip") {
        sys::run("unzip", &["-q", &file.to_string_lossy(), "-d", &out.to_string_lossy()]).map(|_| ())
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") || name.ends_with(".tar") {
        sys::run("tar", &["-xf", &file.to_string_lossy(), "-C", &out.to_string_lossy()]).map(|_| ())
    } else {
        Err("Unsupported file type (use a folder, .zip or .tar.gz)".into())
    }
}

/// Export an installed shell as a zip next to the user's downloads.
fn export_shell(dir_name: &str) -> Result<String, String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let dest_dir = if Path::new(&format!("{home}/Downloads")).is_dir() { format!("{home}/Downloads") } else { home };
    let file = format!("{dest_dir}/oxide-shell-{dir_name}.zip");
    let _ = std::fs::remove_file(&file);
    let parent = shells_dir();
    let out = std::process::Command::new("zip").current_dir(&parent).args(["-qr", &file, dir_name]).output().map_err(|_| "zip is not installed".to_string())?;
    if out.status.success() { Ok(format!("Saved {file}")) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
}

// ------------------------------------------------------------------ the Shell page

pub fn page(app: &mut App, ui: &mut Ui) {
    page_header(ui, "puzzle-outline", "Shell", "Bar, panels and assistant");
    let ctx = app.ctx.clone();

    // files dropped on the window
    app.shells.drop_hover = ctx.input(|i| !i.raw.hovered_files.is_empty());
    let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
    for p in dropped {
        let src = p.to_string_lossy().into_owned();
        app.jobs.spawn(&ctx, "Import", move || import_shell(&src).map(|n| format!("Added {n}")));
    }
    if app.shells.list.is_empty() {
        app.shells.list = scan();
    }

    card(ui, "", |ui| {
        toggle_row(ui, "Run a shell", "Starts your bar, panels and notifications with Oxide.", false, &mut app.cfg.shell.enabled);
        row_full(ui, Some("refresh"), "Restart shell", "", "Use after editing the shell's files.", true, |ui| {
            if ghost_button(ui, "Restart").clicked() {
                let _ = oxide_ipc::call(&oxide_ipc::Request::RestartShell);
                app.say("Shell restarted");
            }
        });
    });

    let active = app.cfg.shell.active.clone();
    let list = app.shells.list.clone();
    card(ui, "Installed", |ui| {
        if list.is_empty() {
            ui.add_space(16.0);
            ui.label(RichText::new("No shells installed yet. Add one below.").color(MUTED()));
            ui.add_space(16.0);
        }
        for (n, s) in list.iter().enumerate() {
            let is_active = s.dir_name == active;
            let last = n + 1 == list.len();
            ui.horizontal(|ui| {
                ui.set_min_height(76.0);
                // thumbnail
                let (rect, _) = ui.allocate_exact_size(vec2(112.0, 63.0), Sense::hover());
                ui.painter().rect_filled(rect, radius(10), DEEP());
                match &s.preview {
                    Some(p) => {
                        ui.put(rect, egui::Image::new(format!("file://{}", p.display())).fit_to_exact_size(rect.size()).corner_radius(radius(10)));
                    }
                    None => icons::paint(ui, "puzzle-outline", egui::Rect::from_center_size(rect.center(), vec2(26.0, 26.0)), VIOLET()),
                }
                if is_active {
                    ui.painter().rect_stroke(rect, radius(10), Stroke::new(2.0, ACCENT()), egui::StrokeKind::Outside);
                }
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    // leave room for the buttons on the right
                    ui.set_max_width((ui.available_width() - 210.0).max(120.0));
                    ui.add_space(10.0);
                    ui.label(RichText::new(&s.name).family(medium()).size(16.0));
                    let sub = if s.author.is_empty() { s.description.clone() } else { format!("by {}  -  {}", s.author, s.description) };
                    ui.add(egui::Label::new(RichText::new(sub).small().color(MUTED())).truncate());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_active {
                        tag(ui, "active", GOOD());
                    } else if primary_button(ui, "Use").clicked() {
                        app.cfg.shell.active = s.dir_name.clone();
                        app.cfg.shell.enabled = true;
                        app.cfg.own.shell = s.dir_name != "oxide";
                        if app.cfg.own.shell && app.cfg.theme.preset != "auto" {
                            // a shell of your own brings its own wallpaper: the colors follow it
                            app.cfg.theme.preset = "auto".into();
                            app.cfg.theme.accent = None;
                        }
                        app.save();
                        app.say(format!("Switched to {}", s.name));
                    }
                    if app.shells.confirm_delete.as_deref() == Some(s.dir_name.as_str()) {
                        if ghost_button(ui, "Cancel").clicked() {
                            app.shells.confirm_delete = None;
                        }
                        if ui.add(egui::Button::new(RichText::new("Delete").color(ON_ACCENT()).family(medium())).fill(BAD())).clicked() {
                            let _ = std::fs::remove_dir_all(shells_dir().join(&s.dir_name));
                            app.shells.confirm_delete = None;
                            app.shells.list = scan();
                        }
                    } else if !is_active {
                        let del = ui.add(egui::Button::new("").fill(Color32::TRANSPARENT).min_size(vec2(32.0, 30.0)));
                        icons::paint(ui, "delete-outline", egui::Rect::from_center_size(del.rect.center(), vec2(18.0, 18.0)), MUTED());
                        if del.on_hover_text("Delete").clicked() {
                            app.shells.confirm_delete = Some(s.dir_name.clone());
                        }
                    }
                    if app.advanced {
                        let ex = ui.add(egui::Button::new("").fill(Color32::TRANSPARENT).min_size(vec2(32.0, 30.0)));
                        icons::paint(ui, "upload", egui::Rect::from_center_size(ex.rect.center(), vec2(18.0, 18.0)), MUTED());
                        if ex.on_hover_text("Export as .zip to share").clicked() {
                            let name = s.dir_name.clone();
                            app.jobs.spawn(&ctx, "Export", move || export_shell(&name));
                        }
                    }
                    let fo = ui.add(egui::Button::new("").fill(Color32::TRANSPARENT).min_size(vec2(32.0, 30.0)));
                    icons::paint(ui, "folder-open-outline", egui::Rect::from_center_size(fo.rect.center(), vec2(18.0, 18.0)), MUTED());
                    if fo.on_hover_text("Open the folder").clicked() {
                        let p = shells_dir().join(&s.dir_name);
                        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
                    }
                });
            });
            if !last {
                let y = ui.cursor().top();
                let x = ui.max_rect().x_range();
                ui.painter().hline(x, y, Stroke::new(1.0, BORDER().linear_multiply(0.7)));
            }
        }
    });

    card(ui, "Add a shell", |ui| {
        ui.add_space(12.0);
        // drop zone
        let h = tween(ui.ctx(), "dropzone", if app.shells.drop_hover { 1.0 } else { 0.0 }, 0.15);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
        ui.painter().rect_filled(rect, radius(14), lerp_color(DEEP(), ACCENT().linear_multiply(0.22), h));
        let stroke_col = lerp_color(BORDER(), ACCENT(), h);
        // dashed outline
        let r = rect.shrink(1.0);
        let dash = |a: egui::Pos2, b: egui::Pos2| {
            ui.painter().add(egui::Shape::dashed_line(&[a, b], Stroke::new(1.5, stroke_col), 7.0, 5.0));
        };
        dash(r.left_top(), r.right_top());
        dash(r.right_top(), r.right_bottom());
        dash(r.right_bottom(), r.left_bottom());
        dash(r.left_bottom(), r.left_top());
        icons::paint(ui, "upload", egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.center().y - 14.0), vec2(30.0, 30.0)), lerp_color(MUTED(), ACCENT(), h));
        ui.painter().text(egui::pos2(rect.center().x, rect.center().y + 20.0), egui::Align2::CENTER_CENTER, "Drop a folder or .zip here", egui::FontId::proportional(14.5), lerp_color(MUTED(), TEXT(), h));
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            let w = ui.available_width() - 110.0;
            let r = ui.add(egui::TextEdit::singleline(&mut app.shells.import_input).hint_text("Folder, .zip, download link or git address").desired_width(w));
            let go = primary_button(ui, "Import").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if go && !app.shells.import_input.trim().is_empty() {
                let src = std::mem::take(&mut app.shells.import_input);
                app.jobs.spawn(&ctx, "Import", move || import_shell(&src).map(|n| format!("Added {n}")));
            }
        });
        ui.add_space(8.0);
        let own = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config/quickshell/shell.qml");
        if own.is_file() {
            row_full(ui, Some("import"), "Your Quickshell config", "", "Copies ~/.config/quickshell so you can try it with Oxide.", true, |ui| {
                if ghost_button(ui, "Import").clicked() {
                    let src = own.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                    app.jobs.spawn(&ctx, "Import", move || import_shell(&src).map(|n| format!("Added {n}")));
                }
            });
        }
        row_full(ui, Some("folder-open-outline"), "Shells folder", &shells_dir().display().to_string(), "", true, |ui| {
            if ghost_button(ui, "Open").clicked() {
                let _ = std::fs::create_dir_all(shells_dir());
                let _ = std::process::Command::new("xdg-open").arg(shells_dir()).spawn();
            }
        });
    });
    if app.jobs.busy() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Working...").color(MUTED()));
        });
    }
}

// ------------------------------------------------------------------ the Assistant page

const MODELS: [(&str, &str, &str); 4] = [
    ("claude-haiku-5-5", "Haiku 5.5", "Fastest and cheapest. The default."),
    ("claude-sonnet-5-5", "Sonnet 5.5", "Smarter, a bit slower."),
    ("claude-opus-5-5", "Opus 5.5", "Most capable for hard tasks."),
    ("claude-fable-5-1", "Fable 5.1", "Most powerful, slower, pricier."),
];

pub fn assistant(app: &mut App, ui: &mut Ui) {
    page_header(ui, "robot-outline", "Assistant", "AI that can control this computer");
    let ctx = app.ctx.clone();
    let adv = app.advanced;
    let mut toast: Option<String> = None;
    let st = app.shells.ai.get_or_insert_with(|| {
        let c = AiConfig::load();
        AiState { saved: c.clone(), cfg: c, show_key: false, paste_failed: None }
    });
    let has_key = st.cfg.key().is_some();

    card(ui, "", |ui| {
        row_full(ui, Some("robot-outline"), "Press Super+A to talk to it", "", "Opens the assistant panel in the shell. It can change settings, start apps, adjust volume, manage Wi-Fi and more.", true, |ui| {
            tag(ui, if has_key { "ready" } else { "needs a key" }, if has_key { GOOD() } else { WARN() });
        });
    });

    companion_card(ui);
    memory_card(ui);

    card(ui, "Name", |ui| {
        text_row(ui, "Its name", "What you call it. It answers to it and shows it in the chat.", true, &mut st.cfg.name, "Oxide");
    });

    card(ui, "Anthropic account", |ui| {
        row_full(ui, Some("key-variant"), "API key", "", "Stored in ~/.config/oxide/ai.toml, readable only by you. Or set ANTHROPIC_API_KEY.", false, |ui| {
            // Ctrl+V depends on the toolkit's clipboard; this reads the clipboard directly
            if ghost_button(ui, "Paste").on_hover_text("Fill in the key from your clipboard").clicked() {
                st.paste_failed = None;
                let run = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).output().ok().filter(|o| o.status.success() && !o.stdout.is_empty() && o.stdout.len() < 1000 && std::str::from_utf8(&o.stdout).is_ok());
                // the live clipboard first; if its owner is gone, fall back to the newest entry of the clipboard history
                let got = run("wl-paste", &["--no-newline"]).or_else(|| run("oxide-ctl", &["clip", "latest"]));
                match got {
                    Some(o) => st.cfg.api_key = String::from_utf8_lossy(&o.stdout).trim().to_string(),
                    None => st.paste_failed = Some("Nothing to paste: copy the key first.".into()),
                }
            }
            let eye = ui.add(egui::Button::new("").fill(Color32::TRANSPARENT).min_size(vec2(30.0, 28.0)));
            icons::paint(ui, if st.show_key { "eye-off-outline" } else { "eye-outline" }, egui::Rect::from_center_size(eye.rect.center(), vec2(18.0, 18.0)), MUTED());
            if eye.clicked() {
                st.show_key = !st.show_key;
            }
            ui.add(egui::TextEdit::singleline(&mut st.cfg.api_key).password(!st.show_key).hint_text("sk-ant-...").desired_width(260.0));
        });
        if let Some(m) = &st.paste_failed {
            ui.label(RichText::new(m.as_str()).color(WARN()).size(12.0));
        }
        row_full(ui, Some("lock-outline"), "Get a key", "", "Create one in the Anthropic console.", true, |ui| {
            if ghost_button(ui, "Open console").clicked() {
                let _ = std::process::Command::new("xdg-open").arg("https://console.anthropic.com/settings/keys").spawn();
            }
        });
    });

    card(ui, "Model", |ui| {
        for (i, (id, name, blurb)) in MODELS.iter().enumerate() {
            let selected = st.cfg.model == *id;
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            let t = tween(ui.ctx(), ("model", i), if selected { 1.0 } else if resp.hovered() { 0.4 } else { 0.0 }, 0.14);
            ui.painter().rect_filled(rect.shrink2(vec2(0.0, 3.0)), radius(12), lerp_color(Color32::TRANSPARENT, ACCENT().linear_multiply(0.18), t));
            ui.painter().text(egui::pos2(rect.left() + 14.0, rect.center().y - 8.0), egui::Align2::LEFT_CENTER, *name, egui::FontId::proportional(15.0), TEXT());
            ui.painter().text(egui::pos2(rect.left() + 14.0, rect.center().y + 10.0), egui::Align2::LEFT_CENTER, *blurb, egui::FontId::proportional(12.0), MUTED());
            if selected {
                icons::paint(ui, "check", egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), vec2(20.0, 20.0)), ACCENT());
            }
            if resp.clicked() {
                st.cfg.model = id.to_string();
            }
            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        if adv && !st.cfg.model.contains("haiku") {
            let opts = [("low".to_string(), "Quick"), ("medium".to_string(), "Balanced"), ("high".to_string(), "Thorough")];
            choice_row(ui, "Thinking", "How hard it thinks before answering.", true, &mut st.cfg.effort, &opts);
        }
    });

    card(ui, "What it may do without asking", |ui| {
        let opts = [("ask".to_string(), "Ask every time"), ("safe".to_string(), "Ask for risky"), ("full".to_string(), "Never ask")];
        choice_row(ui, "Permission", "Ask every time: you approve each action. Ask for risky: reading and simple window actions run directly. Never ask: full control.", !adv, &mut st.cfg.permission, &opts);
        if st.cfg.permission == "full" {
            row_full(ui, Some("alert-circle-outline"), "Full control is on", "The assistant can run any command without asking. Only use this if you trust it.", "", !adv, |_| {});
        }
        if adv {
            toggle_row(ui, "Run commands", "Lets it use the shell.", false, &mut st.cfg.allow_shell);
            toggle_row(ui, "Use mouse and keyboard", "Lets it click and type for you.", false, &mut st.cfg.allow_input);
            toggle_row(ui, "Look at the screen", "Lets it take screenshots.", false, &mut st.cfg.allow_screenshot);
            toggle_row(ui, "Change Oxide settings", "Lets it edit your desktop settings.", true, &mut st.cfg.allow_config);
        }
    });

    if adv {
        card(ui, "Cost and memory", |ui| {
        let mut turns = st.cfg.history_turns as i64;
        slider_row(ui, "Conversation memory", "How many of your last requests it keeps in mind. Fewer is cheaper.", false, &mut turns, 1..=20, "");
        st.cfg.history_turns = turns as u32;
        let mut cap = st.cfg.cost_cap;
        slider_row(ui, "Cost limit per request", "When one request has cost this much it asks whether to go on.", false, &mut cap, 0.05..=5.0, " $");
        st.cfg.cost_cap = (cap * 100.0).round() / 100.0;
        toggle_row(ui, "Learn about me", "Remembers lasting facts, like the apps you prefer. They live in ~/.config/oxide/ai-memory.json.", false, &mut st.cfg.learn);
        toggle_row(ui, "Web", "Lets it look things up online and use websites in its own browser window.", true, &mut st.cfg.allow_web);
    });

    card(ui, "Advanced", |ui| {
            row_full(ui, Some("text-box-outline"), "Extra instructions", "", "Added to its built-in instructions, e.g. your preferred apps.", false, |_| {});
            ui.add(egui::TextEdit::multiline(&mut st.cfg.instructions).desired_rows(3).desired_width(f32::INFINITY).hint_text("Example: Always use firefox for browsing."));
            ui.add_space(10.0);
            text_row(ui, "API address", "Change only for a proxy or compatible service.", false, &mut st.cfg.base_url, "https://api.anthropic.com");
            toggle_row(ui, "Retry on another model", "If a safety check declines a request, let the API try another model.", true, &mut st.cfg.fallbacks);
        });
    }

    card(ui, "Use it in your own Quickshell", |ui| {
        ui.add_space(10.0);
        ui.label(RichText::new("The assistant is two small files you can copy into any Quickshell config:").small().color(MUTED()));
        ui.add_space(6.0);
        let snippet = "AIClient { id: ai }            // AIClient.qml\nAIPanel { ai: ai; shown: open } // AIPanel.qml (optional UI)\nai.send(\"turn the volume down\")";
        egui::Frame::new().fill(DEEP()).corner_radius(radius(10)).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(snippet).monospace().small().color(COPPER()));
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, "Copy snippet").clicked() {
                ui.ctx().copy_text(snippet.to_string());
                toast = Some("Snippet copied".into());
            }
            if ghost_button(ui, "Open the files").clicked() {
                let _ = std::process::Command::new("xdg-open").arg(shells_dir().join(&app.cfg.shell.active)).spawn();
            }
        });
        ui.add_space(10.0);
    });

    // save / test bar for this page
    let st = app.shells.ai.as_mut().unwrap();
    // changes are kept as you make them (like the other pages), once a slider or drag is released
    if st.cfg != st.saved && !ctx.input(|i| i.pointer.any_down()) && st.cfg.save().is_ok() {
        st.saved = st.cfg.clone();
    }
    let changed = st.cfg != st.saved;
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        if ui.add_enabled(changed, egui::Button::new(RichText::new("Save").color(ON_ACCENT()).family(medium())).fill(ACCENT())).clicked() {
            match st.cfg.save() {
                Ok(()) => {
                    st.saved = st.cfg.clone();
                    toast = Some("Assistant settings saved".into());
                }
                Err(e) => toast = Some(format!("Could not save: {e}")),
            }
        }
        if ghost_button(ui, "Test connection").clicked() {
            let cfg = st.cfg.clone();
            let _ = cfg.save();
            st.saved = st.cfg.clone();
            app.jobs.spawn(&ctx, "Assistant", || {
                let out = std::process::Command::new("oxide-ai").arg("--check").output().map_err(|_| "oxide-ai is not installed".to_string())?;
                let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "no answer".to_string())?;
                if v["ok"].as_bool() == Some(true) { Ok(v["message"].as_str().unwrap_or("Connected").to_string()) } else { Err(v["message"].as_str().unwrap_or("failed").to_string()) }
            });
        }
        if changed {
            ui.label(RichText::new("unsaved").color(WARN()));
        }
    });
    if let Some(t) = toast {
        app.say(t);
    }
}

fn companion_path() -> std::path::PathBuf {
    oxide_config::Config::path().with_file_name("companion.json")
}

/// The companion (Super+Shift+A): its settings live in companion.json, which the shell watches, so changes show at once.
fn companion_card(ui: &mut Ui) {
    let id = egui::Id::new("companion-json");
    let stamp_id = id.with("stamp");
    let disk_stamp = std::fs::metadata(companion_path()).and_then(|m| m.modified()).ok();
    let known: Option<Option<std::time::SystemTime>> = ui.data(|d| d.get_temp(stamp_id));
    // the file changed behind our back (the assistant changed its avatar or color): read it again
    let mut v: serde_json::Value = ui
        .data(|d| d.get_temp(id))
        .filter(|_| known == Some(disk_stamp))
        .unwrap_or_else(|| std::fs::read_to_string(companion_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({})));
    // and look again in a second (the avatars list and the current look follow what the assistant does)
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    let before = v.clone();
    let flag = |v: &serde_json::Value, k: &str, d: bool| v[k].as_bool().unwrap_or(d);
    card(ui, "Companion", |ui| {
        row_full(ui, Some("robot-outline"), "Press Super+Shift+A", "", "A small character appears on your desktop. Talk or type to it; it uses the same assistant, sees your windows and can run your computer. Drag it anywhere, right-click for its menu.", false, |_| {});
        let mut auto = flag(&v, "autostart", false);
        toggle_row(ui, "Show it when I log in", "Otherwise it waits until you press Super+Shift+A.", false, &mut auto);
        v["autostart"] = serde_json::json!(auto);
        let mut on = flag(&v, "proactiveEnabled", true);
        toggle_row(ui, "Speak up when something matters", "A crash, a program using the whole processor, a nearly full disk or memory, a low battery. Never in full screen, at most one note every few minutes.", false, &mut on);
        v["proactiveEnabled"] = serde_json::json!(on);
        if on {
            let mut p = v["proactive"].clone();
            if !p.is_object() {
                p = serde_json::json!({});
            }
            for (key, name, sub, d) in [("crashes", "Crashes", "A program quit unexpectedly.", true), ("resources", "Processor, memory, disk", "Something uses far too much.", true), ("battery", "Battery", "It is nearly empty and not charging.", true), ("layout", "Messy windows", "Offer to tidy windows lying on top of each other.", false)] {
                let mut b = p[key].as_bool().unwrap_or(d);
                toggle_row(ui, name, sub, false, &mut b);
                p[key] = serde_json::json!(b);
            }
            v["proactive"] = p;
        }
        let mut shows = flag(&v, "showActions", true);
        toggle_row(ui, "Show what it does", "When it works for you it walks to the button it would press (volume, launcher, notifications ...) and presses it, so you see it. Costs nothing: it only watches what it does anyway.", false, &mut shows);
        v["showActions"] = serde_json::json!(shows);
        let mut wander = flag(&v, "wander", true);
        toggle_row(ui, "Wander around", "When nothing is going on it takes a stroll, sits on a window, stretches. Costs nothing, a little processor while it moves.", false, &mut wander);
        v["wander"] = serde_json::json!(wander);
        let mut voice = flag(&v, "voiceReplies", false);
        toggle_row(ui, "Speak its answers", "Out loud, when you spoke to it (and everything it says on its own). Needs a speech engine, see below.", false, &mut voice);
        v["voiceReplies"] = serde_json::json!(voice);
        if voice {
            let mut always = flag(&v, "voiceAlways", false);
            toggle_row(ui, "Also when you typed", "", false, &mut always);
            v["voiceAlways"] = serde_json::json!(always);
        }
        let mut sleep = v["sleepMinutes"].as_f64().unwrap_or(8.0).to_string().replace(".0", "");
        choice_row(ui, "Falls asleep after", "It wakes when you touch it or speak to it.", false, &mut sleep, &[("2".to_string(), "2 min"), ("8".to_string(), "8 min"), ("30".to_string(), "30 min"), ("0".to_string(), "never")]);
        v["sleepMinutes"] = serde_json::json!(sleep.parse::<f64>().unwrap_or(8.0));
        let mut size = format!("{}", v["size"].as_f64().unwrap_or(1.0)).replace(".0", "");
        choice_row(ui, "Size", "", true, &mut size, &[("0.8".to_string(), "Small"), ("1".to_string(), "Normal"), ("1.3".to_string(), "Large")]);
        v["size"] = serde_json::json!(size.parse::<f64>().unwrap_or(1.0));
    });
    avatars_card(ui, &mut v);
    // what voice needs, asked once when the page opens
    let vc: serde_json::Value = ui.data(|d| d.get_temp(id.with("voice"))).unwrap_or_else(|| {
        let out = std::process::Command::new("oxide-ai").arg("--voice-check").output().ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_else(|| serde_json::json!({"error": "oxide-ai is not installed"}));
        out
    });
    ui.data_mut(|d| d.insert_temp(id.with("voice"), vc.clone()));
    card(ui, "Voice", |ui| {
        let yes = |b: bool| if b { "found" } else { "missing" };
        row_full(ui, Some("microphone"), "Microphone", "", &vc["mic"].as_str().map_or("None found: install pipewire (pw-record) or alsa-utils".to_string(), |m| format!("Recording with {m}")), false, |_| {});
        row_full(ui, None, "Speech to text", "", vc["stt_hint"].as_str().filter(|s| !s.is_empty()).unwrap_or("Your words become text on this computer (nothing is sent anywhere)."), false, |ui| {
            tag(ui, yes(vc["stt"].as_bool().unwrap_or(false)), if vc["stt"].as_bool().unwrap_or(false) { GOOD() } else { WARN() });
        });
        row_full(ui, None, "Text to speech", "", vc["tts_hint"].as_str().filter(|s| !s.is_empty()).unwrap_or("Answers are spoken with a speech engine on this computer."), true, |ui| {
            tag(ui, yes(vc["tts"].as_bool().unwrap_or(false)), if vc["tts"].as_bool().unwrap_or(false) { GOOD() } else { WARN() });
        });
    });
    if v != before {
        let _ = std::fs::write(companion_path(), serde_json::to_string_pretty(&v).unwrap_or_default());
    }
    let new_stamp = std::fs::metadata(companion_path()).and_then(|m| m.modified()).ok();
    ui.data_mut(|d| {
        d.insert_temp(stamp_id, new_stamp);
        d.insert_temp(id, v);
    });
}


/// What it knows about you: the profile card, its personality and how much it remembers. Everything it sends along with a request
/// from this is a few hundred characters, however much it has learned (the facts are only looked up when they match a request).
fn memory_card(ui: &mut Ui) {
    let id = egui::Id::new("ai-memory-card");
    let cached: Option<(std::time::Instant, oxide_config::ai::Profile, usize, usize)> = ui.data(|d| d.get_temp(id));
    let (at, profile, facts, lessons) = match cached {
        Some(c) if c.0.elapsed() < std::time::Duration::from_secs(2) => c,
        _ => {
            let facts = std::fs::read_to_string(AiConfig::memory_path()).ok().and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).map_or(0, |v| v.len());
            let lessons = std::fs::read_to_string(AiConfig::lessons_path()).ok().and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).map_or(0, |v| v.len());
            (std::time::Instant::now(), oxide_config::ai::Profile::load(), facts, lessons)
        }
    };
    ui.data_mut(|d| d.insert_temp(id, (at, profile.clone(), facts, lessons)));
    let confirm_id = id.with("confirm");
    let mut confirm: bool = ui.data(|d| d.get_temp(confirm_id)).unwrap_or(false);
    card(ui, "What it knows about you", |ui| {
        let days = profile.days_known();
        let known = if profile.turns == 0 { "You have not talked yet.".to_string() } else { format!("Known for {} day{}, {} requests. {} facts and {} tips remembered.", days, if days == 1 { "" } else { "s" }, profile.turns, facts, lessons) };
        row_full(ui, Some("robot-outline"), "Getting to know you", &known, "", false, |_| {});
        let card_text = if profile.card.is_empty() { "Not written yet: it writes this after a few conversations.".to_string() } else { profile.card.clone() };
        row_full(ui, None, "About you", &card_text, "", false, |_| {});
        if !profile.style.is_empty() {
            row_full(ui, None, "How you like it to behave", &profile.style, "", false, |_| {});
        }
        let word = |v: i32, w: [&str; 6]| w[v.clamp(0, 5) as usize].to_string();
        let traits = format!(
            "Humor: {}  ·  Directness: {}  ·  Warmth: {}  ·  Length: {}",
            word(profile.humor, ["none", "rare", "dry", "playful", "witty", "jokey"]),
            word(profile.directness, ["very gentle", "gentle", "balanced", "direct", "blunt", "very blunt"]),
            word(profile.warmth, ["cool", "reserved", "friendly", "warm", "very warm", "affectionate"]),
            word(profile.chattiness, ["terse", "brief", "short", "talkative", "chatty", "very chatty"])
        );
        row_full(ui, None, "Its personality", &format!("{traits}\nIt grows slowly from how you talk to it."), "", false, |_| {});
        row_full(ui, None, "Forget everything", "Deletes what it knows about you and starts its personality again. Your chats stay.", "", true, |ui| {
            if confirm {
                if ghost_button(ui, "Cancel").clicked() {
                    confirm = false;
                }
                ui.add_space(6.0);
                if primary_button(ui, "Forget it all").clicked() {
                    for p in [AiConfig::memory_path(), AiConfig::lessons_path(), AiConfig::profile_path()] {
                        let _ = std::fs::remove_file(p);
                    }
                    confirm = false;
                }
            } else if ghost_button(ui, "Forget").clicked() {
                confirm = true;
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(confirm_id, confirm));
}


// ------------------------------------------------------------------ the avatars of the mascot

#[derive(Clone, Default)]
struct AvatarUi {
    renaming: bool,
    rename: String,
    confirm_delete: bool,
    photo: String,
    shape: String,
    anim: String,
    adjust: bool,
    msg: String,
}

/// A picture is shown cut square from its middle (like the shell does it): the uv rectangle that does that.
fn crop_uv(path: &std::path::Path) -> egui::Rect {
    thread_local! {
        static DIMS: std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, (u32, u32)>> = Default::default();
    }
    let (w, h) = DIMS.with(|d| *d.borrow_mut().entry(path.to_path_buf()).or_insert_with(|| image::image_dimensions(path).unwrap_or((1, 1))));
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    if w > h {
        let m = (1.0 - h / w) / 2.0;
        egui::Rect::from_min_max(egui::pos2(m, 0.0), egui::pos2(1.0 - m, 1.0))
    } else {
        let m = (1.0 - w / h) / 2.0;
        egui::Rect::from_min_max(egui::pos2(0.0, m), egui::pos2(1.0, 1.0 - m))
    }
}

/// Paint an avatar (a still of it: the photo cut to its shape, or the drawing with its parts) into `rect`.
fn paint_avatar(ui: &mut Ui, rect: egui::Rect, m: Option<&serde_json::Value>) {
    use oxide_config::avatars;
    let Some(m) = m else {
        // the original robot
        crate::icons::paint(ui, "robot-outline", rect.shrink(rect.width() * 0.18), ACCENT());
        return;
    };
    let uri = |f: &str| format!("file://{}", avatars::dir().join(f).display());
    if m["kind"] == "photo" {
        let Some(f) = m["photo"].as_str() else { return };
        let r = match m["shape"].as_str() {
            Some("square") => radius(4),
            Some("rounded") => egui::CornerRadius::same((rect.width() * 0.18) as u8),
            _ => egui::CornerRadius::same((rect.width() / 2.0) as u8),
        };
        egui::Image::new(uri(f)).uv(crop_uv(&avatars::dir().join(f))).fit_to_exact_size(rect.size()).corner_radius(r).paint_at(ui, rect);
        return;
    }
    let mut layer = |f: &str| {
        egui::Image::new(uri(f)).fit_to_exact_size(rect.size()).paint_at(ui, rect);
    };
    let parts = m["parts"].as_array().cloned().unwrap_or_default();
    for p in parts.iter().filter(|p| p["behind"].as_bool() == Some(true)) {
        if let Some(f) = p["file"].as_str() {
            layer(f);
        }
    }
    if let Some(f) = m["files"]["default"].as_str() {
        layer(f);
    }
    for p in parts.iter().filter(|p| p["behind"].as_bool() != Some(true)) {
        if let Some(f) = p["file"].as_str() {
            layer(f);
        }
    }
}

/// The gallery: a picture of every avatar (and of the original robot) to choose from, rename or delete, and a way to make one
/// from a photo (a path, or drop a picture on this window).
fn avatars_card(ui: &mut Ui, v: &mut serde_json::Value) {
    use oxide_config::avatars;
    let st_id = egui::Id::new("avatar-ui");
    let mut st: AvatarUi = ui.data(|d| d.get_temp(st_id)).unwrap_or_else(|| AvatarUi { shape: "circle".into(), anim: "alive".into(), ..Default::default() });
    let names = avatars::names();
    let mut cur = v["avatar"].as_str().unwrap_or("").to_string();
    if !cur.is_empty() && !names.contains(&cur) {
        cur.clear();
    }
    // a picture dropped on the window becomes an avatar
    let dropped = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| !p.as_os_str().is_empty()));
    if let Some(p) = dropped {
        st.photo = p.display().to_string();
        let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("photo").to_string();
        match avatars::from_photo(&name, &st.photo, &st.shape, &st.anim, None, None) {
            Ok(n) => {
                cur = n.clone();
                st.msg = format!("Made \"{n}\" from the photo.");
            }
            Err(e) => st.msg = e,
        }
    }
    card(ui, "Avatars", |ui| {
        ui.add_space(4.0);
        crate::pages::note(ui, "Ask the assistant to draw itself a new look, or make one from your own photo below. Every avatar moves: it breathes, hops, blinks and reacts like the robot does.");
        ui.add_space(6.0);
        let cols = 4usize;
        let gap = 10.0;
        let w = ((ui.available_width() - 28.0 - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(80.0);
        let h = w + 30.0;
        let entries: Vec<(String, String)> = std::iter::once((String::new(), "Original robot".to_string())).chain(names.iter().map(|n| (n.clone(), n.clone()))).collect();
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.vertical(|ui| {
                for row in entries.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (key, label) in row {
                            let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                            if resp.clicked() {
                                cur = key.clone();
                                st.renaming = false;
                                st.confirm_delete = false;
                            }
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let selected = *key == cur;
                            let sel = tween(ui.ctx(), resp.id.with("sel"), selected as u8 as f32, 0.16);
                            let hov = tween(ui.ctx(), resp.id.with("hov"), resp.hovered() as u8 as f32, 0.12);
                            let r = if expressive() { egui::CornerRadius::same(18) } else { radius(8) };
                            let p = ui.painter();
                            p.rect_filled(rect, r, lerp_color(lerp_color(CARD(), CARD_HOVER(), hov), lerp_color(CARD(), ACCENT(), 0.10), sel));
                            p.rect_stroke(rect, r, Stroke::new(1.0 + sel, lerp_color(BORDER(), ACCENT(), sel)), egui::StrokeKind::Inside);
                            let pic = egui::Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(w - 16.0, w - 16.0));
                            ui.painter().rect_filled(pic, radius(8), DEEP());
                            let m = if key.is_empty() { None } else { avatars::read(key) };
                            paint_avatar(ui, pic.shrink(4.0), m.as_ref());
                            ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 14.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.5), if selected { TEXT() } else { MUTED() });
                        }
                    });
                    ui.add_space(gap);
                }
            });
        });
        // what can be done with the chosen one
        if !cur.is_empty() {
            let m = avatars::read(&cur);
            let photo = m.as_ref().is_some_and(|m| m["kind"] == "photo");
            row(ui, &format!("{cur}"), if photo { "Made from a photo." } else { "Drawn by the assistant." }, !photo, |ui| {
                if st.renaming {
                    ui.add(egui::TextEdit::singleline(&mut st.rename).desired_width(130.0));
                    if primary_button(ui, "Rename").clicked() {
                        match avatars::rename(&cur, &st.rename) {
                            Ok(n) => {
                                cur = n;
                                st.renaming = false;
                                st.msg.clear();
                            }
                            Err(e) => st.msg = e,
                        }
                    }
                    if ghost_button(ui, "Cancel").clicked() {
                        st.renaming = false;
                    }
                } else if st.confirm_delete {
                    if primary_button(ui, "Really delete").clicked() {
                        let _ = avatars::delete(&cur);
                        cur.clear();
                        st.confirm_delete = false;
                    } else if ghost_button(ui, "Keep it").clicked() {
                        st.confirm_delete = false;
                    }
                } else {
                    if ghost_button(ui, "Delete").clicked() {
                        st.confirm_delete = true;
                    }
                    if ghost_button(ui, "Rename").clicked() {
                        st.renaming = true;
                        st.rename = cur.clone();
                    }
                }
            });
            // a photo: its shape and animation, and where its eyes and mouth are
            if let (true, Some(mut m)) = (photo, m) {
                let before = m.clone();
                let mut shape = m["shape"].as_str().unwrap_or("circle").to_string();
                choice_row(ui, "Shape", "", false, &mut shape, &[("circle".to_string(), "Circle"), ("rounded".to_string(), "Rounded"), ("square".to_string(), "Square")]);
                m["shape"] = serde_json::json!(shape);
                let mut anim = m["anim"].as_str().unwrap_or("alive").to_string();
                choice_row(ui, "Animation", "Gentle: breathing and swaying. Alive: also blinking and a mouth that moves while it talks.", false, &mut anim, &[("none".to_string(), "None"), ("gentle".to_string(), "Gentle"), ("alive".to_string(), "Alive")]);
                m["anim"] = serde_json::json!(anim);
                toggle_row(ui, "Adjust eyes and mouth", "Where the blinking and the talking happen on the photo.", !st.adjust, &mut st.adjust);
                if st.adjust {
                    for (key, title) in [("eyes", "Eyes"), ("mouth", "Mouth")] {
                        let mut r: [f32; 4] = [0, 1, 2, 3].map(|i| m[key][i].as_f64().unwrap_or(0.2) as f32);
                        slider_row(ui, &format!("{title}: left"), "", false, &mut r[0], 0.0..=0.9, "");
                        slider_row(ui, &format!("{title}: top"), "", false, &mut r[1], 0.0..=0.9, "");
                        slider_row(ui, &format!("{title}: width"), "", false, &mut r[2], 0.05..=1.0, "");
                        slider_row(ui, &format!("{title}: height"), "", key == "mouth", &mut r[3], 0.03..=0.5, "");
                        m[key] = serde_json::json!(r.map(|x| (x * 1000.0).round() / 1000.0));
                    }
                }
                if m != before {
                    let _ = avatars::write(&cur, &m);
                }
            }
        }
        // a photo of yours
        ui.add_space(6.0);
        text_row(ui, "Make one from a photo", "The path of a jpg, png or webp file; or drop the picture on this window.", false, &mut st.photo, "~/Pictures/me.jpg");
        choice_row(ui, "Shape", "", false, &mut st.shape, &[("circle".to_string(), "Circle"), ("rounded".to_string(), "Rounded"), ("square".to_string(), "Square")]);
        row(ui, "", &st.msg.clone(), true, |ui| {
            if primary_button(ui, "Make the avatar").clicked() {
                let name = std::path::Path::new(&st.photo).file_stem().and_then(|s| s.to_str()).unwrap_or("photo").to_string();
                match avatars::from_photo(&name, &st.photo, &st.shape, "alive", None, None) {
                    Ok(n) => {
                        cur = n.clone();
                        st.msg = format!("Made \"{n}\" from the photo and put it on.");
                    }
                    Err(e) => st.msg = e,
                }
            }
        });
    });
    v["avatar"] = serde_json::json!(cur);
    ui.data_mut(|d| d.insert_temp(st_id, st));
}
