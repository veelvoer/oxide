// What is on the lock screen, placed and styled the way the user wants (~/.config/oxide/lockscreen.json, arranged in LockEditor.qml).
// Used twice: by the real lock screen (`lock` is the password state, the elements react to it) and by the editor (`editing`: nothing
// works, every element can be dragged, snapped and styled). Positions are the middle of an element as a fraction of the screen, so
// they hold on any screen. Every element has the same set of options (the ones that mean nothing to it are ignored).
import Quickshell
import Quickshell.Io
import QtQuick
import QtQuick.Shapes
import Oxide

Item {
    id: root
    property bool editing: false
    property string selected: ""
    // 0 -> 1 when the lock appears: the elements arrive one after the other
    property real enter: 1
    // 0 -> 1 when the lock opens: everything but the clock fades, the clock flies to flightTo (the bar's clock) at flightScale
    property real flight: 0
    property point flightTo: Qt.point(0, 0)
    property real flightScale: 0.1
    // the password state of the lock screen (typed, busy, failure, leaving, locked, submit())
    property var lock: stand
    QtObject { id: stand; property string typed: ""; property bool busy: false; property string failure: ""; property bool leaving: false; property bool locked: false; function submit() {} }

    // ---- the editor's helpers: a grid to snap to, guides that show what it lined up with
    property bool snapOn: true
    property bool gridOn: false
    property int gridSize: 32
    property real guideX: -1
    property real guideY: -1
    property int margin: 48

    // ---- the options of an element; the first value is what it has until it is changed
    function base(id) {
        const o = { wid: id, px: 0.5, py: 0.5, sc: 1, shown: true, txt: "", face: "", font: "", weight: 0, col: "", alpha: 1, shadow: false, fmt: "", style: "", spacing: 0, extra: 0 };
        switch (id) {
        case "clock": o.py = 0.38; o.face = "digital"; o.fmt = "24"; break;
        case "date": o.py = 0.49; o.fmt = "dddd d MMMM"; break;
        case "greeting": o.py = 0.545; break;
        case "field": o.py = 0.65; o.style = "pill"; o.extra = 320; break;
        case "media": o.py = 0.8; o.style = "pill"; break;
        case "battery": o.px = 0.93; o.py = 0.06; o.style = "both"; break;
        case "note": o.py = 0.27; o.shown = false; o.txt = "Back soon"; break;
        case "glyph": o.px = 0.86; o.py = 0.8; break;
        }
        return o;
    }
    readonly property var ids: ["clock", "date", "greeting", "field", "media", "battery", "note", "glyph"]
    readonly property var names: ({ clock: "Clock", date: "Date", greeting: "Greeting", field: "Password", media: "Now playing", battery: "Battery", note: "Note", glyph: "Oxide mark" })
    readonly property var fields: ["px", "py", "sc", "shown", "txt", "face", "font", "weight", "col", "alpha", "shadow", "fmt", "style", "spacing", "extra"]

    ListModel { id: lm }
    property alias model: lm
    function load(saved) {
        lm.clear();
        const have = {};
        for (const s of (saved || [])) if (s && s.wid) have[s.wid] = s;
        for (const id of ids) {
            const o = base(id), s = have[id];
            if (s) for (const k of fields) if (s[k] !== undefined && s[k] !== null && typeof s[k] === typeof o[k]) o[k] = s[k];
            if (id === "field") o.shown = true;
            o.px = Math.max(0.02, Math.min(0.98, o.px)); o.py = Math.max(0.02, Math.min(0.98, o.py));
            lm.append(o);
        }
        refreshSeconds();
    }
    function reset() { load([]); }
    function dump() {
        const out = [];
        for (let i = 0; i < lm.count; i++) { const e = lm.get(i), o = { wid: e.wid }; for (const k of fields) o[k] = e[k]; out.push(o); }
        return out;
    }
    function indexOfId(id) { for (let i = 0; i < lm.count; i++) if (lm.get(i).wid === id) return i; return -1; }
    function set(id, prop, v) { const i = indexOfId(id); if (i >= 0) lm.setProperty(i, prop, v); refreshSeconds(); }
    function get(id, prop) { const i = indexOfId(id); return i >= 0 ? lm.get(i)[prop] : undefined; }
    // the element itself, e.g. the clock's face (for the flight)
    function itemOf(id) { const i = indexOfId(id); const s = i >= 0 ? rep.itemAt(i) : null; return s ? s.content : null; }
    function slotOf(id) { const i = indexOfId(id); return i >= 0 ? rep.itemAt(i) : null; }

    Component.onCompleted: load([])
    // the saved arrangement (the lock screen follows it live; the editor loads it once)
    property bool follow: true
    FileView {
        path: Theme.configDir + "/lockscreen.json"
        watchChanges: root.follow
        onFileChanged: reload()
        onLoaded: { try { root.load(JSON.parse(text()).items); } catch (e) { root.reset(); } }
    }

    // seconds only while an element needs them
    property bool needSeconds: false
    function refreshSeconds() {
        for (let i = 0; i < lm.count; i++) { const e = lm.get(i); if (e.wid === "clock" && (e.shown || editing) && (e.face === "analog" || e.face === "ring" || e.style === "seconds")) { needSeconds = true; return; } }
        needSeconds = false;
    }
    SystemClock { id: clock; precision: root.needSeconds ? SystemClock.Seconds : SystemClock.Minutes }
    readonly property real clockPx: Math.round(height * 0.13)

    function clamp01(v) { return Math.max(0.02, Math.min(0.98, v)); }
    function order(id) { return id === "clock" ? 0 : (id === "date" || id === "greeting" || id === "note") ? 1 : id === "field" ? 3 : 2; }

    // ---- reading an element's options (these are used inside bindings, so they follow the model)
    function fam(o, def) { return o.font !== "" ? o.font : def; }
    function wgt(o, def) { return o.weight > 0 ? o.weight : def; }
    function colr(o, def) {
        const c = o.col;
        if (c === "" || c === undefined) return def;
        if (c === "accent") return Theme.accent;
        if (c === "muted") return Theme.muted;
        if (c === "text") return Theme.text;
        return c;
    }

    // ---- moving things: snapping to the grid and to what is already there, and the tools of the editor
    function others(id) {
        const r = [];
        for (let i = 0; i < lm.count; i++) {
            const e = lm.get(i); if (e.wid === id || !(e.shown)) continue;
            const s = rep.itemAt(i); if (!s) continue;
            r.push({ cx: e.px * width, cy: e.py * height, w: s.width * e.sc, h: s.height * e.sc });
        }
        return r;
    }
    // the best nudge (in px) that lines one of the edges or the middle of the moving box up with something
    function snapAxis(c, size, targets, thr) {
        let best = null;
        for (const t of targets) for (const m of [-size / 2, 0, size / 2]) {
            const d = t - (c + m);
            if (Math.abs(d) <= thr && (best === null || Math.abs(d) < Math.abs(best.d))) best = { d: d, line: t };
        }
        return best;
    }
    function moveTo(id, cx, cy, free) {
        const i = indexOfId(id), s = rep.itemAt(i); if (i < 0 || !s) return;
        const w = s.width * s.sc, h = s.height * s.sc;
        let gx = -1, gy = -1;
        if (snapOn && !free) {
            const tx = [width / 2, margin, width - margin], ty = [height / 2, margin, height - margin];
            for (const o of others(id)) { tx.push(o.cx, o.cx - o.w / 2, o.cx + o.w / 2); ty.push(o.cy, o.cy - o.h / 2, o.cy + o.h / 2); }
            if (gridOn) {
                for (let x = 0; x <= width; x += gridSize) tx.push(x);
                for (let y = 0; y <= height; y += gridSize) ty.push(y);
            }
            const bx = snapAxis(cx, w, tx, 9), by = snapAxis(cy, h, ty, 9);
            if (bx) { cx += bx.d; gx = bx.line; }
            if (by) { cy += by.d; gy = by.line; }
        }
        guideX = gx; guideY = gy;
        lm.setProperty(i, "px", clamp01(cx / width));
        lm.setProperty(i, "py", clamp01(cy / height));
    }
    function nudge(id, dx, dy) {
        const i = indexOfId(id); if (i < 0) return;
        lm.setProperty(i, "px", clamp01(lm.get(i).px + dx / width));
        lm.setProperty(i, "py", clamp01(lm.get(i).py + dy / height));
    }
    // line an element up with the screen: "left", "hcenter", "right", "top", "vcenter", "bottom"
    function alignTo(id, how) {
        const i = indexOfId(id), s = rep.itemAt(i); if (i < 0 || !s) return;
        const w = s.width * s.sc, h = s.height * s.sc;
        switch (how) {
        case "left": lm.setProperty(i, "px", clamp01((margin + w / 2) / width)); break;
        case "hcenter": lm.setProperty(i, "px", 0.5); break;
        case "right": lm.setProperty(i, "px", clamp01((width - margin - w / 2) / width)); break;
        case "top": lm.setProperty(i, "py", clamp01((margin + h / 2) / height)); break;
        case "vcenter": lm.setProperty(i, "py", 0.5); break;
        case "bottom": lm.setProperty(i, "py", clamp01((height - margin - h / 2) / height)); break;
        }
    }
    // the chosen elements one over the other with the same space between them (the ones that are on, top to bottom)
    function stackEvenly() {
        const list = [];
        for (let i = 0; i < lm.count; i++) { const e = lm.get(i), s = rep.itemAt(i); if (e.shown && s && e.wid !== "glyph" && e.wid !== "battery") list.push({ i: i, y: e.py * height, h: s.height * e.sc, x: e.px }); }
        if (list.length < 3) return;
        list.sort((a, b) => a.y - b.y);
        const top = list[0].y - list[0].h / 2, bottom = list[list.length - 1].y + list[list.length - 1].h / 2;
        let total = 0; for (const l of list) total += l.h;
        const gap = (bottom - top - total) / (list.length - 1);
        let y = top;
        for (const l of list) { lm.setProperty(l.i, "py", clamp01((y + l.h / 2) / height)); y += l.h + gap; }
    }

    Repeater {
        id: rep
        model: lm
        delegate: Item {
            id: slot
            required property int index
            required property string wid
            required property real px
            required property real py
            required property real sc
            required property bool shown
            required property string txt
            required property string face
            required property string font
            required property int weight
            required property string col
            required property real alpha
            required property bool shadow
            required property string fmt
            required property string style
            required property real spacing
            required property real extra
            property alias content: ld.item
            readonly property bool isClock: wid === "clock"
            readonly property real e: Math.max(0, Math.min(1, root.enter * 1.7 - root.order(wid) * 0.22))
            readonly property real fl: Math.max(0, Math.min(1, root.flight))
            // the clock eases to the bar, everything else leaves
            readonly property real fe: fl * fl * (3 - 2 * fl)
            readonly property real cx: px * root.width + (isClock ? (root.flightTo.x - px * root.width) * fe : 0)
            readonly property real cy: py * root.height + (isClock ? (root.flightTo.y - py * root.height) * fe : 0)
            visible: (shown || root.editing) && (root.editing || ld.item && ld.item.wanted !== false)
            width: ld.item ? ld.item.width : 0
            height: ld.item ? ld.item.height : 0
            x: cx - width / 2
            y: cy - height / 2
            scale: isClock ? sc + (root.flightScale - sc) * fe : sc
            transformOrigin: Item.Center
            opacity: (root.editing ? (shown ? 1 : 0.35) : 1) * e * (isClock ? 1 : 1 - Math.min(1, fl * 3))
            z: root.selected === wid ? 5 : 1

            // a clock that is not a plain "HH:mm" (analog, ring, words, stacked, 12 hour, seconds) hands over to a plain one when the lock
            // opens: the face fades out and the digits fade in on the same spot, and those are what fly to the bar's clock
            readonly property bool ghost: isClock && (face !== "digital" || fmt === "12" || style === "seconds")
            readonly property real swap: Math.min(1, fl * 4)
            LockText {
                visible: slot.ghost && slot.fl > 0
                anchors.centerIn: parent
                z: 3
                opacity: slot.swap * slot.alpha
                text: Qt.formatDateTime(clock.date, "HH:mm")
                color: root.colr(slot, Theme.text)
                font { family: Theme.mono; pixelSize: root.clockPx; weight: Font.Light }
            }
            Loader {
                id: ld
                opacity: slot.ghost ? 1 - slot.swap : 1
                // it settles in from a little lower
                y: (1 - slot.e) * 18
                sourceComponent: ({ clock: cClock, date: cDate, greeting: cGreeting, field: cField, media: cMedia, battery: cBattery, note: cNote, glyph: cGlyph })[slot.wid]
                onLoaded: item.o = slot
            }

            // the editor: a frame around the chosen element, drag to move, wheel to size
            Rectangle {
                visible: root.editing
                anchors.fill: parent
                anchors.margins: -8
                radius: 12
                color: "transparent"
                border.width: root.selected === slot.wid ? 2 : 1
                border.color: root.selected === slot.wid ? Theme.accent : Theme.alpha(Theme.text, 0.25)
            }
            MouseArea {
                enabled: root.editing
                anchors.fill: parent
                anchors.margins: -8
                hoverEnabled: true
                cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                property point from
                property real fx
                property real fy
                onPressed: m => { root.selected = slot.wid; from = mapToItem(root, m.x, m.y); fx = slot.px * root.width; fy = slot.py * root.height; }
                onPositionChanged: m => {
                    if (!pressed) return;
                    const p = mapToItem(root, m.x, m.y);
                    root.moveTo(slot.wid, fx + (p.x - from.x), fy + (p.y - from.y), m.modifiers & Qt.AltModifier);
                }
                onReleased: { root.guideX = -1; root.guideY = -1; }
                onWheel: w => { root.selected = slot.wid; lm.setProperty(slot.index, "sc", Math.max(0.4, Math.min(3, slot.sc * (w.angleDelta.y > 0 ? 1.06 : 1 / 1.06)))); }
            }
        }
    }

    // ------------------------------------------------------------------ the elements
    // the clock, in the face you chose
    Component {
        id: cClock
        Item {
            id: ck
            property var o
            readonly property real px: root.clockPx
            readonly property color tint: o ? root.colr(o, Theme.text) : Theme.text
            readonly property string face: o ? o.face : "digital"
            readonly property bool h24: !o || o.fmt !== "12"
            readonly property bool secs: !!o && o.style === "seconds"
            readonly property string fam: o ? root.fam(o, Theme.mono) : Theme.mono
            readonly property int wt: o ? root.wgt(o, Font.Light) : Font.Light
            readonly property real sp: o ? o.spacing : 0
            readonly property bool sh: !!o && o.shadow
            opacity: o ? o.alpha : 1
            width: face === "analog" ? px * 1.8 : face === "ring" ? px * 2.1 : face === "words" ? Math.min(root.width * 0.6, wordsText.implicitWidth) : face === "stacked" ? stackCol.width : timeText.width
            height: face === "analog" ? px * 1.8 : face === "ring" ? px * 2.1 : face === "words" ? wordsText.implicitHeight : face === "stacked" ? stackCol.height : timeText.height
            readonly property date d: clock.date
            function hh() { return Qt.formatDateTime(d, h24 ? "HH" : "h"); }
            function mm() { return Qt.formatDateTime(d, "mm"); }
            function full() { return hh() + ":" + mm() + (secs ? ":" + Qt.formatDateTime(d, "ss") : "") + (h24 ? "" : " " + Qt.formatDateTime(d, "AP")); }

            // digital
            LockText {
                id: timeText
                visible: ck.face === "digital" || ck.face === "ring"
                anchors.centerIn: ck.face === "ring" ? parent : undefined
                text: ck.face === "ring" ? ck.hh() + ":" + ck.mm() : ck.full()
                color: ck.tint; shadow: ck.sh
                font { family: ck.fam; pixelSize: ck.face === "ring" ? Math.round(ck.px * 0.5) : ck.px; weight: ck.wt; letterSpacing: ck.sp }
            }
            // stacked: hours over minutes
            Column {
                id: stackCol
                visible: ck.face === "stacked"
                spacing: -ck.px * 0.12
                LockText { anchors.horizontalCenter: parent.horizontalCenter; text: ck.hh(); color: ck.tint; shadow: ck.sh; font { family: ck.fam; pixelSize: Math.round(ck.px * 1.25); weight: ck.wt; letterSpacing: ck.sp } }
                LockText { anchors.horizontalCenter: parent.horizontalCenter; text: ck.mm(); color: ck.o && ck.o.col !== "" ? Theme.alpha(ck.tint, 0.85) : Theme.accent; shadow: ck.sh; font { family: ck.fam; pixelSize: Math.round(ck.px * 1.25); weight: ck.wt; letterSpacing: ck.sp } }
            }
            // in words
            LockText {
                id: wordsText
                visible: ck.face === "words"
                width: Math.min(root.width * 0.6, implicitWidth)
                wrapMode: Text.WordWrap
                horizontalAlignment: Text.AlignHCenter
                text: ck.words()
                color: ck.tint; shadow: ck.sh
                font { family: o ? root.fam(o, Theme.sans) : Theme.sans; pixelSize: Math.round(ck.px * 0.62); weight: ck.wt; letterSpacing: ck.sp }
            }
            function words() {
                const hrs = ["twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven"];
                const m = d.getMinutes(), h = d.getHours();
                const nx = hrs[(h + 1) % 12], cur = hrs[h % 12];
                const mins = ["", "five", "ten", "quarter", "twenty", "twenty-five", "half"];
                if (m < 3 || m > 57) return (m > 57 ? nx : cur) + "\no'clock";
                const k = Math.round(m / 5) % 12;
                if (k <= 6) return mins[k] + " past\n" + cur;
                return mins[12 - k] + " to\n" + nx;
            }
            // analog and ring: the dial
            Item {
                visible: ck.face === "analog"
                anchors.fill: parent
                Rectangle { anchors.fill: parent; radius: width / 2; color: Theme.alpha(Theme.text, 0.06); border.width: 2; border.color: Theme.alpha(ck.tint, 0.5) }
                Repeater {
                    model: 12
                    Item {
                        required property int index
                        anchors.fill: parent
                        rotation: index * 30
                        Rectangle { x: parent.width / 2 - width / 2; y: 7; width: index % 3 === 0 ? 3 : 2; height: index % 3 === 0 ? 12 : 7; radius: 1; color: Theme.alpha(ck.tint, index % 3 === 0 ? 0.9 : 0.5) }
                    }
                }
                Rectangle { // hours
                    x: parent.width / 2 - width / 2; y: parent.height / 2 - height; width: 5; height: parent.height * 0.25; radius: 2.5; color: ck.tint
                    transformOrigin: Item.Bottom; rotation: (ck.d.getHours() % 12 + ck.d.getMinutes() / 60) * 30
                }
                Rectangle { // minutes
                    x: parent.width / 2 - width / 2; y: parent.height / 2 - height; width: 3.5; height: parent.height * 0.36; radius: 1.75; color: ck.tint
                    transformOrigin: Item.Bottom; rotation: (ck.d.getMinutes() + ck.d.getSeconds() / 60) * 6
                }
                Rectangle { // seconds
                    x: parent.width / 2 - width / 2; y: parent.height / 2 - height; width: 1.5; height: parent.height * 0.4; radius: 1; color: Theme.accent
                    transformOrigin: Item.Bottom; rotation: ck.d.getSeconds() * 6
                }
                Rectangle { anchors.centerIn: parent; width: 9; height: 9; radius: 4.5; color: Theme.accent }
            }
            Shape {
                visible: ck.face === "ring"
                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer
                ShapePath { strokeColor: Theme.alpha(ck.tint, 0.18); strokeWidth: 6; fillColor: "transparent"; capStyle: ShapePath.RoundCap
                    PathAngleArc { centerX: ck.width / 2; centerY: ck.height / 2; radiusX: ck.width / 2 - 6; radiusY: ck.height / 2 - 6; startAngle: -90; sweepAngle: 359.9 } }
                ShapePath { strokeColor: Theme.accent; strokeWidth: 6; fillColor: "transparent"; capStyle: ShapePath.RoundCap
                    PathAngleArc { centerX: ck.width / 2; centerY: ck.height / 2; radiusX: ck.width / 2 - 6; radiusY: ck.height / 2 - 6; startAngle: -90; sweepAngle: Math.max(1, (ck.d.getSeconds() + 1) / 60 * 360) } }
            }
        }
    }
    Component {
        id: cDate
        LockText {
            property var o
            text: o ? Qt.formatDateTime(clock.date, o.fmt || "dddd d MMMM") : ""
            color: o ? root.colr(o, Theme.muted === undefined ? Theme.text : Theme.text) : Theme.text
            opacity: o ? o.alpha * (o.col === "" ? 0.75 : 1) : 0.75
            shadow: !!o && o.shadow
            font { family: o ? root.fam(o, Theme.sans) : Theme.sans; pixelSize: Theme.textTitle; weight: o ? root.wgt(o, Font.Normal) : Font.Normal; letterSpacing: o ? o.spacing : 0 }
        }
    }
    Component {
        id: cGreeting
        LockText {
            property var o
            readonly property int h: clock.date.getHours()
            readonly property string nm: Quickshell.env("USER") || ""
            readonly property string hello: h < 5 ? "Still up" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening"
            text: o && o.txt !== "" ? o.txt.replace("{name}", nm).replace("{greeting}", hello) : hello + ", " + nm
            color: o ? root.colr(o, Theme.text) : Theme.text
            opacity: o ? o.alpha * (o.col === "" ? 0.55 : 1) : 0.55
            shadow: !!o && o.shadow
            font { family: o ? root.fam(o, Theme.sans) : Theme.sans; pixelSize: Theme.textBody; weight: o ? root.wgt(o, Font.Normal) : Font.Normal; letterSpacing: o ? o.spacing : 0 }
        }
    }
    Component {
        id: cNote
        LockText {
            property var o
            text: o && o.txt !== "" ? o.txt : "Note"
            color: o ? root.colr(o, Theme.text) : Theme.text
            opacity: o ? o.alpha * (o.col === "" ? 0.8 : 1) : 0.8
            shadow: !!o && o.shadow
            font { family: o ? root.fam(o, Theme.sans) : Theme.sans; pixelSize: Theme.textBody; weight: o ? root.wgt(o, Font.Normal) : Font.Normal; letterSpacing: o ? o.spacing : 0 }
        }
    }
    Component {
        id: cBattery
        Row {
            property var o
            readonly property bool wanted: root.editing || Sys.hasBattery
            readonly property color tint: o ? root.colr(o, Theme.text) : Theme.text
            readonly property string st: o ? o.style : "both"
            spacing: 6
            opacity: o ? o.alpha : 1
            Icon { visible: parent.st !== "pct"; anchors.verticalCenter: parent.verticalCenter; name: Sys.hasBattery ? Sys.batteryIcon : "battery-charging"; size: 16; color: parent.tint }
            LockText { visible: parent.st !== "icon"; anchors.verticalCenter: parent.verticalCenter; text: (Sys.hasBattery ? Sys.batteryPct : 87) + "%"; color: parent.tint; shadow: !!parent.o && parent.o.shadow
                font { family: parent.o ? root.fam(parent.o, Theme.sans) : Theme.sans; pixelSize: Theme.textLabel; weight: parent.o ? root.wgt(parent.o, Font.Normal) : Font.Normal } }
        }
    }
    Component {
        id: cMedia
        Row {
            id: mrow
            property var o
            readonly property var p: Sys.player
            readonly property bool wanted: root.editing || (!!p && (p.trackTitle || "") !== "")
            readonly property color tint: o ? root.colr(o, Theme.text) : Theme.text
            spacing: 8
            opacity: o ? o.alpha : 1
            Icon { visible: !mrow.o || mrow.o.style !== "text"; anchors.verticalCenter: parent.verticalCenter; name: "music-note-outline"; size: 16; color: mrow.tint }
            LockText {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, root.width * 0.4)
                elide: Text.ElideRight
                color: mrow.tint
                shadow: !!mrow.o && mrow.o.shadow
                text: mrow.p && mrow.p.trackTitle ? ((mrow.p.trackArtist ? mrow.p.trackArtist + " - " : "") + mrow.p.trackTitle) : "Nothing playing"
                font { family: mrow.o ? root.fam(mrow.o, Theme.sans) : Theme.sans; pixelSize: Theme.textLabel; weight: mrow.o ? root.wgt(mrow.o, Font.Normal) : Font.Normal }
            }
        }
    }
    Component {
        id: cGlyph
        Item {
            property var o
            readonly property real u: Math.min(root.width, root.height) * 0.22
            readonly property color tint: o ? root.colr(o, Theme.text) : Theme.text
            readonly property color accent: o && o.col !== "" ? tint : Theme.accent
            width: u * 0.86; height: u * 0.86
            opacity: o ? o.alpha : 1
            readonly property real r: Math.max(2, Theme.rBox * 0.9)
            Rectangle { x: 0; y: 0; width: parent.u * 0.43; height: parent.u * 0.86; radius: parent.r; color: "transparent"; border.color: Theme.alpha(parent.tint, 0.35); border.width: 2 }
            Rectangle { x: parent.u * 0.5; y: 0; width: parent.u * 0.36; height: parent.u * 0.41; radius: parent.r; color: Theme.alpha(parent.accent, 0.18); border.color: Theme.alpha(parent.accent, 0.7); border.width: 2 }
            Rectangle { x: parent.u * 0.5; y: parent.u * 0.45; width: parent.u * 0.36; height: parent.u * 0.41; radius: parent.r; color: "transparent"; border.color: Theme.alpha(parent.tint, 0.35); border.width: 2 }
        }
    }
    Component {
        id: cField
        Item {
            id: fld
            property var o
            readonly property var lk: root.lock
            readonly property string st: o ? o.style : "pill"
            readonly property color tint: o ? root.colr(o, Theme.text) : Theme.text
            width: o && o.extra > 80 ? o.extra : 320
            height: Theme.fit(46)
            opacity: (o ? o.alpha : 1) * (lk.busy ? 0.7 : 1)
            property real shakeX: 0
            transform: Translate { x: fld.shakeX }
            // Caps Lock: Quickshell does not expose the keyboard's lock state, so it is read from what is typed (a capital
            // without Shift, or a small letter with Shift, means it is on) and flipped when the Caps Lock key is pressed
            property bool caps: false
            readonly property color line: lk.leaving ? Theme.good : lk.failure !== "" ? Theme.bad : (input.activeFocus ? Theme.alpha(Theme.accent, 0.8) : Theme.alpha(tint, 0.25))
            // a wrong password: the field shakes
            SequentialAnimation {
                id: shakeAnim
                NumberAnimation { target: fld; property: "shakeX"; to: -12; duration: 50 * Theme.motionScale }
                NumberAnimation { target: fld; property: "shakeX"; to: 11; duration: 70 * Theme.motionScale }
                NumberAnimation { target: fld; property: "shakeX"; to: -8; duration: 70 * Theme.motionScale }
                NumberAnimation { target: fld; property: "shakeX"; to: 5; duration: 60 * Theme.motionScale }
                NumberAnimation { target: fld; property: "shakeX"; to: 0; duration: 60 * Theme.motionScale }
            }
            Connections { target: fld.lk; function onFailureChanged() { if (fld.lk.failure !== "") shakeAnim.restart(); } }

            // the frame: a pill, a box, a line under the text, or nothing
            Rectangle {
                anchors.fill: parent
                visible: fld.st === "pill" || fld.st === "box"
                radius: fld.st === "box" ? 8 : Math.min(height / 2, Theme.roundness * 2.2)
                color: Theme.alpha(Theme.surface, 0.72)
                border.width: 1.5
                border.color: fld.line
                Behavior on border.color { ColorAnimation { duration: Theme.fast } }
            }
            Rectangle { visible: fld.st === "underline"; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 2; radius: 1; color: fld.line }

            Icon { visible: fld.st !== "minimal"; x: fld.st === "underline" ? 2 : 16; anchors.verticalCenter: parent.verticalCenter; name: fld.lk.leaving ? "check" : "lock-outline"; size: 18; color: fld.lk.leaving ? Theme.good : Theme.alpha(fld.tint, 0.6) }
            // the dots sit in fixed places (a growing row that re-centers would shift all of them with each key)
            Item {
                anchors.fill: parent
                Repeater {
                    model: Math.min(fld.lk.typed.length, 20)
                    Rectangle {
                        required property int index
                        readonly property int n: Math.min(fld.lk.typed.length, 20)
                        width: 8; height: 8; radius: 4; color: fld.tint
                        x: fld.width / 2 - n * 7 + index * 14 - 4 + 3
                        y: (fld.height - height) / 2
                        scale: 0
                        Component.onCompleted: scale = 1
                        Behavior on scale { NumberAnimation { duration: 160 * Theme.motionScale; easing.type: Theme.spatialType; easing.overshoot: 2.4 } }
                    }
                }
            }
            LockText {
                visible: fld.lk.typed.length === 0
                anchors.centerIn: parent
                text: fld.lk.busy ? "Checking..." : (fld.o && fld.o.txt !== "" ? fld.o.txt : "Password")
                color: Theme.alpha(fld.tint, 0.6)
                shadow: !!fld.o && fld.o.shadow
                font { family: fld.o ? root.fam(fld.o, Theme.sans) : Theme.sans; pixelSize: Theme.textBody; weight: fld.o ? root.wgt(fld.o, Font.Normal) : Font.Normal }
            }
            TextInput {
                id: input
                anchors.fill: parent
                enabled: !root.editing
                // invisible but still an item that can hold keyboard focus (opacity 0 would not)
                opacity: 0.01
                color: "transparent"
                selectionColor: "transparent"
                echoMode: TextInput.Password
                focus: true
                onTextChanged: if (text !== fld.lk.typed) { fld.lk.typed = text; fld.lk.failure = ""; }
                Keys.onPressed: e => {
                    if (fld.lk.padKey && fld.lk.padKey(e.key)) { e.accepted = true; return; }
                    if (fld.lk.padShown && e.text.length === 1) fld.lk.padShown = false;
                    if (e.key === Qt.Key_CapsLock) fld.caps = !fld.caps;
                    else if (e.text.length === 1 && e.text.toLowerCase() !== e.text.toUpperCase())
                        fld.caps = (e.text === e.text.toUpperCase()) !== ((e.modifiers & Qt.ShiftModifier) !== 0);
                    e.accepted = false;
                }
                Keys.onReturnPressed: if (fld.lk.padShown) fld.lk.padKey(Qt.Key_Return); else fld.lk.submit()
                Keys.onEnterPressed: if (fld.lk.padShown) fld.lk.padKey(Qt.Key_Return); else fld.lk.submit()
            }
            Component.onCompleted: if (!root.editing) input.forceActiveFocus()
            Connections {
                target: fld.lk
                function onTypedChanged() { if (fld.lk.typed !== input.text) input.text = fld.lk.typed; }
                function onLockedChanged() { if (fld.lk.locked && !root.editing) input.forceActiveFocus(); }
            }
            Connections { target: root; function onEnterChanged() { if (root.enter >= 1 && !root.editing) input.forceActiveFocus(); } }
            // the message under the field
            LockText {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height + 8
                text: fld.lk.failure
                color: Theme.bad
                font.pixelSize: Theme.textLabel
                opacity: fld.lk.failure !== "" ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: 160 * Theme.motionScale } }
            }
            LockText {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height + 8 + (fld.lk.failure !== "" ? Theme.fit(22) : 0)
                text: "Caps Lock is on"
                color: Theme.warn
                shadow: !!fld.o && fld.o.shadow
                font.pixelSize: Theme.textLabel
                opacity: fld.caps && !root.editing ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: Theme.fast } }
            }
        }
    }
}
