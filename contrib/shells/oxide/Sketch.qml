// The mascot's drawing board: it plays a lesson (steps of {say, draw, erase, clear, point, wait}) stroke by stroke. On a board of its
// own (a page of 1000 x 600), or straight on the screen (`onScreen`: both ways 0..1000) over whatever is there. The mascot follows
// `tipX, tipY` with its hand; the words of the step stand in the bar under the drawing, with the buttons.
import QtQuick
import QtQuick.Shapes
import Quickshell
import "Pen.js" as Pen

Item {
    id: root
    property bool open: false
    property bool onScreen: false
    property string title: ""
    property var steps: []
    property int index: -1
    property bool playing: false
    property bool finished: false
    property bool held: false              // the mascot is not there yet, is being dragged, ...
    property real lag: 0                   // how far the mascot is behind the pen (0 = beside it)
    property bool speaking: false          // a voice is reading the step
    property bool voice: false
    property string note: ""               // an answer in between, instead of the words of the step
    property string status: ""             // what the assistant is doing now
    // the pen
    property bool penDown: false
    property bool drawing: false           // there are strokes left in this step
    property real tx: 500
    property real ty: 300
    readonly property real tipX: page.x + shell.x + tx * page.k
    readonly property real tipY: page.y + shell.y + ty * page.k
    // what is the mascot's to do
    signal stepStarted(var step)
    signal stepDrawn(var step)
    signal ended()
    signal askRequested()
    signal voiceToggled()

    readonly property var step: index >= 0 && index < steps.length ? steps[index] : null
    readonly property string words: note !== "" ? note : step && step.say ? step.say : ""
    // screen rectangles that take clicks
    readonly property Item cardItem: card
    readonly property Item barItem: bar
    // the board, for the mascot to stand beside
    readonly property rect boardRect: Qt.rect(card.x, card.y, card.width, card.height)
    function toWindow(x, y) { return Qt.point(page.x + shell.x + x * page.k, page.y + shell.y + y * (onScreen ? page.ctxH / 1000 : 1) * page.k); }
    function boxOf(id) { const b = d.ctx ? d.ctx.shapes[id] : null; return b ? { x: page.x + shell.x + b.x * page.k, y: page.y + shell.y + b.y * page.k, w: b.w * page.k, h: b.h * page.k } : null; }

    // ------------------------------------------------------------------ the lesson
    QtObject {
        id: d
        property var ctx: null
        property var done: []              // strokes on the page
        property var fading: []            // strokes being wiped out
        property var todo: []              // strokes of this step
        property int si: 0
        property int pi: 0
        property real px: 0
        property real py: 0
        property bool lifted: true
        property real speed: 900
        property real clock: 0             // seconds since the step began
        property real spoke: 0             // seconds of voice in this step
        property var queue: []             // pieces of line to put on the canvas
        property bool all: true            // draw everything again
        property int insertAt: -1          // steps that answer a question come right after the step it was asked at
        property int branch: 0
    }
    // a new lesson, or more of the one that is there
    function load(spec) {
        const add = (spec.steps || []).map(s => Object.assign({}, s));
        const keep = spec.more && open && steps.length > 0 && (!spec.on || (spec.on === "screen") === onScreen);
        note = "";
        if (!keep) {
            title = spec.title || ""; onScreen = spec.on === "screen"; steps = add; d.insertAt = -1; index = -1; open = true;
            d.done = []; d.fading = []; d.ctx = page.fresh(); d.all = true; ink.requestPaint(); start(0);
            return;
        }
        if (spec.title && title === "") title = spec.title;
        const was = finished, at = index;
        if (d.insertAt >= 0) {
            d.insertAt = Math.max(d.insertAt, index + 1);
            for (const s of add) s.branch = d.branch;
            const list = steps.slice(); list.splice(d.insertAt, 0, ...add); steps = list; d.insertAt += add.length;
            if (!playing && index < d.insertAt - add.length) { playing = true; next(); }
        } else { steps = steps.concat(add); if (was) { finished = false; playing = true; advance(at + 1); } }
    }
    // a question of the user: what comes back goes in here, and the lesson goes on after it
    function question() { playing = false; note = ""; if (!finished) { d.insertAt = index + 1; d.branch += 1; } }
    function questionDone() { d.insertAt = -1; }
    function close() { open = false; playing = false; finished = false; steps = []; index = -1; note = ""; d.todo = []; d.done = []; d.fading = []; d.queue = []; drawing = false; penDown = false; title = ""; d.insertAt = -1; }

    function start(i) {
        index = i; finished = false; playing = true; begin();
    }
    function begin() {
        const s = steps[index]; if (!s) return;
        note = ""; d.clock = 0; d.spoke = 0;
        wipe(s, true);
        d.todo = Pen.compile(d.ctx, s.draw); d.si = 0; d.pi = 0; d.lifted = true;
        // it draws at the pace of its words: a short line slowly, a page full of things fast
        let l = 0, x = tx, y = ty;
        for (const q of d.todo) { l += Pen.lengthOf(q.p) + Math.hypot(q.p[0] - x, q.p[1] - y) / 3; x = q.p[q.p.length - 2]; y = q.p[q.p.length - 1]; }
        d.speed = Math.max(520, Math.min(2600, l / Math.max(1.2, readSeconds(s) * 0.85)));
        drawing = d.todo.length > 0;
        stepStarted(s);
        if (!drawing) stepDrawn(s);
        else if (Theme.motionScale <= 0) finishStrokes();
    }
    function readSeconds(s) { return s && s.say ? Math.max(1.8, 0.9 + s.say.length * 0.055) : 0.6; }
    // what a step takes away before it draws
    function wipe(s, fade) {
        if (!s.clear && !(s.erase && s.erase.length)) return;
        const gone = q => s.clear || s.erase.indexOf(q.id) >= 0 && q.id !== "";
        const out = d.done.filter(gone); d.done = d.done.filter(q => !gone(q));
        if (s.clear) d.ctx = page.fresh(); else Pen.forget(d.ctx, s.erase);
        if (fade && out.length && Theme.motionScale > 0) { d.fading = out; fadeOut.restart(); }
        d.all = true; ink.requestPaint();
    }
    NumberAnimation { id: fadeOut; target: ink; property: "wiped"; from: 0; to: 1; duration: 420 * Theme.motionScale; easing.type: Easing.InOutQuad; onFinished: { d.fading = []; d.all = true; ink.requestPaint(); } }
    // the page as it is just before step k
    function rebuild(k) {
        fadeOut.stop(); d.fading = []; d.done = []; d.ctx = page.fresh(); d.queue = [];
        const b = steps[k] ? steps[k].branch : undefined;
        for (let j = 0; j < k; j++) { const s = steps[j]; if (s.branch !== undefined && s.branch !== b) continue; wipe(s, false); d.done = d.done.concat(Pen.compile(d.ctx, s.draw)); }
        d.all = true; ink.requestPaint();
    }
    function finishStrokes() {
        if (!drawing) return;
        const last = d.todo[d.todo.length - 1].p; tx = last[last.length - 2]; ty = last[last.length - 1];
        d.done = d.done.concat(d.todo.slice(d.si)); d.todo = []; d.si = 0; d.queue = []; d.all = true; drawing = false; penDown = false; ink.requestPaint();
        stepDrawn(step);
    }
    function advance(i) {
        if (i >= steps.length) { finished = true; playing = false; ended(); return; }
        const was = steps[index], to = steps[i];
        // back from an answer to the lesson: the page is as it was before the question
        if (was && was.branch !== undefined && to.branch !== was.branch) rebuild(i);
        index = i; begin();
    }
    function next() { finishStrokes(); finished = false; playing = true; advance(index + 1); }
    function back() { d.todo = []; drawing = false; finished = false; const i = Math.max(0, index - 1); rebuild(i); index = i; playing = true; begin(); }
    function again() { d.todo = []; drawing = false; finished = false; rebuild(index); playing = true; begin(); }
    function toggle() { if (finished) { d.todo = []; drawing = false; rebuild(0); start(0); } else { playing = !playing; if (playing) note = ""; } }

    // when the drawing is there and the words have been read (or spoken), the next step
    Timer {
        interval: 100; repeat: true; running: root.open && root.playing && !root.held
        onTriggered: {
            d.clock += 0.1; if (root.speaking) d.spoke += 0.1;
            if (root.drawing || root.speaking) return;
            const read = root.readSeconds(root.step), wait = d.spoke > 0.6 * read || d.spoke > 2 ? 0 : read;
            if (d.clock < wait + 0.5) return;
            if (root.step && root.step.wait && root.index < root.steps.length - 1) { root.playing = false; return; }
            root.advance(root.index + 1);
        }
    }

    // ------------------------------------------------------------------ the pen moves
    FrameAnimation {
        running: root.open && root.playing && root.drawing && !root.held
        onTriggered: root.move(Math.min(frameTime, 0.1))
    }
    function move(dt) {
        // it waits for its hand: the body has to keep up
        let left = d.speed * dt * (lag > 1 ? Math.max(0.12, 1 / (lag * lag)) : 1);
        const add = d.queue;
        while (left > 0 && d.si < d.todo.length) {
            const q = d.todo[d.si], p = q.p;
            if (d.lifted) {
                const dx = p[0] - tx, dy = p[1] - ty, dist = Math.hypot(dx, dy), can = left * 3;
                if (dist > can) { tx += dx / dist * can; ty += dy / dist * can; left = 0; break; }
                left -= dist / 3; tx = p[0]; ty = p[1]; d.lifted = false; d.pi = 2; d.px = tx; d.py = ty;
            }
            while (left > 0 && d.pi < p.length) {
                const dx = p[d.pi] - d.px, dy = p[d.pi + 1] - d.py, dist = Math.hypot(dx, dy), t = dist <= left ? 1 : left / dist, nx = d.px + dx * t, ny = d.py + dy * t;
                add.push([d.px, d.py, nx, ny, q, d.pi]);
                left -= dist * t; d.px = nx; d.py = ny; if (t === 1) d.pi += 2;
            }
            tx = d.px; ty = d.py;
            if (d.pi >= p.length) { d.done.push(q); if (q.type === "font") add.push([0, 0, 0, 0, q, -1]); d.si += 1; d.lifted = true; }
        }
        penDown = !d.lifted;
        d.queue = add; ink.requestPaint();
        if (d.si >= d.todo.length) { d.todo = []; d.si = 0; drawing = false; penDown = false; stepDrawn(step); }
    }

    // ------------------------------------------------------------------ colours, readable on the page
    readonly property color paper: onScreen ? Theme.bg : Theme.surfaceLow
    // ("the red line" has to be red, whatever the wallpaper made of the theme: a hue per name, as light as the page needs)
    readonly property var hues: ({ red: 0.0, orange: 0.075, yellow: 0.13, green: 0.37, blue: 0.58, purple: 0.76 })
    function penColor(name, soft) {
        const h = hues[name], v = h !== undefined ? Qt.hsla(h, 0.78, Theme.light ? (name === "yellow" ? 0.36 : 0.43) : 0.68, 1) : name === "accent" ? Theme.accent : name === "gray" ? Theme.muted : Theme.text;
        return soft ? Qt.tint(paper, Theme.alpha(v, soft)) : v;
    }

    // ------------------------------------------------------------------ on the screen
    visible: opacity > 0.01
    opacity: open ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    // the board can be moved out of the way by its top
    property real offX: 0
    property real offY: 0
    onOnScreenChanged: { offX = 0; offY = 0; }

    Item {
        id: shell
        readonly property real head: Theme.fit(44)
        readonly property real pageW: Math.round(Math.max(360, Math.min(root.width * 0.7, (root.height - 72 - head - bar.height) / 0.6, 1500)))
        x: root.onScreen ? 0 : Math.round(Math.max(8, Math.min(root.width - width - 8, (root.width - width) / 2 + root.offX)))
        y: root.onScreen ? 0 : Math.round(Math.max(44, Math.min(root.height - height - 8, (root.height + 36 - height) / 2 + root.offY)))
        width: root.onScreen ? root.width : pageW
        height: root.onScreen ? root.height : head + pageW * 0.6 + bar.height
    }
    Rectangle {
        id: card
        visible: !root.onScreen
        x: shell.x; y: shell.y; width: shell.width; height: shell.height
        radius: Theme.rPop
        color: root.paper
        border.color: Theme.line
        // nothing under the board gets its clicks
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: w => w.accepted = true }
        MouseArea {
            id: grip
            width: parent.width; height: shell.head
            cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
            property point from
            onPressed: m => { from = mapToItem(root, m.x, m.y); root.offX = shell.x - (root.width - shell.width) / 2; root.offY = shell.y - (root.height + 36 - shell.height) / 2; }
            onPositionChanged: m => { const p = mapToItem(root, m.x, m.y); root.offX += p.x - from.x; root.offY += p.y - from.y; from = p; }
        }
        Txt { x: 20; height: shell.head; width: parent.width - 40 - tools.width; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; text: root.title; font { pixelSize: Theme.textTitle; weight: Font.DemiBold } }
        Row {
            id: tools
            anchors { right: parent.right; rightMargin: 10 } height: shell.head; spacing: 4
            IconButton { anchors.verticalCenter: parent.verticalCenter; icon: "tray-arrow-down"; tip: "Save the drawing as a picture"; onClicked: root.save() }
            IconButton { anchors.verticalCenter: parent.verticalCenter; icon: "close"; tip: "Close the board"; onClicked: root.close() }
        }
    }
    Item {
        id: page
        readonly property real k: width / 1000
        readonly property real ctxH: height / Math.max(0.001, k)
        x: 0
        y: root.onScreen ? 0 : shell.head
        transform: Translate { x: shell.x; y: shell.y }
        width: shell.width
        height: root.onScreen ? root.height : shell.pageW * 0.6
        function fresh() { return Pen.newCtx(1000, ctxH, root.onScreen ? ctxH / 1000 : 1); }
        onWidthChanged: { d.all = true; ink.requestPaint(); }
        onHeightChanged: { d.all = true; ink.requestPaint(); }

        // (the paper belongs to a saved picture too)
        Rectangle { visible: !root.onScreen; anchors { fill: parent; leftMargin: 1; rightMargin: 1 } color: root.paper }
        // only new pieces of line are painted; everything again after a wipe, a new size or new colours
        // the ink: one line (Shape) per stroke, no Canvas (it crashes the shell on some Qt builds). The layers are in board units and scaled.
        Item {
            id: ink
            property real wiped: 0
            property var live: null            // the stroke the pen is on: {q, pts, a, b}
            Item { id: haloLayer; width: 1000; height: 1000; scale: page.k; transformOrigin: Item.TopLeft }
            Item { id: underLayer; width: 1000; height: 1000; scale: page.k; transformOrigin: Item.TopLeft }
            Item { id: inkLayer; width: 1000; height: 1000; scale: page.k; transformOrigin: Item.TopLeft }
            Item { id: fadeLayer; width: 1000; height: 1000; scale: page.k; transformOrigin: Item.TopLeft; opacity: 1 - ink.wiped }
            Component {
                id: strokeC
                Shape {
                    id: sh
                    required property var q
                    property var pts: []
                    property bool halo: false
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        strokeColor: { root.colorKey; return sh.halo ? root.paper : root.penColor(sh.q.c, sh.q.marker ? 0.34 : sh.q.soft ? 0.5 : 0); }
                        // a line is not the same width all along: on average a little thinner than the pen
                        strokeWidth: (sh.q.marker || sh.q.blob ? sh.q.w : sh.q.w * 0.97) + (sh.halo ? 4 / page.k : 0)
                        fillColor: "transparent"
                        capStyle: sh.q.marker ? ShapePath.FlatCap : ShapePath.RoundCap
                        joinStyle: ShapePath.RoundJoin
                        PathPolyline { path: sh.pts }
                    }
                }
            }
            Component {
                id: wordC
                Text {
                    required property var q
                    x: q.p[0]; y: q.p[1] - q.size * 0.95; width: Math.max(10, (q.p[2] - q.p[0]) * 1.05); height: q.size * 1.2
                    text: q.text; font { family: Theme.sans; pixelSize: Math.round(q.size * 0.9) }
                    fontSizeMode: Text.HorizontalFit; minimumPixelSize: 8; textFormat: Text.PlainText
                    color: { root.colorKey; return root.penColor(q.c, 0); }
                }
            }
            function clear() {
                live = null;
                for (const l of [haloLayer, underLayer, inkLayer, fadeLayer]) for (let i = l.children.length - 1; i >= 0; i--) l.children[i].destroy();
            }
            // a stroke up to `upto` (of its coordinates); `into` puts it in another layer (the ones that fade)
            function build(q, upto, into) {
                if (q.type === "font") { if (upto >= q.p.length) wordC.createObject(into || inkLayer, { q: q }); return null; }
                const pts = [];
                for (let i = 0; i + 1 < q.p.length && i < upto; i += 2) pts.push(Qt.point(q.p[i], q.p[i + 1]));
                const r = { q: q, pts: pts, a: null, b: null };
                if (root.onScreen && !q.marker) r.b = strokeC.createObject(into || haloLayer, { q: q, halo: true, pts: pts.slice() });
                r.a = strokeC.createObject(into || (q.under ? underLayer : inkLayer), { q: q, pts: pts.slice() });
                return r;
            }
            function sync(r) { r.a.pts = r.pts.slice(); if (r.b) r.b.pts = r.pts.slice(); }
            // only new pieces of line are added; everything again after a wipe or a new page
            function requestPaint() {
                if (d.all) {
                    d.all = false; d.queue = []; clear();
                    for (const q of d.done) build(q, 1e9, null);
                    if (d.si < d.todo.length && !d.lifted) { live = build(d.todo[d.si], d.pi, null); if (live) { live.pts.push(Qt.point(d.px, d.py)); sync(live); } }
                    for (const q of d.fading) build(q, 1e9, fadeLayer);
                    return;
                }
                const list = d.queue; d.queue = [];
                let touched = null;
                for (const s of list) {
                    const q = s[4];
                    if (q.type === "font") { build(q, 1e9, null); continue; }
                    if (!live || live.q !== q) { if (touched) sync(touched); live = build(q, 0, null); live.pts.push(Qt.point(s[0], s[1])); }
                    live.pts.push(Qt.point(s[2], s[3])); touched = live;
                }
                if (touched) sync(touched);
            }
        }

        // the pen itself
        Item {
            visible: root.drawing && root.playing
            x: root.tx * page.k; y: root.ty * page.k
            rotation: 38 + (root.penDown ? 0 : -8)
            Behavior on rotation { NumberAnimation { duration: Theme.fast } }
            Rectangle { x: -2; y: -9; width: 4; height: 9; radius: 2; color: Theme.text }
            Rectangle { x: -4; y: -44; width: 8; height: 37; radius: 3; color: Theme.accent; border { width: 1; color: Qt.darker(Theme.accent, 1.5) } }
            Rectangle { x: -4; y: -44; width: 8; height: 7; radius: 3; color: Theme.accentSoft }
        }
    }
    // new theme, new ink
    readonly property string colorKey: "" + Theme.text + Theme.accent + paper + Theme.light
    onColorKeyChanged: { d.all = true; ink.requestPaint(); }

    // ---- the words and the buttons
    Rectangle {
        id: bar
        readonly property real wide: root.onScreen ? Math.min(root.width - 32, Theme.fit(760)) : shell.width
        width: wide
        height: Math.max(Theme.fit(84), sayText.implicitHeight + 32)
        x: root.onScreen ? Math.round((root.width - width) / 2) : shell.x
        y: root.onScreen ? root.height - height - 24 : shell.y + shell.height - height
        radius: root.onScreen ? Theme.rPop : 0
        color: root.onScreen ? Theme.surface : "transparent"
        border { width: root.onScreen ? 1 : 0; color: Theme.line }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons }
        Rectangle { visible: !root.onScreen; x: 20; width: parent.width - 40; height: 1; color: Theme.line }
        Txt {
            id: sayText
            x: 20; width: parent.width - 36 - buttons.width - 20; anchors.verticalCenter: parent.verticalCenter
            text: root.status !== "" ? root.status : root.words
            color: root.status !== "" ? Theme.muted : Theme.text
            font.pixelSize: Theme.textTitle * 0.92; lineHeight: 1.2; wrapMode: Text.Wrap; maximumLineCount: 5; elide: Text.ElideRight
        }
        Row {
            id: buttons
            anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter } spacing: 4
            Txt { anchors.verticalCenter: parent.verticalCenter; visible: root.steps.length > 1; text: (root.index + 1) + " / " + root.steps.length; color: Theme.muted; font { pixelSize: Theme.textSmall; family: Theme.mono } rightPadding: 6 }
            IconButton { icon: "skip-previous"; tip: "Back"; enabled: root.index > 0; onClicked: root.back() }
            IconButton { icon: root.finished ? "restart" : root.playing ? "pause" : "play"; tip: root.finished ? "From the start" : root.playing ? "Pause" : "Go on"; active: !root.playing && !root.finished; tint: Theme.accent; onClicked: root.toggle() }
            IconButton { icon: "skip-next"; tip: "Next"; enabled: !root.finished && (root.index < root.steps.length - 1 || root.drawing); onClicked: root.next() }
            IconButton { icon: "cached"; tip: "Show this again"; onClicked: root.again() }
            IconButton { icon: root.voice ? "volume-high" : "volume-off"; tip: root.voice ? "Stop reading aloud" : "Read aloud"; onClicked: root.voiceToggled() }
            Chip { anchors.verticalCenter: parent.verticalCenter; icon: "help-circle-outline"; label: "Ask"; tip: "Ask something about this"; onClicked: root.askRequested() }
            IconButton { visible: root.onScreen; icon: "close"; tip: "Wipe the drawing away"; onClicked: root.close() }
        }
    }

    function save() {
        const dir = Quickshell.env("HOME") + "/Pictures", file = dir + "/drawing-" + Qt.formatDateTime(new Date(), "yyyy-MM-dd_HH-mm-ss") + ".png";
        Quickshell.execDetached(["mkdir", "-p", dir]);
        page.grabToImage(r => {
            const ok = r.saveToFile(file);
            Quickshell.execDetached(["notify-send", "-a", "Oxide", ok ? "Drawing saved" : "The drawing could not be saved", file]);
        });
    }
}
