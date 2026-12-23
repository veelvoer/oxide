//! Best-effort import of a Hyprland 0.57+ `hyprland.lua` into an Oxide [`Config`].
//!
//! The Lua is not run. A small reader understands the statements that carry settings: `local` string variables (and
//! `..` joins of them), `hl.config({ general = { gaps_in = 5 } })` and `hl.config.general.gaps_in = 5`,
//! `hl.bind(...)` in its string and `hl.dsp.*` forms, `hl.exec_once(...)`, startup callbacks (`hl.on("hyprland.start",
//! function() ... end)`), `hl.env`, `hl.monitor` and `hl.window_rule`. Settings go through the same mapping as
//! hyprland.conf. Every statement it does not understand is listed as skipped.
use std::collections::HashMap;

use crate::hyprland::{apply, dispatcher, parse_monitor, parse_rule};
use crate::import_common::{all_mods_known, empty_config, mods, plain_pattern, Imported};
use crate::{Action, Bind, Config, Monitor, MouseAction, MouseBind, MouseButton, WindowRule};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Str(String),
    Num(String),
    Name(String),
    Sym(&'static str),
}

/// Lua tokens with the line each starts on; comments dropped.
fn lex(src: &str) -> Vec<(Tok, usize)> {
    let b: Vec<char> = src.chars().collect();
    let mut out = vec![];
    let (mut i, mut line) = (0, 1);
    // `[[`, `[=[` ... : the level, or None
    let long_open = |i: usize| -> Option<usize> {
        if b.get(i) != Some(&'[') {
            return None;
        }
        let eq = b[i + 1..].iter().take_while(|c| **c == '=').count();
        (b.get(i + 1 + eq) == Some(&'[')).then_some(eq)
    };
    let long_body = |i: &mut usize, line: &mut usize, eq: usize| -> String {
        *i += eq + 2;
        let close: Vec<char> = std::iter::once(']').chain(std::iter::repeat('=').take(eq)).chain(std::iter::once(']')).collect();
        let start = *i;
        while *i < b.len() && !b[*i..].starts_with(&close) {
            if b[*i] == '\n' {
                *line += 1;
            }
            *i += 1;
        }
        let s: String = b[start..(*i).min(b.len())].iter().collect();
        *i = (*i + close.len()).min(b.len());
        s.strip_prefix('\n').map(str::to_string).unwrap_or(s)
    };
    const SYMS: [&str; 24] = ["...", "..", "==", "~=", "<=", ">=", "//", "::", "(", ")", "{", "}", "[", "]", ",", ";", "=", ".", ":", "+", "-", "*", "/", "#"];
    while i < b.len() {
        let c = b[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c == '-' && b.get(i + 1) == Some(&'-') {
            i += 2;
            if let Some(eq) = long_open(i) {
                long_body(&mut i, &mut line, eq);
            } else {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            }
        } else if c == '"' || c == '\'' {
            let start_line = line;
            i += 1;
            let mut s = String::new();
            while i < b.len() && b[i] != c && b[i] != '\n' {
                if b[i] == '\\' && i + 1 < b.len() {
                    i += 1;
                    s.push(match b[i] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                } else {
                    s.push(b[i]);
                }
                i += 1;
            }
            i += 1;
            out.push((Tok::Str(s), start_line));
        } else if let Some(eq) = long_open(i) {
            let start_line = line;
            let s = long_body(&mut i, &mut line, eq);
            out.push((Tok::Str(s), start_line));
        } else if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == '.' || ((b[i] == '-' || b[i] == '+') && matches!(b[i - 1], 'e' | 'E') && b[start + 1] != 'x')) {
                i += 1;
            }
            out.push((Tok::Num(b[start..i].iter().collect()), line));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                i += 1;
            }
            out.push((Tok::Name(b[start..i].iter().collect()), line));
        } else {
            match SYMS.iter().find(|s| b[i..].starts_with(&s.chars().collect::<Vec<_>>())) {
                Some(s) => {
                    out.push((Tok::Sym(*s), line));
                    i += s.len();
                }
                None => i += 1, // an operator this reader does not care about
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
enum Val {
    Str(String),
    /// the number as written, so `0xee33ccff` stays a Hyprland color
    Num(String),
    Bool(bool),
    Nil,
    Table(Vec<(Option<String>, Val)>),
    Call(String, Vec<Val>),
    /// a function body: the calls made directly in it
    Func(Vec<(String, Vec<Val>)>),
    Unknown,
}

impl Val {
    fn text(&self) -> Option<String> {
        match self {
            Val::Str(s) | Val::Num(s) => Some(s.clone()),
            Val::Bool(b) => Some(b.to_string()),
            // a list such as a gradient: { "rgba(33ccffee)", "rgba(00ff99ee)", "45deg" }
            Val::Table(t) if !t.is_empty() && t.iter().all(|(k, _)| k.is_none()) => {
                t.iter().map(|(_, v)| v.text()).collect::<Option<Vec<_>>>().map(|v| v.join(" "))
            }
            _ => None,
        }
    }
    fn field(&self, k: &str) -> Option<&Val> {
        match self {
            Val::Table(t) => t.iter().find(|(n, _)| n.as_deref() == Some(k)).map(|(_, v)| v),
            _ => None,
        }
    }
}

enum Stmt {
    Call(String, Vec<Val>, usize),
    Assign(String, Val, usize),
    /// something this reader does not follow (a loop, an if, a local function): its first line
    Other(usize),
}

struct Parser {
    t: Vec<(Tok, usize)>,
    i: usize,
    vars: HashMap<String, Val>,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i).map(|(t, _)| t)
    }
    fn line(&self) -> usize {
        self.t.get(self.i).or(self.t.last()).map_or(1, |(_, l)| *l)
    }
    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Some(Tok::Sym(x)) if *x == s)
    }
    fn is_name(&self, s: &str) -> bool {
        matches!(self.peek(), Some(Tok::Name(x)) if x == s)
    }
    fn eat_sym(&mut self, s: &str) -> bool {
        let y = self.is_sym(s);
        if y {
            self.i += 1;
        }
        y
    }

    /// Skip a block from its opening keyword to the matching `end` / `until`.
    fn skip_block(&mut self) {
        let mut depth = 0;
        if self.is_name("for") || self.is_name("while") {
            while self.peek().is_some() && !self.is_name("do") {
                self.i += 1;
            }
        }
        while let Some(t) = self.peek() {
            if let Tok::Name(n) = t {
                match n.as_str() {
                    "function" | "if" | "do" | "repeat" => depth += 1,
                    "end" | "until" => depth -= 1,
                    _ => {}
                }
            }
            self.i += 1;
            if depth <= 0 {
                return;
            }
        }
    }

    /// Statements until `end` (consumed) or the end of the file.
    fn block(&mut self, until_end: bool) -> Vec<Stmt> {
        let mut out = vec![];
        while let Some(t) = self.peek().cloned() {
            let line = self.line();
            let before = self.i;
            match t {
                Tok::Name(n) if n == "end" && until_end => {
                    self.i += 1;
                    return out;
                }
                Tok::Sym(";") => self.i += 1,
                Tok::Name(n) if matches!(n.as_str(), "if" | "for" | "while" | "do" | "repeat") => {
                    self.skip_block();
                    out.push(Stmt::Other(line));
                }
                Tok::Name(n) if n == "return" => {
                    self.i += 1;
                    if !self.is_name("end") && self.peek().is_some() {
                        self.expr();
                    }
                    out.push(Stmt::Other(line));
                }
                Tok::Name(n) if n == "function" => {
                    self.i += 1;
                    while self.peek().is_some() && !self.is_sym("(") {
                        self.i += 1;
                    }
                    self.func_body();
                    out.push(Stmt::Other(line));
                }
                Tok::Name(n) if n == "local" => {
                    self.i += 1;
                    if self.is_name("function") {
                        self.i += 1;
                        while self.peek().is_some() && !self.is_sym("(") {
                            self.i += 1;
                        }
                        self.func_body();
                        out.push(Stmt::Other(line));
                        continue;
                    }
                    let mut names = vec![];
                    while let Some(Tok::Name(n)) = self.peek().cloned() {
                        self.i += 1;
                        names.push(n);
                        // attributes like <const> (the reader drops `<` and `>`)
                        if self.is_name("const") || self.is_name("close") {
                            self.i += 1;
                        }
                        if !self.eat_sym(",") {
                            break;
                        }
                    }
                    if self.eat_sym("=") {
                        for n in names {
                            let v = self.expr();
                            self.vars.insert(n, v);
                            if !self.eat_sym(",") {
                                break;
                            }
                        }
                    }
                }
                Tok::Name(_) => {
                    let (v, path) = self.suffixed();
                    if self.eat_sym("=") {
                        let val = self.expr();
                        match path {
                            Some(p) if !p.contains('.') => {
                                self.vars.insert(p, val);
                            }
                            Some(p) => out.push(Stmt::Assign(p, val, line)),
                            None => out.push(Stmt::Other(line)),
                        }
                    } else if let Val::Call(name, args) = v {
                        out.push(Stmt::Call(name, args, line));
                    } else {
                        out.push(Stmt::Other(line));
                    }
                }
                _ => {
                    self.i += 1;
                    out.push(Stmt::Other(line));
                }
            }
            if self.i == before {
                self.i += 1;
            }
        }
        out
    }

    /// At `(`: parameters, then the body up to its `end`.
    fn func_body(&mut self) -> Val {
        while self.peek().is_some() && !self.eat_sym(")") {
            self.i += 1;
        }
        let body = self.block(true);
        Val::Func(
            body.into_iter()
                .filter_map(|s| match s {
                    Stmt::Call(n, a, _) => Some((n, a)),
                    _ => None,
                })
                .collect(),
        )
    }

    fn expr(&mut self) -> Val {
        let mut left = self.unary();
        loop {
            let concat = self.is_sym("..");
            let binary = concat
                || ["+", "-", "*", "/", "//", "==", "~=", "<=", ">="].iter().any(|s| self.is_sym(s))
                || self.is_name("and")
                || self.is_name("or");
            if !binary {
                return left;
            }
            self.i += 1;
            let right = self.unary();
            left = match (concat, left.text(), right.text()) {
                (true, Some(a), Some(b)) if !matches!(left, Val::Table(_)) && !matches!(right, Val::Table(_)) => Val::Str(a + &b),
                _ => Val::Unknown,
            };
        }
    }

    fn unary(&mut self) -> Val {
        if self.eat_sym("-") {
            return match self.unary() {
                Val::Num(n) => Val::Num(format!("-{n}")),
                _ => Val::Unknown,
            };
        }
        if self.is_name("not") || self.is_sym("#") {
            self.i += 1;
            self.unary();
            return Val::Unknown;
        }
        self.primary()
    }

    fn primary(&mut self) -> Val {
        match self.peek().cloned() {
            Some(Tok::Str(s)) => {
                self.i += 1;
                Val::Str(s)
            }
            Some(Tok::Num(n)) => {
                self.i += 1;
                Val::Num(n)
            }
            Some(Tok::Name(n)) if n == "true" || n == "false" => {
                self.i += 1;
                Val::Bool(n == "true")
            }
            Some(Tok::Name(n)) if n == "nil" => {
                self.i += 1;
                Val::Nil
            }
            Some(Tok::Name(n)) if n == "function" => {
                self.i += 1;
                self.func_body()
            }
            Some(Tok::Sym("{")) => self.table(),
            Some(Tok::Sym("(")) => {
                self.i += 1;
                let v = self.expr();
                self.eat_sym(")");
                v
            }
            Some(Tok::Name(_)) => self.suffixed().0,
            _ => {
                self.i += 1;
                Val::Unknown
            }
        }
    }

    /// `a.b.c`, `a.b(args)`, `a:b(args)`, `f "str"`, `f { ... }`. Returns the value and the dotted path (if plain).
    fn suffixed(&mut self) -> (Val, Option<String>) {
        let Some(Tok::Name(first)) = self.peek().cloned() else { return (Val::Unknown, None) };
        self.i += 1;
        let mut path = Some(first);
        let mut val: Option<Val> = None;
        loop {
            if self.is_sym(".") || self.is_sym(":") {
                self.i += 1;
                if let Some(Tok::Name(n)) = self.peek().cloned() {
                    self.i += 1;
                    path = path.map(|p| format!("{p}.{n}"));
                    val = None;
                }
            } else if self.is_sym("[") {
                self.i += 1;
                let k = self.expr();
                self.eat_sym("]");
                path = match (path, k) {
                    (Some(p), Val::Str(k)) => Some(format!("{p}.{k}")),
                    _ => None,
                };
            } else if self.is_sym("(") {
                self.i += 1;
                let mut args = vec![];
                while self.peek().is_some() && !self.eat_sym(")") {
                    args.push(self.expr());
                    self.eat_sym(",");
                }
                val = Some(Val::Call(path.clone().unwrap_or_default(), args));
                path = None;
            } else if matches!(self.peek(), Some(Tok::Str(_))) || self.is_sym("{") {
                let arg = self.primary();
                val = Some(Val::Call(path.clone().unwrap_or_default(), vec![arg]));
                path = None;
            } else {
                break;
            }
        }
        match (val, &path) {
            (Some(v), _) => (v, None),
            (None, Some(p)) => (self.vars.get(p).cloned().unwrap_or(Val::Unknown), path),
            (None, None) => (Val::Unknown, None),
        }
    }

    fn table(&mut self) -> Val {
        self.i += 1; // {
        let mut items = vec![];
        while self.peek().is_some() && !self.eat_sym("}") {
            let before = self.i;
            let key = if self.is_sym("[") {
                self.i += 1;
                let k = self.expr();
                self.eat_sym("]");
                self.eat_sym("=");
                k.text()
            } else if matches!(self.peek(), Some(Tok::Name(_))) && matches!(self.t.get(self.i + 1), Some((Tok::Sym("="), _))) {
                let Some(Tok::Name(n)) = self.peek().cloned() else { unreachable!() };
                self.i += 2;
                Some(n)
            } else {
                None
            };
            let v = self.expr();
            items.push((key, v));
            if !self.eat_sym(",") {
                self.eat_sym(";");
            }
            if self.i == before {
                self.i += 1;
            }
        }
        Val::Table(items)
    }
}

/// The last part of a dispatcher function name (`hl.dsp.window.close` -> `close`) as a hyprland.conf dispatcher.
fn dispatcher_name(name: &str, args: &[Val]) -> Option<(&'static str, String)> {
    let last = name.rsplit('.').next().unwrap_or(name);
    let first = args.first();
    let ws = first.and_then(|a| a.field("workspace")).and_then(Val::text);
    let arg = first
        .and_then(|a| match a {
            Val::Table(t) => t.iter().find_map(|(_, v)| v.text()),
            v => v.text(),
        })
        .unwrap_or_default();
    Some(match last {
        "exec_cmd" | "exec" | "spawn" | "execr" => ("exec", arg),
        "close" | "kill" | "killactive" | "close_window" | "kill_active" => ("killactive", arg),
        "float" | "toggle_float" | "toggle_floating" | "togglefloating" | "floating" => ("togglefloating", arg),
        "fullscreen" | "toggle_fullscreen" => ("fullscreen", arg),
        "focus" | "move_focus" | "movefocus" if ws.is_some() => ("workspace", ws?),
        "focus" | "move_focus" | "movefocus" => ("movefocus", arg),
        "move" | "move_window" | "movewindow" if ws.is_some() => ("movetoworkspace", ws?),
        "move" | "move_window" | "movewindow" => ("movewindow", arg),
        "workspace" | "focus_workspace" => ("workspace", arg),
        "move_to_workspace" | "movetoworkspace" | "move_to_workspace_silent" | "movetoworkspacesilent" => ("movetoworkspace", arg),
        "toggle_special" | "togglespecialworkspace" | "toggle_special_workspace" => ("togglespecialworkspace", arg),
        "exit" | "quit" => ("exit", arg),
        "toggle_split" | "togglesplit" | "layoutmsg" => ("togglesplit", arg),
        _ => return None,
    })
}

fn action_of(v: &Val, rest: &[Val]) -> Option<Action> {
    match v {
        Val::Call(name, args) => {
            let (d, arg) = dispatcher_name(name, args)?;
            dispatcher(d, &arg)
        }
        // classic form: "exec", "kitty"
        Val::Str(d) => dispatcher(d, &rest.first().and_then(Val::text).unwrap_or_default()),
        _ => None,
    }
}

fn mouse_action(v: &Val) -> Option<MouseAction> {
    let name = match v {
        Val::Call(n, _) => n.rsplit('.').next().unwrap_or(n).to_string(),
        Val::Str(s) => s.clone(),
        _ => return None,
    };
    match name.as_str() {
        "drag" | "move" | "movewindow" | "move_window" => Some(MouseAction::MoveWindow),
        "resize" | "resizewindow" | "resize_window" => Some(MouseAction::ResizeWindow),
        _ => None,
    }
}

fn bind(cfg: &mut Config, args: &[Val]) -> bool {
    // ("SUPER", "Q", action...) or ("SUPER + Q", action...)
    let (mod_text, key, action_at) = match args {
        [Val::Str(m), Val::Str(k), _, ..] => (m.clone(), k.trim().to_string(), 2),
        [Val::Str(combo), _, ..] => {
            let parts: Vec<&str> = combo.split(|c: char| c == '+' || c.is_whitespace()).filter(|p| !p.is_empty()).collect();
            let Some((k, m)) = parts.split_last() else { return false };
            (m.join("+"), k.to_string(), 1)
        }
        _ => return false,
    };
    let mod_parts: Vec<&str> = mod_text.split(|c: char| c == '+' || c.is_whitespace()).filter(|p| !p.is_empty()).collect();
    if key.is_empty() || !all_mods_known(&mod_parts) {
        return false;
    }
    if let Some(code) = key.strip_prefix("mouse:") {
        let button = match code {
            "272" => MouseButton::Left,
            "273" => MouseButton::Right,
            "274" => MouseButton::Middle,
            _ => return false,
        };
        return match mouse_action(&args[action_at]) {
            Some(action) => {
                cfg.mouse_binds.push(MouseBind { mods: mods(&mod_text), button, action });
                true
            }
            None => false,
        };
    }
    match action_of(&args[action_at], &args[action_at + 1..]) {
        Some(action) => {
            cfg.binds.push(Bind { mods: mods(&mod_text), key, action, desc: None });
            true
        }
        None => false,
    }
}

/// Every leaf of a settings table through hyprland.conf's mapping; the ones it does not know go to `skipped`.
fn settings(cfg: &mut Config, path: &mut Vec<String>, t: &Val, skipped: &mut Vec<String>) {
    let Val::Table(items) = t else { return };
    for (k, v) in items {
        let Some(k) = k else { continue };
        if matches!(v, Val::Table(t) if t.iter().any(|(k, _)| k.is_some())) {
            path.push(k.clone());
            settings(cfg, path, v, skipped);
            path.pop();
            continue;
        }
        let ok = v.text().is_some_and(|text| setting(cfg, path, k, text));
        if !ok {
            skipped.push(format!("hl.config: {} = {}", path.iter().chain(std::iter::once(k)).cloned().collect::<Vec<_>>().join("."), v.text().unwrap_or_else(|| "...".into())));
        }
    }
}

/// `general` / `gaps_in`, also `general.col` / `active_border` -> `general` / `col.active_border`.
fn setting(cfg: &mut Config, path: &[String], k: &str, text: String) -> bool {
    if apply(cfg, &path.join("."), k, text.clone()) {
        return true;
    }
    match path.split_last() {
        Some((last, head)) => apply(cfg, &head.join("."), &format!("{last}.{k}"), text),
        None => false,
    }
}

fn window_rule(v: &Val) -> Option<WindowRule> {
    if let Some(s) = v.text().filter(|_| matches!(v, Val::Str(_))) {
        return parse_rule(&s);
    }
    let m = v.field("match").unwrap_or(v);
    let mut rule = WindowRule {
        app_id: m.field("class").or(m.field("app_id")).or(m.field("initial_class")).and_then(Val::text).map(|s| plain_pattern(&s)),
        title: m.field("title").or(m.field("initial_title")).and_then(Val::text).map(|s| plain_pattern(&s)),
        ..Default::default()
    };
    if rule.app_id.is_none() && rule.title.is_none() {
        return None;
    }
    let mut used = false;
    if let Some(Val::Bool(b)) = v.field("float").or(v.field("floating")) {
        rule.floating = Some(*b);
        used = true;
    }
    if let Some(Val::Bool(true)) = v.field("tile") {
        rule.floating = Some(false);
        used = true;
    }
    if let Some(n) = v.field("workspace").and_then(Val::text).and_then(|s| s.parse().ok()) {
        rule.workspace = Some(n);
        used = true;
    }
    if let Some(o) = v.field("opacity").and_then(Val::text).and_then(|s| s.split_whitespace().next()?.parse().ok()) {
        rule.opacity = Some(o);
        used = true;
    }
    if let Some(Val::Bool(b)) = v.field("pin") {
        rule.sticky = Some(*b);
        used = true;
    }
    used.then_some(rule)
}

fn monitor(v: &Val) -> Option<Monitor> {
    if let Val::Str(s) = v {
        return parse_monitor(s);
    }
    let name = v.field("output").or(v.field("name"))?.text()?;
    let mode = v.field("mode").or(v.field("resolution"))?.text()?;
    let (res, hz) = match mode.split_once('@') {
        Some((r, hz)) => (r.to_string(), hz.trim_end_matches("Hz").parse().ok()),
        None => (mode, None),
    };
    let (w, h) = res.split_once('x')?;
    let pos = v.field("position").and_then(Val::text).and_then(|p| {
        let (x, y) = p.split_once('x')?;
        Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?))
    });
    Some(Monitor {
        name,
        width: w.parse().ok()?,
        height: h.parse().ok()?,
        refresh: hz,
        x: pos.map(|p| p.0),
        y: pos.map(|p| p.1),
        scale: v.field("scale").and_then(Val::text).and_then(|s| s.parse().ok()).unwrap_or(1.0),
        ..Default::default()
    })
}

fn is_exec(name: &str) -> bool {
    matches!(name.rsplit('.').next(), Some("exec_cmd" | "exec" | "exec_once" | "spawn"))
}

pub fn import(text: &str) -> Imported {
    let mut cfg = empty_config();
    let mut skipped = vec![];
    let lines: Vec<&str> = text.lines().collect();
    let line_text = |n: usize| lines.get(n.saturating_sub(1)).map_or(String::new(), |l| l.trim().to_string());
    let mut p = Parser { t: lex(text), i: 0, vars: HashMap::new() };
    let stmts = p.block(false);

    for s in stmts {
        let (ok, line) = match s {
            Stmt::Other(line) => (false, line),
            Stmt::Assign(path, v, line) => {
                // hl.config.general.gaps_in = 5   or   hl.config.decoration = { rounding = 8 }
                let ok = match path.strip_prefix("hl.config.").or(path.strip_prefix("hl.settings.")) {
                    Some(rest) => {
                        let mut parts: Vec<String> = rest.split('.').map(str::to_string).collect();
                        if matches!(v, Val::Table(_)) {
                            // leaves Oxide does not know are listed by `settings`
                            settings(&mut cfg, &mut parts, &v, &mut skipped);
                            true
                        } else {
                            let k = parts.pop().unwrap_or_default();
                            v.text().is_some_and(|t| setting(&mut cfg, &parts, &k, t))
                        }
                    }
                    None => false,
                };
                (ok, line)
            }
            Stmt::Call(name, args, line) => {
                let short = name.strip_prefix("hl.").unwrap_or(&name);
                let ok = match (short, args.as_slice()) {
                    ("config" | "settings", [t @ Val::Table(_)]) => {
                        settings(&mut cfg, &mut vec![], t, &mut skipped);
                        true
                    }
                    ("config" | "settings", [Val::Str(section), t @ Val::Table(_)]) => {
                        settings(&mut cfg, &mut section.split(['.', ':']).map(str::to_string).collect(), t, &mut skipped);
                        true
                    }
                    ("set" | "keyword" | "config" | "settings", [Val::Str(key), v]) => {
                        let mut parts: Vec<String> = key.split(['.', ':']).map(str::to_string).collect();
                        let k = parts.pop().unwrap_or_default();
                        v.text().is_some_and(|t| setting(&mut cfg, &parts, &k, t))
                    }
                    ("bind" | "binde" | "bindl" | "bindr" | "bindm" | "keybind", a) => bind(&mut cfg, a),
                    ("exec_once" | "exec" | "exec_cmd" | "spawn", [v, ..]) => match v.text() {
                        Some(c) => {
                            cfg.exec_once.push(c);
                            true
                        }
                        None => false,
                    },
                    ("env", [Val::Str(n), v, ..]) => match v.text() {
                        Some(v) => {
                            cfg.env.push((n.clone(), v));
                            true
                        }
                        None => false,
                    },
                    ("monitor", [v, ..]) => monitor(v).map(|m| cfg.monitors.push(m)).is_some(),
                    ("window_rule" | "windowrule" | "windowrulev2" | "window_rule_v2", [v, ..]) => window_rule(v).map(|r| cfg.rules.push(r)).is_some(),
                    ("on", [Val::Str(ev), Val::Func(calls)]) if ev.contains("start") || ev.contains("init") => {
                        for (n, a) in calls {
                            match a.first().and_then(Val::text) {
                                Some(c) if is_exec(n) => cfg.exec_once.push(c),
                                _ => skipped.push(format!("{} (in the startup function): {n}(...)", line_text(line))),
                            }
                        }
                        true
                    }
                    _ => false,
                };
                if !ok && matches!(name.as_str(), "require" | "dofile" | "loadfile") {
                    skipped.push(format!("{} (other Lua files are not read: import them separately)", line_text(line)));
                    continue;
                }
                (ok, line)
            }
        };
        if !ok {
            skipped.push(line_text(line));
        }
    }
    Imported { config: cfg, skipped }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dir, LayoutKind};

    const LUA: &str = r#"
-- Hyprland 0.57 config
local mainMod = "SUPER"
local terminal <const> = "kitty"
local menu = "wofi --show drun"

require("colors")

hl.monitor({ output = "eDP-1", mode = "1920x1080@60", position = "0x0", scale = 1.25 })
hl.monitor("HDMI-A-1,2560x1440@144,1920x0,1")

hl.env("XCURSOR_SIZE", "24")

hl.config({
    general = {
        gaps_in = 4,
        gaps_out = 10,
        border_size = 2,
        col = {
            active_border = { "rgba(33ccffee)", "rgba(00ff99ee)", "45deg" },
        },
        layout = "master",
        resize_on_border = true,
    },
    decoration = {
        rounding = 8,
        blur = { enabled = true, size = 5 },
    },
    input = { kb_layout = "be", touchpad = { natural_scroll = true } },
})
hl.config.decoration.active_opacity = 0.95

hl.on("hyprland.start", function()
    hl.exec_cmd("waybar")
    hl.exec_cmd("hyprpaper")
end)
hl.exec_once("nm-applet --indicator")

hl.bind(mainMod .. " + Return", hl.dsp.exec_cmd(terminal))
hl.bind(mainMod .. " + D", hl.dsp.exec_cmd(menu))
hl.bind(mainMod, "Q", hl.dsp.window.close())
hl.bind(mainMod .. " + SHIFT + V", hl.dsp.window.float({ action = "toggle" }))
hl.bind(mainMod .. " + left", hl.dsp.focus({ direction = "left" }))
hl.bind("SUPER", "M", "exit", "")
for i = 1, 9 do
    hl.bind(mainMod .. " + " .. i, hl.dsp.focus({ workspace = i }))
end
hl.bind(mainMod .. " + 1", hl.dsp.focus({ workspace = 1 }))
hl.bind(mainMod .. " + SHIFT + 2", hl.dsp.window.move({ workspace = 2 }))
hl.bind(mainMod .. " + mouse:272", hl.dsp.window.drag())
hl.bind(mainMod .. " + P", hl.dsp.window.pseudo())

hl.window_rule({ match = { class = "^(pavucontrol)$" }, float = true })
hl.window_rule({ match = { class = "firefox" }, workspace = 2 })
hl.window_rule({ match = { class = "kitty" }, no_blur = true })
"#;

    #[test]
    fn imports_lua() {
        let i = import(LUA);
        let c = &i.config;
        let s = i.skipped.join("\n");
        assert_eq!((c.general.gaps_in, c.general.gaps_out, c.general.border_size), (4, 10, 2));
        assert_eq!(c.general.active_border, vec!["#33ccffee", "#00ff99ee"]);
        assert_eq!(c.general.border_angle, 45.0);
        assert_eq!(c.general.layout, LayoutKind::Master);
        assert_eq!(c.decoration.rounding, 8);
        assert!(c.decoration.blur.enabled);
        assert_eq!(c.decoration.blur.size, 5);
        assert_eq!(c.decoration.active_opacity, 0.95);
        assert_eq!(c.input.kb_layout, "be");
        assert!(c.input.natural_scroll);
        assert_eq!(c.monitors.len(), 2);
        assert_eq!((c.monitors[0].width, c.monitors[0].scale, c.monitors[0].x), (1920, 1.25, Some(0)));
        assert_eq!(c.monitors[1].x, Some(1920));
        assert_eq!(c.env, vec![("XCURSOR_SIZE".to_string(), "24".to_string())]);
        assert_eq!(c.exec_once, vec!["waybar", "hyprpaper", "nm-applet --indicator"]);

        let b = |key: &str| c.binds.iter().find(|b| b.key == key).map(|b| (b.mods.clone(), b.action.clone()));
        assert_eq!(b("Return"), Some(("SUPER".into(), Action::Exec("kitty".into()))));
        assert_eq!(b("D"), Some(("SUPER".into(), Action::Exec("wofi --show drun".into()))));
        assert_eq!(b("Q"), Some(("SUPER".into(), Action::Close)));
        assert_eq!(b("V"), Some(("SUPER+SHIFT".into(), Action::ToggleFloating)));
        assert_eq!(b("left"), Some(("SUPER".into(), Action::FocusDir(Dir::Left))));
        assert_eq!(b("M"), Some(("SUPER".into(), Action::Quit)));
        assert_eq!(b("1"), Some(("SUPER".into(), Action::Workspace(1))));
        assert_eq!(b("2"), Some(("SUPER+SHIFT".into(), Action::MoveToWorkspace(2))));
        assert_eq!(c.mouse_binds.len(), 1);

        assert_eq!(c.rules.len(), 2);
        assert_eq!((c.rules[0].app_id.as_deref(), c.rules[0].floating), (Some("pavucontrol"), Some(true)));
        assert_eq!((c.rules[1].app_id.as_deref(), c.rules[1].workspace), (Some("firefox"), Some(2)));

        for want in [
            "require(\"colors\") (other Lua files are not read",
            "hl.config: general.resize_on_border = true",
            "for i = 1, 9 do",
            "hl.bind(mainMod .. \" + P\", hl.dsp.window.pseudo())",
            "hl.window_rule({ match = { class = \"kitty\" }, no_blur = true })",
        ] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
        assert_eq!(i.skipped.len(), 5, "{s}");
    }
}
