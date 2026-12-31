//! `draw`: the mascot at its drawing board. The shell (Sketch.qml, Pen.js) draws; this checks a lesson and hands it over.
use crate::tools::ToolOutput;
use serde_json::{json, Value};

const KINDS: &[&str] = &["text", "line", "arrow", "wave", "circle", "ellipse", "box", "dot", "curve", "path", "check", "cross", "highlight", "underline", "ring"];
const COLORS: &[&str] = &["ink", "accent", "red", "orange", "yellow", "green", "blue", "purple", "gray"];
const MAX_STEPS: usize = 40;
const MAX_SHAPES: usize = 80;

pub fn definition() -> (&'static str, &'static str, Value) {
    let shape = json!({"type": "object", "properties": {
        "kind": {"type": "string", "enum": KINDS},
        "id": {"type": "string", "description": "a name, to connect, erase, ring or point at it later"},
        "x": {"type": "number"}, "y": {"type": "number"}, "x2": {"type": "number"}, "y2": {"type": "number"},
        "w": {"type": "number"}, "h": {"type": "number"}, "r": {"type": "number"},
        "text": {"type": "string"}, "label": {"type": "string"}, "size": {"type": "number"}, "align": {"type": "string", "enum": ["left", "center", "right"]},
        "from": {"type": "string"}, "to": {"type": "string"}, "on": {"type": "string"}, "bend": {"type": "number"}, "both": {"type": "boolean"}, "dashed": {"type": "boolean"},
        "amp": {"type": "number"}, "cycles": {"type": "number"},
        "points": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}}, "d": {"type": "string"}, "scale": {"type": "number"},
        "color": {"type": "string", "enum": COLORS}, "labelColor": {"type": "string", "enum": COLORS}, "fill": {"type": "string", "enum": COLORS}, "width": {"type": "number"}
    }, "required": ["kind"]});
    let step = json!({"type": "object", "properties": {
        "say": {"type": "string", "description": "one or two short spoken sentences, said while you draw this step"},
        "draw": {"type": "array", "items": shape},
        "erase": {"type": "array", "items": {"type": "string"}, "description": "ids to wipe out first"},
        "clear": {"type": "boolean", "description": "start with an empty page"},
        "point": {"type": "string", "description": "id to point your hand at when it is drawn"},
        "wait": {"type": "boolean", "description": "stop here until the user goes on (after a question to think about)"}
    }});
    (
        "draw",
        "Take your pen and draw by hand on the user's screen while you explain, like a teacher at a whiteboard: your body walks to the board, draws stroke by stroke and says the words of each step. Use it to explain or show how something works, or when the user asks you to draw anything. \
         `steps` play one after the other. The board page is 1000 wide and 600 high, (0,0) at the top left; keep 40 free at the edges. With on=screen you draw over what is on the screen instead (x and y both 0..1000 across the screen: to circle a button, explain a window). \
         Shapes (`x, y` in brackets says which point): text (middle; `text`, size 34 is normal, 54 a title, 24 small), line and arrow (x,y to x2,y2, or `from`/`to` ids of shapes to connect them; bend, both, dashed, label), wave (x,y to x2,y2, amp, cycles), circle (middle, r), ellipse and box (top left, w, h), dot (middle, r), curve (`points`, smooth), path (`d`, SVG path data in page units: for real drawings such as a cat, a chip, an atom), check, cross, and highlight, underline, ring around the shape named in `on`. `label` writes inside a circle, ellipse or box, under a dot, along an arrow; `fill` hatches. Signs such as ψ |0⟩ → ² √ π can be written. \
         The user sees it build up: put 2 to 5 shapes in a step, 2 to 4 steps in a call, and go on with more calls with more=true (same page). Returns at once; the drawing keeps playing. close=true wipes it away.",
        json!({
            "title": {"type": "string"}, "on": {"type": "string", "enum": ["board", "screen"]},
            "steps": {"type": "array", "items": step},
            "more": {"type": "boolean", "description": "go on with the drawing that is there"}, "close": {"type": "boolean"}
        }),
    )
}

fn number(s: &Value, k: &str) -> Result<Option<f64>, String> {
    match &s[k] {
        Value::Null => Ok(None),
        // a number in quotes is still a number
        Value::String(t) => t.trim().parse::<f64>().map(Some).map_err(|_| format!("{k} must be a number")),
        v => v.as_f64().map(Some).ok_or_else(|| format!("{k} must be a number")),
    }
}

/// Check one shape and tidy it (numbers as numbers, inside bounds the page can show).
fn shape(s: &mut Value, ids: &mut Vec<String>) -> Result<(), String> {
    if !s.is_object() {
        return Err("a shape is an object with a kind".into());
    }
    let kind = s["kind"].as_str().unwrap_or("").to_string();
    if !KINDS.contains(&kind.as_str()) {
        return Err(format!("kind must be one of {}", KINDS.join(", ")));
    }
    for k in ["x", "y", "x2", "y2", "w", "h", "r", "size", "bend", "amp", "cycles", "scale", "width"] {
        if let Some(n) = number(s, k)? {
            if !n.is_finite() || n.abs() > 5000.0 {
                return Err(format!("{k} is far off the page"));
            }
            s[k] = json!(n);
        }
    }
    for k in ["w", "h", "r"] {
        if s[k].as_f64().is_some_and(|n| n <= 0.0) {
            return Err(format!("{k} must be more than 0"));
        }
    }
    let has = |k: &str| !s[k].is_null();
    let known = |k: &str| s[k].as_str().is_some_and(|i| ids.iter().any(|x| x == i));
    for k in ["from", "to", "on"] {
        if has(k) && !known(k) {
            return Err(format!("{k}: there is no shape with the id {} (draw it first)", s[k]));
        }
    }
    let points = s["points"].as_array().map_or(0, Vec::len);
    if points > 400 || s["points"].as_array().is_some_and(|p| p.iter().any(|q| q.as_array().is_none_or(|q| q.len() < 2 || !q[0].is_number() || !q[1].is_number()))) {
        return Err("points is a list of [x, y], 400 at most".into());
    }
    match kind.as_str() {
        "text" if s["text"].as_str().is_none_or(|t| t.trim().is_empty()) => return Err("text needs `text`".into()),
        "text" | "circle" | "ellipse" | "box" | "dot" | "check" | "cross" if !has("x") || !has("y") => return Err(format!("{kind} needs x and y")),
        "circle" if !has("r") => return Err("circle needs r".into()),
        "ellipse" | "box" if !has("w") || !has("h") => return Err(format!("{kind} needs w and h")),
        "line" | "arrow" | "wave" => {
            let start = has("from") || (has("x") && has("y"));
            let end = has("to") || (has("x2") && has("y2"));
            if points < 2 && !(start && end) {
                return Err(format!("{kind} needs a start (x, y or from) and an end (x2, y2 or to)"));
            }
        }
        "curve" if points < 2 => return Err("curve needs points: [[x, y], ...]".into()),
        "path" => {
            let d = s["d"].as_str().unwrap_or("");
            if d.trim().is_empty() || d.len() > 12_000 || !d.trim_start().starts_with(['M', 'm']) {
                return Err("path needs `d`: SVG path data that starts with M (12000 signs at most)".into());
            }
            // every number inside the page (a runaway one would only be cut off; better to say so)
            let far = d.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | 'E' | '+'))).filter_map(|t| t.parse::<f64>().ok()).any(|n| !n.is_finite() || n.abs() > 6000.0);
            if far {
                return Err("path has a number far outside the page (0 to 1000 across, 0 to 600 down); keep the numbers small".into());
            }
        }
        "highlight" | "underline" | "ring" if !has("on") && !(has("x") && has("y") && has("w") && has("h")) => return Err(format!("{kind} needs `on` (an id) or x, y, w, h")),
        _ => {}
    }
    for k in ["text", "label"] {
        if let Some(t) = s[k].as_str() {
            if t.chars().count() > 300 {
                return Err(format!("{k} is too long for a drawing: a few words"));
            }
        } else if !s[k].is_null() {
            s[k] = json!(s[k].to_string());
        }
    }
    if let Some(i) = s["id"].as_str() {
        ids.push(i.to_string());
    }
    Ok(())
}

/// The ids that were drawn since the last new page of this process, so that later calls can refer to them.
static IDS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The lesson as the shell wants it and what had to be left out; Err: there is nothing to draw at all. One wrong shape does not
/// stop the rest: the user is waiting for a drawing.
fn lesson(input: &Value, ids: &mut Vec<String>) -> Result<(Value, Vec<String>), String> {
    let mut steps = input["steps"].as_array().cloned().unwrap_or_default();
    // shapes without steps are one step
    if steps.is_empty() && input["draw"].is_array() {
        steps.push(json!({"say": input["say"], "draw": input["draw"]}));
    }
    if steps.is_empty() {
        return Err("steps is required: [{say, draw: [shapes]}]".into());
    }
    let mut left = vec![];
    if steps.len() > MAX_STEPS {
        left.push(format!("only the first {MAX_STEPS} steps (send the rest with more=true)"));
        steps.truncate(MAX_STEPS);
    }
    let on = if input["on"] == "screen" { "screen" } else { "board" };
    if input["more"].as_bool() != Some(true) {
        ids.clear();
    }
    let mut out = vec![];
    let mut drawn = 0;
    for (i, mut st) in steps.into_iter().enumerate() {
        let n = i + 1;
        if !st.is_object() {
            left.push(format!("step {n}: not an object"));
            continue;
        }
        let shapes = match st["draw"].take() {
            Value::Array(a) => a,
            v @ Value::Object(_) => vec![v],
            _ => vec![],
        };
        let mut good = vec![];
        for (j, mut s) in shapes.into_iter().enumerate() {
            if good.len() >= MAX_SHAPES {
                left.push(format!("step {n}: only {MAX_SHAPES} shapes"));
                break;
            }
            match shape(&mut s, ids) {
                Ok(()) => {
                    // the page is 1000 x 600 (on the screen 1000 x 1000): what is further out is cut off or not seen
                    let (wy, wx) = (if on == "board" { 600.0 } else { 1000.0 }, 1000.0);
                    let f = |k: &str| s[k].as_f64().unwrap_or(0.0);
                    let (right, low) = (f("x").max(f("x2")) + f("w") + f("r"), f("y").max(f("y2")) + f("h") + f("r"));
                    if low > wy + 5.0 || right > wx + 5.0 {
                        left.push(format!("step {n}, shape {}: reaches to x {right:.0}, y {low:.0}, but the page is only {wx:.0} wide and {wy:.0} high: it is cut off. Draw it again smaller and higher up", j + 1));
                    }
                    good.push(s)
                }
                Err(e) => left.push(format!("step {n}, shape {}: {e}", j + 1)),
            }
        }
        if st["erase"].is_string() {
            st["erase"] = json!([st["erase"]]);
        }
        let says = st["say"].as_str().is_some_and(|s| !s.trim().is_empty());
        if good.is_empty() && !says && st["clear"] != true && !st["erase"].is_array() {
            continue;
        }
        drawn += good.len() + usize::from(says);
        st["draw"] = json!(good);
        out.push(st);
    }
    if out.is_empty() || (drawn == 0 && !left.is_empty()) {
        return Err(format!("Nothing could be drawn: {}", if left.is_empty() { "the steps are empty; give them something to say or draw".into() } else { left.join("; ") }));
    }
    Ok((json!({"title": input["title"], "on": on, "more": input["more"].as_bool() == Some(true), "steps": out}), left))
}

pub fn draw(input: &Value) -> ToolOutput {
    if input["close"].as_bool() == Some(true) {
        crate::emit(json!({"type": "draw", "spec": {"close": true}}));
        return crate::desktop::ok("the drawing is gone");
    }
    let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
    let mut now = ids.clone();
    match lesson(input, &mut now) {
        Ok((spec, left)) => {
            *ids = now;
            let n = spec["steps"].as_array().map_or(0, Vec::len);
            crate::emit(json!({"type": "draw", "spec": spec}));
            let note = if left.is_empty() { String::new() } else { format!(" Not right: {}. Draw what matters of it again with more=true.", left.join("; ")) };
            crate::desktop::ok(format!("{n} step(s) on their way; you draw and say them now, after what is already there.{note} Go on with more=true if it is not finished; otherwise end with one short line (do not repeat the explanation)."))
        }
        Err(e) => crate::desktop::err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lesson_is_checked() {
        let mut ids = Vec::new();
        let good = json!({"title": "Qubits", "steps": [
            {"say": "A coin.", "draw": [{"kind": "circle", "id": "coin", "x": "200", "y": 200, "r": 60, "label": "bit"}, {"kind": "text", "text": 5, "x": 1, "y": 2}]},
            {"say": "Look.", "erase": "coin", "draw": [{"kind": "ring", "on": "coin"}]}]});
        // text must be words: that one is left out, the rest is drawn
        let (l, left) = lesson(&good, &mut ids).unwrap();
        assert_eq!((l["steps"][0]["draw"].as_array().unwrap().len(), left.len()), (1, 1));
        let mut good = good;
        good["steps"][0]["draw"][1]["text"] = json!("|0⟩");
        let (l, left) = lesson(&good, &mut ids).unwrap();
        assert!(left.is_empty());
        assert_eq!(l["steps"][0]["draw"][0]["x"], json!(200.0));
        assert_eq!(l["steps"][1]["erase"], json!(["coin"]));
        assert_eq!(ids, ["coin"]);
        // a later call knows the shapes of the first; a new page does not
        let more = json!({"more": true, "steps": [{"draw": [{"kind": "arrow", "from": "coin", "x2": 5, "y2": 5}]}]});
        assert!(lesson(&more, &mut ids).is_ok());
        let new = json!({"steps": [{"draw": [{"kind": "arrow", "from": "coin", "x2": 5, "y2": 5}]}]});
        assert!(lesson(&new, &mut ids).unwrap_err().contains("step 1, shape 1"));
    }

    #[test]
    fn wrong_shapes_are_named() {
        for s in [
            json!({"kind": "star", "x": 1, "y": 1}),
            json!({"kind": "circle", "x": 1, "y": 1}),
            json!({"kind": "box", "x": 1, "y": 1, "w": 0, "h": 5}),
            json!({"kind": "arrow", "x": 1, "y": 1}),
            json!({"kind": "path", "d": "alert(1)"}),
            json!({"kind": "path", "d": "M0 0 L1e9 1e9"}),
            json!({"kind": "curve", "points": [[1, 2], ["a", 3]]}),
            json!({"kind": "dot", "x": 1e9, "y": 1}),
        ] {
            assert!(shape(&mut s.clone(), &mut Vec::new()).is_err(), "{s}");
        }
        assert!(lesson(&json!({"steps": []}), &mut Vec::new()).is_err());
        assert!(lesson(&json!({"steps": [{}]}), &mut Vec::new()).is_err());
    }
}
