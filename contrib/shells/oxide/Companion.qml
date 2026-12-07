// The desktop companion: a small animated character that lives on your desktop (Super+Shift+A), listens (text or voice),
// acts through the same assistant as Super+A (AIClient), draws panels next to itself and speaks up when something matters.
// Settings: ~/.config/oxide/companion.json (Oxide Settings > Assistant > Companion).
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import Oxide

Scope {
    id: root
    required property var ai
    property bool shown: false           // the character is on the desktop
    signal openChat()

    // ------------------------------------------------------------------ settings
    property var cfg: ({})
    property bool started: false
    onCfgChanged: { if (!started) { started = true; if (cfg.autostart) shown = true; } }
    readonly property bool voiceReplies: !!cfg.voiceReplies
    readonly property var pro: Object.assign({ crashes: true, resources: true, battery: true, layout: false }, cfg.proactive || {})
    readonly property bool proactiveOn: cfg.proactiveEnabled !== false
    readonly property real sleepMinutes: cfg.sleepMinutes !== undefined ? cfg.sleepMinutes : 8
    readonly property real unit: cfg.size || 1
    readonly property string who: ai.name !== "" ? ai.name : "Oxide"
    FileView {
        id: cfgFile
        path: Theme.configDir + "/companion.json"
        watchChanges: true
        onFileChanged: reload()
        onLoaded: { try { root.cfg = JSON.parse(text()); } catch (e) { root.cfg = ({}); } }
    }
    function saveCfg(patch) {
        const next = Object.assign({}, root.cfg, patch);
        root.cfg = next;
        cfgFile.setText(JSON.stringify(next, null, 2));
    }

    // ------------------------------------------------------------------ what it is doing
    property string cue: ""              // a mood from the assistant (companion tool) or an event, for a moment
    property bool listening: false
    property bool speaking: false
    property bool sleepy: false
    property real lastActivity: Date.now()
    function poke() { lastActivity = Date.now(); if (sleepy) { sleepy = false; body.blinkNow(); } }
    readonly property bool toolRunning: {
        for (let i = ai.messages.count - 1; i >= 0; i--) { const m = ai.messages.get(i); if (m.kind === "tool") return m.status === "running" || m.status === "confirm"; if (m.kind === "user") break; }
        return false;
    }
    readonly property bool confirming: confirmIndex >= 0
    readonly property int confirmIndex: {
        for (let i = ai.messages.count - 1; i >= 0; i--) { const m = ai.messages.get(i); if (m.kind === "tool" && m.status === "confirm") return i; if (m.kind === "user") break; }
        return -1;
    }
    readonly property string mood: cue !== "" ? cue : listening ? "listening" : confirming ? "confused" : ai.busy ? (toolRunning ? "working" : "thinking") : sleepy ? "sleeping" : "idle"
    Timer { id: cueTimer; onTriggered: root.cue = "" }
    // pointing: it walks over to the thing, stands beside it, aims a hand at it and outlines it (a border that pulses, optionally with
    // the rest of the screen dimmed). {window: uid} outlines that window; {x, y, w, h} (fractions of the screen or pixels) a region;
    // {x, y} alone a small box around that spot. {hold: seconds}, {dim: true}.
    property bool spotOn: false
    property bool spotDim: false
    property real spotX: 0
    property real spotY: 0
    property real spotW: 0
    property real spotH: 0
    Timer { id: unpoint; interval: 8000; onTriggered: root.stopPointing() }
    // where to stand next to a rectangle: a side with room (nearest to where it is now), else inside its corner
    function standSpot(r) {
        const W = win.width, H = win.height, m = 10, g = 16;
        const cands = [
            [r.x - bw - g, r.y + r.h / 2 - bh * 0.6], [r.x + r.w + g, r.y + r.h / 2 - bh * 0.6],
            [r.x + r.w / 2 - bw / 2, r.y - bh - m], [r.x + r.w / 2 - bw / 2, r.y + r.h + m]
        ];
        let best = null, bestD = 1e9;
        for (const c of cands) {
            const x = Math.max(8, Math.min(W - bw - 8, c[0])), y = Math.max(8, Math.min(H - bh - 8, c[1]));
            const overlaps = x < r.x + r.w + 4 && x + bw > r.x - 4 && y < r.y + r.h + 4 && y + bh > r.y - 4;
            if (overlaps) continue;
            const d = Math.hypot(x - wx, y - wy);
            if (d < bestD) { bestD = d; best = [x, y]; }
        }
        if (!best) best = [Math.max(8, Math.min(W - bw - 8, r.x + r.w - bw - 24)), Math.max(8, Math.min(H - bh - 8, r.y + r.h - bh - 24))];
        return best;
    }
    function pointAtRect(r, holdMs, dim) {
        spotX = r.x; spotY = r.y; spotW = r.w; spotH = r.h; spotDim = !!dim; spotOn = true;
        const st = standSpot(r);
        unpoint.stop();
        body.cancelPointOnly();
        placeAt(st[0], st[1], false);
        poke();
        const aim = () => {
            // the hand aims at the middle of the thing (or its nearest edge when it is big)
            const tx = Math.max(r.x + 8, Math.min(r.x + r.w - 8, wx + bw / 2)), ty = Math.max(r.y + 8, Math.min(r.y + r.h - 8, wy + bh / 2));
            const cxm = r.x + r.w / 2, cym = r.y + r.h / 2;
            const sx = r.w * r.h > win.width * win.height * 0.25 ? tx : cxm, sy = r.w * r.h > win.width * win.height * 0.25 ? ty : cym;
            body.pointAt((sx - wx) / body.unit, (sy - wy) / body.unit);
            unpoint.interval = holdMs && holdMs > 0 ? holdMs : 8000;
            unpoint.restart();
        };
        if (Math.hypot(st[0] - wx, st[1] - wy) < 6) aim(); else onArrive = aim;
    }
    function stopPointing() {
        unpoint.stop(); spotOn = false; onArrive = null; body.stopPoint();
        // and back to where it lives
        if (!drag.active) place(homeX, homeY);
    }
    // {x, y, w, h} as fractions of the screen (0..1) or pixels, or {window: uid}, optionally {hold: seconds, dim: true}
    function pointTarget(p) {
        let r = null;
        if (p.window !== undefined && p.window !== null) {
            const w = OxideState.windows.find(w => w.uid === p.window);
            const o = OxideState.outputs.find(o => o.name === (win.screen ? win.screen.name : "")) || OxideState.outputs[0];
            if (w && w.geometry && o) r = { x: w.geometry[0] - o.x, y: w.geometry[1] - o.y, w: w.geometry[2], h: w.geometry[3] };
        } else if (p.x !== undefined && p.y !== undefined) {
            const frac = p.x <= 1.0001 && p.y <= 1.0001 && (p.w === undefined || p.w <= 1.0001) && (p.h === undefined || p.h <= 1.0001);
            const k = (v, size) => frac ? v * size : v;
            const w = p.w !== undefined ? k(p.w, win.width) : 96, h = p.h !== undefined ? k(p.h, win.height) : 96;
            const cx = p.w !== undefined ? k(p.x, win.width) + w / 2 : k(p.x, win.width), cy = p.h !== undefined ? k(p.y, win.height) + h / 2 : k(p.y, win.height);
            r = { x: cx - w / 2, y: cy - h / 2, w: w, h: h };
        }
        if (!r || r.w <= 0 || r.h <= 0) return;
        r.x = Math.max(0, Math.min(win.width - 8, r.x)); r.y = Math.max(0, Math.min(win.height - 8, r.y));
        r.w = Math.min(r.w, win.width - r.x); r.h = Math.min(r.h, win.height - r.y);
        pointAtRect(r, (p.hold || 8) * 1000, p.dim === true);
    }
    function setCue(m, ms) { cue = m; cueTimer.interval = ms || 2200; cueTimer.restart(); if (m !== "sleeping") poke(); }
    Timer { interval: 20000; running: root.shown && root.sleepMinutes > 0; repeat: true; onTriggered: { if (!ai.busy && !root.listening && !root.speaking && !input.open && Date.now() - root.lastActivity > root.sleepMinutes * 60000) root.sleepy = true; } }

    // ------------------------------------------------------------------ where it is
    readonly property var screenObj: OxideState.activeScreen
    property real homeX: cfg.homeX !== undefined ? cfg.homeX : 0.93      // as fractions of the screen (saved)
    property real homeY: cfg.homeY !== undefined ? cfg.homeY : 0.9
    property bool snap: false                          // jump instead of glide
    property real px: 0                                // the character's top-left corner on the overlay
    property real py: 0
    readonly property real bw: body.width
    readonly property real bh: body.height
    // the walk: where it is (wx, wy), how fast it goes, and the steps it takes on the way
    property real wx: 0
    property real wy: 0
    property real wvx: 0
    property real wvy: 0
    property real stepAcc: 0
    property real leanV: 0
    property var onArrive: null
    function placeAt(x, y, instant) {
        px = Math.max(8, Math.min(win.width - bw - 8, x)); py = Math.max(8, Math.min(win.height - bh - 8, y));
        if (instant) { wx = px; wy = py; wvx = 0; wvy = 0; }
    }
    function place(fx, fy, instant) {
        const W = win.width, H = win.height; if (W <= 0) return;
        snap = !!instant;
        placeAt(fx * W - bw / 2, fy * H - bh, instant);
        if (instant) snapOff.restart();
    }
    FrameAnimation {
        running: root.shown && !drag.active && (Math.abs(root.px - root.wx) > 0.4 || Math.abs(root.py - root.wy) > 0.4 || Math.abs(root.wvx) + Math.abs(root.wvy) > 2)
        onTriggered: root.walkStep(frameTime)
    }
    function walkStep(dt) {
        dt = Math.min(dt, 0.033);
        const dx = px - wx, dy = py - wy, dist = Math.hypot(dx, dy);
        // it speeds up, walks at a pace that fits the distance, and slows down smoothly so it stops where it meant to
        const want = Math.min(dist > 320 ? 700 : 480, dist * 5.2);
        const a = 1 - Math.exp(-dt * 9);
        wvx += ((dist > 0.01 ? dx / dist * want : 0) - wvx) * a;
        wvy += ((dist > 0.01 ? dy / dist * want : 0) - wvy) * a;
        wx += wvx * dt; wy += wvy * dt;
        const speed = Math.hypot(wvx, wvy);
        stepAcc += speed * dt;
        if (speed > 60 && stepAcc > 36) { stepAcc = 0; body.stepOnce(speed); }
        leanV = Math.max(-1, Math.min(1, wvx / 480));
        if (dist < 0.8 && speed < 10) {
            wx = px; wy = py; wvx = 0; wvy = 0; leanV = 0;
            const f = onArrive; onArrive = null;
            if (f) f();
        }
    }
    Timer { id: snapOff; interval: 30; onTriggered: root.snap = false }
    function goTo(where) {
        poke();
        if (where === "top-left") place(0.07, 0.2);
        else if (where === "top-right") place(0.93, 0.2);
        else if (where === "bottom-left") place(0.07, 0.9);
        else if (where === "bottom-right") place(0.93, 0.9);
        else if (where === "center") place(0.5, 0.55);
        else if (where === "window") {
            const f = OxideState.windows.find(w => w.focused);
            if (f && screenObj) { const g = f.geometry; place((g[0] + g[2] - screenObj.x - 40) / win.width, (g[1] - screenObj.y + g[3] * 0.0 + 120) / win.height); }
        }
    }
    onShownChanged: { if (shown) { sleepy = false; place(homeX, homeY, true); entrance.restart(); input.open = false; } }
    Connections { target: win; function onWidthChanged() { if (root.shown) root.place(root.homeX, root.homeY, true); } function onHeightChanged() { if (root.shown) root.place(root.homeX, root.homeY, true); } }
    // the character follows the screen you are working on
    onScreenObjChanged: if (shown) place(homeX, homeY, true)

    // ------------------------------------------------------------------ the overlay
    PanelWindow {
        id: win
        screen: root.screenObj
        visible: root.shown || char.appear > 0.02
        color: "transparent"
        anchors { top: true; bottom: true; left: true; right: true }
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "oxide-companion"
        WlrLayershell.keyboardFocus: root.shown && (input.open) ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None
        // only the character, its bubble and its menus take clicks; the desktop below stays yours
        mask: null
        // what takes clicks: the shape of each part while it is shown, nothing while it is not
        Item { id: bubbleHit; x: bubble.x; y: bubble.y; width: bubble.visible && bubble.opacity > 0.3 ? bubble.width : 0; height: bubble.visible && bubble.opacity > 0.3 ? bubble.height : 0 }
        Item { id: inputHit; x: input.x; y: input.y; width: input.open ? input.width : 0; height: input.open ? input.height : 0 }
        Item { id: menuHit; x: menu.x; y: menu.y; width: menu.open ? menu.width : 0; height: menu.open ? menu.height : 0 }

        // ---- what it points at: an outline that pulses around the thing (and optionally the rest of the screen dimmed)
        Item {
            id: spotlight
            anchors.fill: parent
            visible: opacity > 0.01
            opacity: root.spotOn ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Theme.normal } }
            readonly property real dimAlpha: root.spotDim ? 0.42 : 0
            Rectangle { x: 0; y: 0; width: parent.width; height: Math.max(0, root.spotY); color: "#000000"; opacity: spotlight.dimAlpha }
            Rectangle { x: 0; y: root.spotY + root.spotH; width: parent.width; height: Math.max(0, parent.height - root.spotY - root.spotH); color: "#000000"; opacity: spotlight.dimAlpha }
            Rectangle { x: 0; y: root.spotY; width: Math.max(0, root.spotX); height: root.spotH; color: "#000000"; opacity: spotlight.dimAlpha }
            Rectangle { x: root.spotX + root.spotW; y: root.spotY; width: Math.max(0, parent.width - root.spotX - root.spotW); height: root.spotH; color: "#000000"; opacity: spotlight.dimAlpha }
            // the glow that breathes, then the line
            Rectangle {
                id: glow
                x: root.spotX - 9; y: root.spotY - 9; width: root.spotW + 18; height: root.spotH + 18; radius: 18
                color: "transparent"; border.width: 8; border.color: Theme.accent
                property real t: 0
                opacity: 0.12 + 0.2 * t
                SequentialAnimation on t { running: root.spotOn; loops: Animation.Infinite; NumberAnimation { to: 1; duration: 700; easing.type: Easing.InOutSine } NumberAnimation { to: 0; duration: 700; easing.type: Easing.InOutSine } }
            }
            Rectangle {
                x: root.spotX - 4; y: root.spotY - 4; width: root.spotW + 8; height: root.spotH + 8; radius: 12
                color: Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.07)
                border.width: 3; border.color: Theme.accent
            }
        }

        // ---- the character
        Item {
            id: char
            x: root.px; y: root.py
            width: body.width; height: body.height
            // the position is simulated (root.walkStep): it accelerates, walks, slows down and stops, a step at a time
            Binding { target: char; property: "x"; value: root.wx; when: !drag.active }
            Binding { target: char; property: "y"; value: root.wy; when: !drag.active }
            // it pops in and out: it grows from its feet (one moving value)
            property real appear: root.shown ? 1 : 0
            Behavior on appear { NumberAnimation { duration: root.shown ? Theme.spatial : Theme.normal; easing.type: root.shown ? Easing.OutBack : Easing.OutCubic; easing.overshoot: 1.2 } }
            transform: Scale { origin.x: char.width / 2; origin.y: char.height; xScale: 0.6 + 0.4 * char.appear; yScale: 0.6 + 0.4 * char.appear }

            CompanionBody {
                id: body
                unit: root.unit
                active: root.shown
                mood: root.mood
                speaking: root.speaking
                lean: root.leanV
                opacity: root.sleepy ? 0.82 : 1
                Behavior on opacity { NumberAnimation { duration: Theme.slow } }
            }
            // the click area is the body only, not the whole box
            Item { id: hit; x: body.width * 0.12; y: body.height * 0.1; width: body.width * 0.76; height: body.height * 0.86
                MouseArea {
                    id: ma
                    anchors.fill: parent
                    hoverEnabled: true
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    cursorShape: Qt.PointingHandCursor
                    onEntered: { root.poke(); }
                    onPositionChanged: m => { body.lookX = (m.x - width / 2) / width * 1.6; body.lookY = (m.y - height / 3) / height * 1.2; }
                    onExited: { body.lookX = 0; body.lookY = 0; }
                    onClicked: m => {
                        root.poke();
                        if (m.button === Qt.RightButton) { menu.open = !menu.open; return; }
                        menu.open = false;
                        if (root.listening) { root.stopListening(); return; }
                        input.open = !input.open;
                        if (input.open) input.focusField();
                    }
                    onDoubleClicked: { root.setCue("happy", 1800); input.open = false; }
                }
                DragHandler { id: drag; target: char; onActiveChanged: { if (!active) { root.px = char.x; root.py = char.y; root.wx = char.x; root.wy = char.y; root.wvx = 0; root.wvy = 0; root.homeX = (char.x + root.bw / 2) / win.width; root.homeY = (char.y + root.bh) / win.height; root.saveCfg({ homeX: root.homeX, homeY: root.homeY }); } else root.poke(); } }
            }
        }

        // ---- the bubble: what it says (it stays until you close it or say something else), what it is doing, a question for you
        Rectangle {
            id: bubble
            readonly property bool toLeft: char.x > win.width / 2           // it opens toward the middle of the screen
            readonly property string line: root.bubbleText
            readonly property real maxW: Math.min(640, Math.max(360, win.width * 0.38))
            visible: root.shown && opacity > 0.01
            opacity: (root.bubbleText !== "" || root.confirming || root.statusText !== "") ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
            width: Math.min(maxW, Math.max(140, content.implicitWidth + 36))
            height: flick.height + 24
            radius: Theme.rPop
            color: Theme.surface
            border.color: root.confirming ? Theme.alpha(Theme.warn, 0.7) : Theme.line
            x: toLeft ? Math.max(8, char.x - width + body.width * 0.2) : Math.min(win.width - width - 8, char.x + body.width * 0.8)
            // above the character, and above the box you type in while that is open
            y: Math.max(8, (input.open ? input.y - 10 : char.y + 10) - height)
            // it grows out of the character
            transformOrigin: toLeft ? Item.BottomRight : Item.BottomLeft
            scale: 0.9 + 0.1 * opacity
            Flickable {
                id: flick
                x: 18; y: 12
                width: bubble.width - 36
                height: Math.min(content.implicitHeight, win.height * 0.55)
                contentHeight: content.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // a long answer shows its last lines while it is written, then you scroll
                Column {
                    id: content
                    width: flick.width
                    spacing: 8
                    Txt { visible: root.bubbleText !== ""; width: parent.width; text: root.bubbleText; wrapMode: Text.Wrap; font.pixelSize: 14; lineHeight: 1.18; textFormat: Text.PlainText }
                    Txt { visible: root.statusText !== "" && !root.confirming; width: parent.width; text: root.statusText; color: Theme.muted; font.pixelSize: 11; elide: Text.ElideRight }
                    // permission question
                    Column {
                        visible: root.confirming; width: parent.width; spacing: 8
                        Txt { width: parent.width; wrapMode: Text.Wrap; font { pixelSize: 12; family: Theme.mono }
                            text: root.confirmIndex >= 0 ? root.ai.messages.get(root.confirmIndex).summary : "" }
                        Row { spacing: 8
                            Chip { label: "Allow"; icon: "check"; on: true; onClicked: root.ai.confirm(root.ai.messages.get(root.confirmIndex).tid, true) }
                            Chip { label: "No"; danger: true; onClicked: root.ai.confirm(root.ai.messages.get(root.confirmIndex).tid, false) }
                        }
                    }
                    // suggestions from it (proactive) and options
                    Row { visible: root.bubbleActions.length > 0 && !root.confirming; spacing: 8
                        Repeater {
                            model: root.bubbleActions
                            Chip { required property var modelData; label: modelData.label; on: !!modelData.primary; onClicked: root.runAction(modelData) }
                        }
                    }
                }
            }
            // the tail
            Rectangle { visible: !input.open; width: 12; height: 12; rotation: 45; color: bubble.color; border.color: bubble.border.color
                x: bubble.toLeft ? bubble.width - 30 : 18; y: bubble.height - 7
                z: -1 }
            // closing it is a choice of yours
            Rectangle {
                visible: root.bubbleText !== "" && !root.confirming
                x: bubble.width - 26; y: 6; width: 20; height: 20; radius: 10
                color: closeMa.containsMouse ? Theme.raised : "transparent"
                Icon { anchors.centerIn: parent; name: "close"; size: 12; color: Theme.muted }
                MouseArea { id: closeMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: { root.bubbleText = ""; root.bubbleActions = []; root.poke(); } }
            }
        }

        // ---- ask it something
        Rectangle {
            id: input
            property bool open: false
            function focusField() { field.forceActiveFocus(); }
            visible: root.shown && opacity > 0.01
            opacity: open ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
            width: 360; height: 46; radius: height / 2
            color: Theme.surface; border.color: Theme.alpha(Theme.accent, 0.55)
            x: Math.max(8, Math.min(win.width - width - 8, char.x + body.width / 2 - width / 2))
            y: Math.max(8, char.y - height - 8)
            scale: 0.92 + 0.08 * opacity
            transformOrigin: Item.Bottom
            onOpenChanged: if (open) { field.text = ""; field.forceActiveFocus(); root.poke(); }
            TextInput {
                id: field
                x: 18; width: parent.width - 18 - 84; anchors.verticalCenter: parent.verticalCenter
                color: Theme.text; font { family: Theme.sans; pixelSize: 14 }
                selectionColor: Theme.alpha(Theme.accent, 0.5); clip: true
                activeFocusOnTab: true
                Keys.onEscapePressed: input.open = false
                Keys.onReturnPressed: root.submit(text)
                Txt { visible: field.text === ""; text: "Ask me, or tell me what to do"; color: Theme.muted; anchors.verticalCenter: parent.verticalCenter }
            }
            Row {
                anchors.right: parent.right; anchors.rightMargin: 8; anchors.verticalCenter: parent.verticalCenter; spacing: 2
                IconButton { icon: "microphone"; tint: root.listening ? Theme.accent : Theme.muted; onClicked: root.listen() }
                IconButton { icon: "send"; tint: field.text !== "" ? Theme.accent : Theme.muted; onClicked: root.submit(field.text) }
            }
        }

        // ---- its menu
        Rectangle {
            id: menu
            property bool open: false
            visible: root.shown && opacity > 0.01
            opacity: open ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Theme.fast } }
            width: 220; height: items.implicitHeight + 12; radius: Theme.rBox
            color: Theme.surface; border.color: Theme.line
            x: Math.max(8, Math.min(win.width - width - 8, char.x + body.width / 2 - width / 2))
            y: Math.max(8, char.y - height - 6)
            scale: 0.94 + 0.06 * opacity; transformOrigin: Item.Bottom
            Column {
                id: items
                x: 6; y: 6; width: parent.width - 12
                Repeater {
                    model: [
                        { label: "Open the chat", act: "chat" },
                        { label: root.sleepy ? "Wake up" : "Take a nap", act: "nap" },
                        { label: root.voiceReplies ? "Stop speaking answers" : "Speak answers", act: "voice" },
                        { label: root.proactiveOn ? "Stop suggestions" : "Allow suggestions", act: "pro" },
                        { label: "Companion settings", act: "settings" },
                        { label: "Send it away", act: "hide" }
                    ]
                    Rectangle {
                        required property var modelData
                        width: items.width; height: 32; radius: Theme.rControl
                        color: mm.containsMouse ? Theme.raised : "transparent"
                        Txt { x: 10; anchors.verticalCenter: parent.verticalCenter; text: modelData.label; font.pixelSize: 13 }
                        MouseArea { id: mm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: { menu.open = false; root.menuAct(modelData.act); } }
                    }
                }
            }
        }
    }

    function menuAct(a) {
        poke();
        if (a === "chat") openChat();
        else if (a === "nap") { sleepy = !sleepy; if (sleepy) setCue("sleeping", 100); }
        else if (a === "voice") saveCfg({ voiceReplies: !voiceReplies });
        else if (a === "pro") saveCfg({ proactiveEnabled: !proactiveOn });
        else if (a === "settings") Quickshell.execDetached(["oxide-settings", "assistant"]);
        else if (a === "hide") shown = false;
    }

    // a greeting: it pops in, looks around, blinks
    SequentialAnimation { id: entrance
        ScriptAction { script: { body.play("wave"); } }
        PauseAnimation { duration: 1100 }
        ScriptAction { script: { body.blinkNow(); input.open = true; input.focusField(); } }
    }

    // ------------------------------------------------------------------ talking and listening
    property string bubbleText: ""
    property var bubbleActions: []
    readonly property string statusText: {
        if (!ai.busy) return "";
        for (let i = ai.messages.count - 1; i >= 0; i--) {
            const m = ai.messages.get(i);
            if (m.kind === "tool") return m.status === "running" ? toolLabel(m.name, m.input) : "";
            if (m.kind === "user") break;
        }
        return "";
    }
    function toolLabel(name, input) {
        let v = {}; try { v = JSON.parse(input); } catch (e) {}
        switch (name) {
        case "open_app": return "Opening " + (v.target || "an app") + "…";
        case "window": return ({ close: "Closing a window", focus: "Switching windows", move_to_workspace: "Moving a window", maximize: "Maximizing", minimize: "Minimizing" })[v.op] || "Moving windows…";
        case "arrange": return "Arranging windows…";
        case "wait_window": return "Waiting for " + (v.match || "the window") + "…";
        case "shell": return "Running a command…";
        case "files": return "Working with files…";
        case "show": return "Drawing something…";
        case "volume": return "Setting the volume…";
        case "oxide_config": return "Changing a setting…";
        case "screenshot": return "Looking at the screen…";
        default: return "Working…";
        }
    }
    function submit(text) {
        const t = text.trim(); if (t === "") return;
        if (ai.busy) { return; }
        poke(); input.open = false; bubbleText = ""; bubbleActions = [];
        speech.running = false;
        ai.send(t, false);
    }
    // the answer appears in the bubble as it is written
    Connections {
        target: root.ai
        function onTurnDone(reply, byVoice) {
            root.bubbleText = reply;
            if (reply !== "") { root.setCue("happy", 1500); hideBubble.stop(); }
            if (reply !== "" && root.voiceReplies && (byVoice || root.cfg.voiceAlways)) root.speak(reply);
        }
        function onFailed(message) { root.setCue("confused", 3000); body.play("shrug"); root.bubbleText = message; hideBubble.stop(); }
        function onPanel(spec) { root.showPanel(spec); }
        function onCompanionCue(c) {
            if (!root.shown) root.shown = true;
            if (c.mood) root.setCue(c.mood, c.mood === "sleeping" ? 4000 : 3500);
            if (c.say) { root.bubbleText = c.say; hideBubble.stop(); if (root.voiceReplies) root.speak(c.say); }
            if (c.go) root.goTo(c.go);
            if (c.gesture) body.play(c.gesture);
            if (c.point) root.pointTarget(c.point);
            if (c.point === false) root.stopPointing();
        }
        function onTasksChanged(items) { root.tasks = items; }
    }
    Connections { target: root.ai; function onBusyChanged() { if (root.ai.busy) { root.poke(); hideBubble.stop(); } } }
    Timer { id: hideBubble; onTriggered: { if (!root.confirming) { root.bubbleText = ""; root.bubbleActions = []; } } }
    // while it is writing the answer, the bubble shows the words so far
    Connections { target: root.ai.messages; function onDataChanged() { if (root.ai.busy && root.ai.streaming >= 0) { root.bubbleText = root.ai.messages.get(root.ai.streaming).text; } } }

    Process { id: speech
        stdout: SplitParser {}
        onRunningChanged: root.speaking = running
    }
    function speak(text) { speech.running = false; speech.command = ["oxide-ai", "--say", text]; speech.running = true; }
    function stopSpeaking() { speech.running = false; }

    Process { id: listener
        command: ["oxide-ai", "--listen"]
        stdout: SplitParser {
            onRead: line => {
                let v; try { v = JSON.parse(line); } catch (e) { return; }
                if (v.state === "listening") root.listening = true;
                else if (v.state === "thinking") { root.listening = false; root.cue = ""; }
                else if (v.ok === true) { root.listening = false; root.bubbleText = ""; root.ai.send(v.text, true); }
                else if (v.ok === false) { root.listening = false; root.setCue("confused", 2500); root.bubbleText = v.error; hideBubble.interval = 9000; hideBubble.restart(); }
            }
        }
        onRunningChanged: if (!running) root.listening = false
    }
    function listen() { poke(); stopSpeaking(); input.open = false; if (!listener.running) { bubbleText = ""; listener.running = true; } }
    function stopListening() { listener.running = false; listening = false; }

    // ------------------------------------------------------------------ panels (their own small windows)
    property var tasks: []
    FileView { id: tasksFile; path: Theme.configDir + "/ai-tasks.json"; watchChanges: true; onFileChanged: reload(); onLoaded: { try { root.tasks = JSON.parse(text()); } catch (e) { root.tasks = []; } } }
    property var panelSpecs: ({})
    property var panelIds: []
    property var panelPos: ({})
    function showPanel(spec) {
        poke();
        input.open = false;
        if (!shown) shown = true;
        if (spec.kind === "close") { closePanel(spec.id); return; }
        const specs = Object.assign({}, panelSpecs); specs[spec.id] = spec; panelSpecs = specs;
        if (panelIds.indexOf(spec.id) < 0) {
            // new panels line up beside the character, nearest first, bottoms level with its feet; at most four stay (the oldest goes)
            const n = panelIds.length;
            if (n >= 4) closePanel(panelIds[0]);
            const k = panelIds.length;
            const left = char.x > win.width / 2;
            const pos = Object.assign({}, panelPos);
            const colW = 356;
            pos[spec.id] = { x: Math.max(12, Math.min(win.width - colW, left ? char.x - (k % 3 + 1) * colW + 24 : char.x + body.width + 16 + (k % 3) * colW)), y: Math.max(40, char.y + body.height - 440 - Math.floor(k / 3) * 40) };
            panelPos = pos;
            panelIds = panelIds.concat([spec.id]);
        }
        if (spec.ttl) { const id = spec.id; Qt.callLater(() => ttl.add(id, spec.ttl)); }
        if (spec.kind === "dashboard") dashHold = true;
    }
    function closePanel(id) {
        panelIds = panelIds.filter(x => x !== id);
        const s = Object.assign({}, panelSpecs); delete s[id]; panelSpecs = s;
        if (!panelIds.some(i => panelSpecs[i] && panelSpecs[i].kind === "dashboard")) dashHold = false;
    }
    QtObject { id: ttl
        property var timers: ({})
        function add(id, secs) { const t = Qt.createQmlObject('import QtQuick; Timer { property string pid: ""; onTriggered: { root.closePanel(pid); destroy(); } }', root); t.pid = id; t.interval = secs * 1000; t.running = true; }
    }
    Variants {
        model: root.panelIds
        PanelWindow {
            id: pw
            required property string modelData
            readonly property var spec: root.panelSpecs[modelData] || ({ kind: "text", lines: [] })
            screen: root.screenObj
            color: "transparent"
            anchors { top: true; left: true }
            margins.left: Math.round((root.panelPos[modelData] || { x: 100 }).x)
            margins.top: Math.round(Math.max(40, Math.min((root.panelPos[modelData] || { y: 100 }).y, win.height - implicitHeight - 12)))
            implicitWidth: card.width + 8
            implicitHeight: card.height + 8
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "oxide-companion-panel"
            CompanionPanel {
                id: card
                spec: pw.spec
                stats: root.stats
                history: root.hist
                tasks: root.tasks
                onCloseRequested: root.closePanel(pw.modelData)
                onAsk: text => root.ai.send(text, false)
                onToggleTask: i => { const t = root.tasks.slice(); t[i] = Object.assign({}, t[i], { done: !t[i].done }); root.tasks = t; tasksFile.setText(JSON.stringify(t, null, 2)); }
                onFinished: label => { root.setCue("happy", 4000); root.bubbleText = label + " is done"; hideBubble.interval = 8000; hideBubble.restart(); Quickshell.execDetached(["notify-send", "-a", "Oxide", label, "Time is up"]); }
                // moving the card moves its window (margins), not a drawn copy
                onMoved: { const p = Object.assign({}, root.panelPos); p[pw.modelData] = { x: (p[pw.modelData].x) + card.x, y: (p[pw.modelData].y) + card.y }; card.x = 0; card.y = 0; root.panelPos = p; }
            }
        }
    }

    // ------------------------------------------------------------------ the numbers (dashboard) and what it notices (proactive)
    property var stats: ({})
    property var hist: ({})
    property bool dashHold: false
    Process {
        id: metrics
        command: ["oxide-ai", "--metrics", root.dashHold ? "1" : "5"]
        running: root.dashHold || (root.proactiveOn && root.shown)
        stdout: SplitParser {
            onRead: line => {
                let v; try { v = JSON.parse(line); } catch (e) { return; }
                root.stats = v;
                const h = Object.assign({}, root.hist);
                for (const k of ["cpu", "mem", "net_down"]) if (v[k] !== undefined) { h[k] = (h[k] || []).concat([v[k]]).slice(-60); }
                if (root.dashHold) root.hist = h;
                root.watch(v);
            }
        }
    }
    onDashHoldChanged: { metrics.running = false; restartMetrics.start(); }
    Timer { id: restartMetrics; interval: 200; onTriggered: metrics.running = root.dashHold || (root.proactiveOn && root.shown) }

    property var cooldown: ({})
    property real lastBubble: 0
    property int hot: 0
    property int lowMem: 0
    function quiet() {
        // never while something is fullscreen, while it is busy, or too soon after the last thing it said
        const full = OxideState.windows.some(w => w.focused && w.fullscreen);
        return full || ai.busy || listening || input.open || (Date.now() - lastBubble < 180000) || bubbleText !== "";
    }
    function suggest(kind, text, actions, cool) {
        if (!proactiveOn || quiet()) return;
        if ((cooldown[kind] || 0) > Date.now()) return;
        const c = Object.assign({}, cooldown); c[kind] = Date.now() + (cool || 1800000); cooldown = c;
        lastBubble = Date.now();
        bubbleText = text;
        bubbleActions = actions.concat([{ label: "Not now", snooze: kind }]);
        setCue("confused", 1500);
        hideBubble.interval = 30000; hideBubble.restart();
    }
    function runAction(a) {
        poke();
        if (a.snooze) { const c = Object.assign({}, cooldown); c[a.snooze] = Date.now() + 7200000; cooldown = c; }
        if (a.say) ai.send(a.say, false);
        bubbleText = ""; bubbleActions = [];
    }
    function watch(v) {
        if (!proactiveOn || !shown) return;
        // a hungry process: over 85 % of the processor for half a minute
        const top = (v.top || [])[0];
        hot = top && top.cpu >= 85 ? hot + 1 : 0;
        if (pro.resources && hot >= 6) { hot = 0; suggest("cpu", top.name + " is using " + Math.round(top.cpu) + " % of the processor.", [{ label: "Look into it", primary: true, say: "[event] The process " + top.name + " has used " + Math.round(top.cpu) + "% CPU for over 30 seconds. Find out what it is and whether it is a problem, tell me in two lines, and offer one fix." }]); }
        lowMem = v.mem >= 93 ? lowMem + 1 : 0;
        if (pro.resources && lowMem >= 3) { lowMem = 0; suggest("mem", "Memory is nearly full (" + Math.round(v.mem) + " %).", [{ label: "What uses it?", primary: true, say: "[event] Memory is at " + Math.round(v.mem) + "%. Show me what uses the most memory and suggest what I can close." }]); }
        if (pro.resources && v.disk >= 95) suggest("disk", "The disk is " + Math.round(v.disk) + " % full.", [{ label: "Find big files", primary: true, say: "[event] The root disk is " + Math.round(v.disk) + "% full. Find the biggest things I can safely clean up (caches, old logs, trash) and tell me, without deleting anything yet." }], 21600000);
        if (pro.battery && v.battery !== undefined && v.battery <= 15 && !v.charging) suggest("battery", "Battery at " + Math.round(v.battery) + " %.", [{ label: "Save power", primary: true, say: "[event] The battery is at " + Math.round(v.battery) + "% and not charging. Switch to the eco profile, lower the brightness a bit and tell me in one line what you changed." }], 7200000);
    }
    // crashes: systemd keeps a record of every crashed program
    Process {
        id: crashes
        property var seen: ({})
        property bool first: true
        command: ["coredumpctl", "list", "--no-pager", "--json=short", "--since", "-3min"]
        stdout: StdioCollector {
            onStreamFinished: {
                let list = []; try { list = JSON.parse(text); } catch (e) { return; }
                for (const c of list) {
                    const key = c.pid + "@" + c.time;
                    if (crashes.seen[key]) continue;
                    crashes.seen[key] = true;
                    if (crashes.first) continue;
                    const name = (c.exe || "a program").split("/").pop();
                    if (root.pro.crashes) root.suggest("crash-" + name, name + " crashed.", [{ label: "Why?", primary: true, say: "[event] " + name + " (pid " + c.pid + ", signal " + c.sig + ") just crashed. Look at coredumpctl and the journal, tell me the likely cause in two lines, and offer to start it again." }], 300000);
                }
                crashes.first = false;
            }
        }
    }
    Timer { interval: 25000; running: root.proactiveOn && root.pro.crashes && root.shown; repeat: true; triggeredOnStart: true; onTriggered: if (!crashes.running) crashes.running = true }
    // a messy workspace: four or more windows lying over each other
    Timer {
        interval: 45000; running: root.proactiveOn && root.pro.layout && root.shown; repeat: true
        onTriggered: {
            const ws = OxideState.active;
            const w = OxideState.windows.filter(x => x.workspace === ws);
            if (w.length < 4 || w.filter(x => x.floating).length < 3) return;
            let overlaps = 0;
            for (let i = 0; i < w.length; i++) for (let j = i + 1; j < w.length; j++) {
                const a = w[i].geometry, b = w[j].geometry;
                const ox = Math.max(0, Math.min(a[0] + a[2], b[0] + b[2]) - Math.max(a[0], b[0])), oy = Math.max(0, Math.min(a[1] + a[3], b[1] + b[3]) - Math.max(a[1], b[1]));
                if (ox * oy > 0.3 * Math.min(a[2] * a[3], b[2] * b[3])) overlaps++;
            }
            if (overlaps >= 3) root.suggest("layout", "These windows are lying on top of each other.", [{ label: "Tidy up", primary: true, say: "Arrange the windows on this workspace in a clean grid." }], 1800000);
        }
    }
    // it notices what you do: a new window makes it glance toward it, a workspace change makes it look up
    property int lastWindows: -1
    Connections {
        target: OxideState
        function onWindowsChanged() {
            const n = OxideState.windows.length;
            if (root.lastWindows >= 0 && root.shown && !root.sleepy && root.mood === "idle") { body.blinkNow(); const f = OxideState.windows.find(w => w.focused); if (f && root.screenObj) { const cx = f.geometry[0] + f.geometry[2] / 2 - root.screenObj.x; body.gx = Math.max(-1, Math.min(1, (cx - char.x) / 600)); glanceBack.restart(); } }
            root.lastWindows = n;
        }
    }
    Timer { id: glanceBack; interval: 1300; onTriggered: { body.gx = 0; body.gy = 0; } }

    // ------------------------------------------------------------------ for the key bind and other programs
    // Super+Shift+A: appear (and listen for typing); again with the box open: go away
    function toggle() {
        if (!shown) shown = true;
        else if (input.open) { input.open = false; shown = false; }
        else { poke(); input.open = true; input.focusField(); }
    }
    IpcHandler {
        target: "companion"
        function toggle(): void { root.toggle(); }
        function summon(): void { root.shown = true; }
        function hide(): void { root.shown = false; }
        function say(text: string): void { root.shown = true; root.bubbleText = text; hideBubble.stop(); if (root.voiceReplies) root.speak(text); }
        function ask(text: string): void { root.shown = true; root.ai.send(text, false); }
        function listen(): void { root.shown = true; root.listen(); }
        // for tests and demos: hold a mood for a minute ("idle" lets go)
        function gesture(name: string): void { root.shown = true; body.play(name); }
        function point(x: real, y: real): void { root.shown = true; root.pointTarget({ x: x, y: y }); }
        function outline(x: real, y: real, w: real, h: real): void { root.shown = true; root.pointTarget({ x: x, y: y, w: w, h: h, dim: true }); }
        function unpoint(): void { root.stopPointing(); }
        function mood(name: string): void { root.shown = true; if (name === "idle") root.cue = ""; else root.setCue(name, 60000); }
    }
}
