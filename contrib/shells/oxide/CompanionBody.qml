// The mascot: the Oxide logo come alive. The tall tile is its body (brushed rust, a dark visor with a face of light), the two
// small tiles are its hands: they float next to it, trail behind when it moves, point, clap and hold things. It is a dry,
// capable little machine, not a toy: the humor is in the timing (an eye roll, a sigh, a slow clap).
// Everything is drawn with plain shapes (no images), so it follows the theme and costs nothing while it is still.
//
// Physics: the body, the antenna and both hands are springs (a hop has gravity and a short squash on landing; moving the
// character makes the hands lag and the body lean; flakes of rust fall). The simulation only runs while something moves; a
// still mascot draws no frames.
//
// Mood: "idle" | "thinking" | "listening" | "working" | "happy" | "confused" | "sleeping", each with its own ambient motion.
// Gestures: play("shrug") ... see `gestureNames`; pointAt(x, y) in stage coordinates (120 x 132 units); step(speed) while walking.
import QtQuick
import QtQuick.Shapes
import QtQuick.Effects

Item {
    id: root
    property string mood: "idle"
    property bool speaking: false
    property real lookX: 0            // -1..1 where the eyes point (the pointer, a window)
    property real lookY: 0
    property real lean: 0             // -1..1 while it moves sideways
    property real unit: 1             // size factor
    property bool active: true        // false while it is away: nothing runs
    readonly property bool alive: visible && active
    // the idle life (saccades, blinks, sway, breath, loops) stops when motion is off (Settings > "Animate things")
    readonly property bool lively: alive && Theme.motionScale > 0
    readonly property bool asleep: mood === "sleeping"

    width: 120 * unit
    height: 132 * unit

    // ------------------------------------------------------------------ the mood as numbers
    readonly property var look: ({
        idle: [0, 0], thinking: [-0.55, -0.7], listening: [0, 0], working: [0, 0.55], happy: [0, 0], confused: [0.5, -0.2], sleeping: [0, 0.4]
    })
    // the face: how open the eyes are, the lids (0 open .. 1 shut) of each eye and their slant (+ worried, - angry), ^ ^ eyes,
    // mouth curve (-1 sad .. 1 smile), mouth open, and a smirk (one corner higher)
    property real eyeOpen: ({ idle: 1.06, thinking: 0.95, listening: 1.15, working: 0.9, happy: 1.05, confused: 1, sleeping: 0.06 })[mood]
    property real lidL: ({ idle: 0, thinking: 0.12, listening: 0, working: 0.16, happy: 0, confused: 0.05, sleeping: 1 })[mood]
    property real lidR: ({ idle: 0, thinking: 0.12, listening: 0, working: 0.16, happy: 0, confused: 0.42, sleeping: 1 })[mood]
    property real lidTilt: ({ idle: 0, thinking: -5, listening: 0, working: -4, happy: 0, confused: 8, sleeping: 0 })[mood]
    property real smileEyes: mood === "happy" ? 1 : 0
    property real mouthCurve: ({ idle: 0.8, thinking: 0.25, listening: 0.45, working: 0.4, happy: 1, confused: -0.1, sleeping: 0.1 })[mood]
    property real mouthOpen: mood === "listening" ? 0.4 : 0
    property real smirk: mood === "idle" ? 0.18 : mood === "confused" ? 0.4 : 0
    property real cross: 0            // x-eyes (dizzy) 0..1
    // the light of the eyes and the antenna: by mood
    property color ember: ({ idle: Theme.accentSoft, thinking: Theme.warn, listening: Theme.blue, working: Theme.accentSoft, happy: Theme.good, confused: Theme.warn, sleeping: Theme.muted })[mood]
    property real emberGlow: ({ idle: 0.55, thinking: 0.9, listening: 0.9, working: 0.8, happy: 1, confused: 0.7, sleeping: 0.12 })[mood]
    property color tint: "transparent" // a color wash on the body (anger red, cold blue)
    property real tintAmount: 0
    // what the hands hold: "" | "cup" | "lens" | "book" | "mic"
    property string prop: ""
    // the color of the body (companion.json "color": ask the assistant to change it); the animations are not touched by it
    property color bodyColor: Theme.accent
    property color bodySoft: Theme.accentSoft
    Behavior on bodyColor { ColorAnimation { duration: 450 * Theme.motionScale } }
    Behavior on bodySoft { ColorAnimation { duration: 450 * Theme.motionScale } }
    // an avatar the assistant drew for itself (see the `avatar` tool) replaces the robot: avatarInfo is its manifest
    // ({files: {default, mood...}, hands, scale}), the pictures are in ~/.config/oxide/avatars
    property string avatar: ""
    property var avatarInfo: ({})
    readonly property bool wearing: avatar !== "" && !!avatarInfo && !!avatarInfo.files
    readonly property bool isPhoto: wearing && avatarInfo.kind === "photo"
    readonly property var avatarParts: wearing && avatarInfo.parts ? avatarInfo.parts : []
    // the mouth of an avatar opens and closes unevenly while it talks
    property real avTalk: 0
    SequentialAnimation on avTalk {
        running: root.speaking && root.wearing && Theme.motionScale > 0; loops: Animation.Infinite
        NumberAnimation { to: 1; duration: 140 * Theme.motionScale } NumberAnimation { to: 0.25; duration: 120 * Theme.motionScale } NumberAnimation { to: 0.8; duration: 100 * Theme.motionScale } NumberAnimation { to: 0.05; duration: 150 * Theme.motionScale }
    }
    onSpeakingChanged: if (!speaking) avTalk = 0
    readonly property real avatarScale: wearing && avatarInfo.scale ? avatarInfo.scale : 1
    readonly property string avatarFile: {
        if (!wearing) return "";
        const f = avatarInfo.files[mood] || avatarInfo.files["default"];
        return f ? "file://" + Theme.configDir + "/avatars/" + f : "";
    }
    Behavior on eyeOpen { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on lidL { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on lidR { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on lidTilt { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on smileEyes { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on mouthCurve { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    Behavior on mouthOpen { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on smirk { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    Behavior on cross { NumberAnimation { duration: Theme.fast } }
    Behavior on emberGlow { NumberAnimation { duration: Theme.normal } }
    Behavior on ember { ColorAnimation { duration: Theme.normal } }
    Behavior on tintAmount { NumberAnimation { duration: Theme.normal } }

    // where the eyes look: the mood's own direction plus the pointer, glances and what it points at
    property real gaze: 0
    property real faceDX: 0
    property real faceDY: 0
    property real sx: 0                // tiny quick eye movements (saccades): the eyes are never perfectly still
    property real sy: 0
    Behavior on sx { NumberAnimation { duration: 70 * Theme.motionScale } }
    Behavior on sy { NumberAnimation { duration: 70 * Theme.motionScale } }
    property real gx: 0
    property real gy: 0
    property real aimX: 0             // set while pointing
    property real aimY: 0
    property real aim: 0
    readonly property real eyeX: Math.max(-1, Math.min(1, look[mood][0] + lookX + gx + sx + gaze + aimX * aim))
    readonly property real eyeY: Math.max(-1, Math.min(1, look[mood][1] + lookY + gy + sy + aimY * aim))
    Behavior on gx { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    Behavior on gy { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    Behavior on aim { NumberAnimation { duration: Theme.fast } }

    // ------------------------------------------------------------------ the physics state (stage units: 120 x 132)
    // body: height above the floor and its speed, squash (+ stretched, - squashed), tilt in degrees, sideways sway
    property real by: 0
    property real bvy: 0
    property real sq: 0
    property real sqv: 0
    property real tilt: 0
    property real tiltv: 0
    property real bx: 0
    property real bvx: 0
    // the antenna is a spring of its own (it lags and overshoots)
    property real ant: 0
    property real antv: 0
    // the hands: absolute place (the body's middle is at 60, 80), turn, scale, finger (0..1), each with a speed
    property real lx: 14
    property real ly: 92
    property real lvx: 0
    property real lvy: 0
    property real lr: 0
    property real lrv: 0
    property real ls: 1
    property real lsv: 0
    property real lf: 0
    property real rx: 106
    property real ry: 92
    property real rvx: 0
    property real rvy: 0
    property real rr: 0
    property real rrv: 0
    property real rs: 1
    property real rsv: 0
    property real rf: 0
    // what they aim for, relative to the body's middle (the body's own movement carries them, so they trail behind it)
    property real tlx: -46
    property real tly: 12
    property real tlr: 0
    property real tls: 1
    property real tlf: 0
    property real trx: 46
    property real tryy: 12
    property real trr: 0
    property real trs: 1
    property real trf: 0
    property real ttilt: 0            // the lean it holds (while pointing, listening)
    property real tsq: 0              // the squash it holds (crouching)
    property real tbx: 0
    // springs: stiffness and damping per part (well damped: it has weight, it does not wobble like jelly)
    property real handK: 190
    property real handC: 16.5
    property bool moving: false
    // a hand held by the mouse: which ("l" / "r" / "") and where (stage units); the arm limits how far it comes
    property string grabSide: ""
    property real grabX: 0
    property real grabY: 0
    onGrabSideChanged: wake()
    // a hard knock (hitting the floor or a wall): a squash, flakes and a startled face
    function bumped(k) { sqv -= 2 * k; fx("flake", Math.round(2 + 4 * k), 60 + bx, 100); if (k > 0.5) { fx("bang", 1, 60, 10); } }

    // where the whole thing was last time (the character is dragged and walked around by the shell)
    property real lastSX: 0
    property real lastSY: 0
    property bool haveLast: false
    readonly property real cx: 60
    readonly property real cy: 80

    function spring(x, v, target, k, c, dt) {
        const a = k * (target - x) - c * v;
        const nv = v + a * dt;
        return [x + nv * dt, nv];
    }

    function step(dt) {
        dt = Math.min(dt, 0.033);
        let busy = false;
        // an outside move (dragging, walking) drags the hands and tips the body
        const p = root.mapToItem(null, 0, 0);
        let ex = 0, ey = 0;
        if (haveLast) { ex = (p.x - lastSX) / root.unit; ey = (p.y - lastSY) / root.unit; }
        lastSX = p.x; lastSY = p.y; haveLast = true;
        if (Math.abs(ex) + Math.abs(ey) > 0.01) {
            busy = true;
            // (at the board it moves with the pen all the time: calmly, and the hand on the pen stays where it is)
            const atPen = current === "draw";
            tiltv += ex * (atPen ? 2.5 : 16);
            antv += -ex * (atPen ? 4 : 8);
            if (!atPen) { lx -= ex * 0.5; ly -= ey * 0.5; rx -= ex * 0.5; ry -= ey * 0.5; lvx -= ex * 4; rvx -= ex * 4; }
        }
        // gravity and the floor
        if (by > 0 || bvy !== 0) {
            bvy -= 3300 * dt;
            by += bvy * dt;
            if (by <= 0) {
                if (bvy < -190) {
                    sqv -= Math.min(5, -bvy / 280);          // a short squash when it lands
                    flakes(Math.min(4, Math.round(-bvy / 340)), 0.9);
                    if (bvy < -420) { fx("puff", 1, cx + bx - 22, 122); fx("puff", 1, cx + bx + 22, 122); }
                    bvy = -bvy * 0.12;
                    by = 0.001;
                } else { bvy = 0; by = 0; }
            }
            busy = true;
        }
        // the eyes lead: they look where it leans and where the hands go, before the body gets there
        const gazeTarget = busyGesture && !pointing ? Math.max(-0.55, Math.min(0.55, ttilt * 0.05 + (trx + tlx) * 0.004)) : 0;
        gaze += (gazeTarget - gaze) * Math.min(1, dt * 9);
        // the face lags behind the shell a little (it is a screen on a body that moves): it slides against the acceleration
        const fdx = Math.max(-3, Math.min(3, -(bvx * 0.035 + tiltv * 0.018)));
        const fdy = Math.max(-3, Math.min(3, -bvy * 0.004 + sqv * 0.3));
        faceDX += (fdx - faceDX) * Math.min(1, dt * 14); faceDY += (fdy - faceDY) * Math.min(1, dt * 14);
        // stretched while it rises fast, squashed while it falls (the volume stays)
        const vstretch = Math.max(-0.07, Math.min(0.1, bvy * 0.00017));
        let r = spring(sq, sqv, tsq + vstretch, 300, 17, dt); sq = Math.max(-0.3, Math.min(0.3, r[0])); sqv = r[1];
        r = spring(tilt, tiltv, ttilt + lean * 4 + lookX * 2.6, 230, 16, dt); tilt = r[0]; tiltv = r[1];
        r = spring(bx, bvx, tbx + swayX, 170, 15, dt); bx = r[0]; bvx = r[1];
        r = spring(ant, antv, -tilt * 0.9, 300, 8, dt); ant = r[0]; antv = r[1];
        // the hands follow the body (with its hop and sway) plus their own aim
        const ox = cx + bx, oy = cy - by;
        const gl = grabSide === "l", gr = grabSide === "r";
        // a held hand follows the mouse on its arm (it cannot stretch far); the other hand dangles from the body
        const clampArm = (gx, gy, sxp) => { const dx = gx - sxp, dy = gy - (oy - 4), d = Math.hypot(dx, dy), L = 62; return d > L ? [sxp + dx / d * L, oy - 4 + dy / d * L] : [gx, gy]; };
        const gtl = gl ? clampArm(grabX, grabY, ox - 22) : [ox + tlx, oy + tly];
        r = spring(lx, lvx, gtl[0], gl ? 520 : handK, gl ? 30 : handC, dt); lx = r[0]; lvx = r[1];
        r = spring(ly, lvy, gtl[1], gl ? 520 : handK, gl ? 30 : handC, dt); ly = r[0]; lvy = r[1];
        r = spring(lr, lrv, tlr, 230, 15, dt); lr = r[0]; lrv = r[1];
        r = spring(ls, lsv, tls, 280, 16, dt); ls = r[0]; lsv = r[1];
        lf += (tlf - lf) * Math.min(1, dt * 14);
        const gtr = gr ? clampArm(grabX, grabY, ox + 22) : [ox + trx, oy + tryy];
        r = spring(rx, rvx, gtr[0], gr ? 520 : handK, gr ? 30 : handC, dt); rx = r[0]; rvx = r[1];
        r = spring(ry, rvy, gtr[1], gr ? 520 : handK, gr ? 30 : handC, dt); ry = r[0]; rvy = r[1];
        r = spring(rr, rrv, trr, 230, 15, dt); rr = r[0]; rrv = r[1];
        r = spring(rs, rsv, trs, 280, 16, dt); rs = r[0]; rsv = r[1];
        rf += (trf - rf) * Math.min(1, dt * 14);
        // is anything still moving?
        const e = Math.abs(bvy) + Math.abs(sqv) + Math.abs(tiltv) + Math.abs(bvx) + Math.abs(antv) + Math.abs(lvx) + Math.abs(lvy) + Math.abs(rvx) + Math.abs(rvy) + Math.abs(lrv) + Math.abs(rrv)
            + Math.abs(sq - tsq) * 20 + Math.abs(tilt - ttilt - lean * 4) + Math.abs(by) + Math.abs(lx - ox - tlx) + Math.abs(rx - ox - trx) + Math.abs(ly - oy - tly) + Math.abs(ry - oy - tryy);
        busy = busy || e > 0.6 || fxLive > 0 || grabSide !== "";
        // the particles
        let live = 0;
        for (let i = 0; i < parts.count; i++) {
            const q = parts.itemAt(i);
            if (!q || q.life <= 0) continue;
            q.life -= dt;
            q.vy += q.grav * dt;
            q.x += q.vx * dt; q.y += q.vy * dt;
            q.spin += q.vr * dt;
            if (q.life > 0) live++;
        }
        fxLive = live;
        moving = busy;
    }

    FrameAnimation {
        running: root.alive && (root.moving || root.fxLive > 0 || root.kick)
        onTriggered: root.step(frameTime)
    }
    // starts the simulation after something changed a target
    property bool kick: false
    function wake() { kick = true; kickOff.restart(); }
    Timer { id: kickOff; interval: 120; onTriggered: root.kick = false }
    onTsqChanged: wake()
    onTtiltChanged: wake()
    onTlxChanged: wake()
    onTlyChanged: wake()
    onTrxChanged: wake()
    onTryyChanged: wake()
    onTlrChanged: wake()
    onTrrChanged: wake()
    onTlsChanged: wake()
    onTrsChanged: wake()
    onTbxChanged: wake()
    onLeanChanged: wake()


    // ------------------------------------------------------------------ life: the small things that make it look alive
    // the eyes jump a little now and then (saccades), a blink is sometimes a double blink, a glance blinks, the weight shifts from
    // one side to the other, the antenna twitches, the hands drift with the breath, it leans toward the pointer, and it bobs to music
    property real swayX: 0
    Behavior on swayX { NumberAnimation { duration: 1700 * Theme.motionScale; easing.type: Easing.InOutSine } }
    onSwayXChanged: wake()
    Timer {
        interval: 700; running: root.lively && !root.asleep && !root.pointing; repeat: true
        onTriggered: {
            interval = 350 + Math.random() * 1500;
            if (root.busyGesture) return;
            root.sx = (Math.random() - 0.5) * 0.3; root.sy = (Math.random() - 0.5) * 0.18;
            // and sometimes it settles right back on the middle
            if (Math.random() < 0.3) { root.sx = 0; root.sy = 0; }
        }
    }
    Timer {
        interval: 4200; running: root.lively && !root.asleep && !root.busyGesture && root.mood === "idle" && !root.pointing; repeat: true
        onTriggered: { interval = 3800 + Math.random() * 5200; root.swayX = (Math.random() - 0.5) * 6; }
    }
    Timer {
        interval: 2600; running: root.lively && !root.asleep; repeat: true
        onTriggered: { interval = 1800 + Math.random() * 3400; root.antv += (Math.random() - 0.5) * 80; root.wake(); }
    }
    // the second blink of a double blink
    Timer { id: blink2; interval: 210; onTriggered: root.blinkNow() }
    // listens: the body bobs to the beat while something plays
    property bool music: false
    property bool beat: false
    Timer {
        interval: 480; running: root.lively && root.music && !root.asleep && !root.busyGesture && root.mood === "idle" && !root.pointing; repeat: true
        onTriggered: {
            root.beat = !root.beat;
            root.tiltv += (root.beat ? 1 : -1) * 36; root.sqv -= 0.8;
            root.lvy += root.beat ? -9 : 5; root.rvy += root.beat ? 5 : -9;
            if (Math.random() < 0.22) root.fx("note", 1, 84, 40);
            root.wake();
        }
    }
    // waking up from sleep: a stretch
    property string lastMood: "idle"
    // ------------------------------------------------------------------ small pieces of life
    property real blink: 0
    function blinkNow() { blinkAnim.restart(); }
    SequentialAnimation { id: blinkAnim
        NumberAnimation { target: root; property: "blink"; to: 1; duration: 70 * Theme.motionScale; easing.type: Easing.OutCubic }
        NumberAnimation { target: root; property: "blink"; to: 0; duration: 130 * Theme.motionScale; easing.type: Easing.OutCubic }
    }
    function hopNow() { jump(420); }
    function shake() { play("no"); }
    function jump(v) { bvy = v; by = Math.max(by, 0.01); sqv += 3; wake(); }
    // one step of a walk: a small hop, the hands swing the other way each time
    property int stride: 0
    function stepOnce(speed) {
        jump(150 + Math.min(160, speed * 0.2));
        stride = 1 - stride;
        if (!busyGesture) {
            if (stride === 0) { handL(-46, 4, 8); handR(46, 20, -8); } else { handL(-46, 20, -8); handR(46, 4, 8); }
        }
    }
    property real breath: 0
    SequentialAnimation { id: breathAnim
        NumberAnimation { target: root; property: "breath"; to: 1; duration: (root.asleep ? 1500 : 900) * Theme.motionScale; easing.type: Easing.InOutSine }
        NumberAnimation { target: root; property: "breath"; to: 0; duration: (root.asleep ? 1900 : 1100) * Theme.motionScale; easing.type: Easing.InOutSine }
    }
    Timer { interval: root.asleep ? 3400 : 3900; running: root.lively; repeat: true; onTriggered: { breathAnim.restart(); if (!root.asleep) { root.lvy += 6; root.rvy += 6; root.wake(); } } }
    Timer {
        interval: 2600 + Math.random() * 3200; running: root.lively && !root.asleep; repeat: true
        onTriggered: { root.blinkNow(); if (Math.random() < 0.2) blink2.restart(); interval = 2200 + Math.random() * 4200; }
    }
    // a look to the side now and then, and back
    Timer {
        id: glance
        interval: 5200; running: root.lively && root.mood === "idle" && !root.busyGesture; repeat: true
        onTriggered: {
            interval = 4500 + Math.random() * 6000;
            root.blinkNow();
            root.gx = (Math.random() - 0.5) * 1.3; root.gy = (Math.random() - 0.5) * 0.5;
            back.restart();
        }
    }
    Timer { id: back; interval: 1100; onTriggered: { root.gx = 0; root.gy = 0; } }
    // the status light flickers: a quick random flare, only while it is awake
    property real flare: 0
    SequentialAnimation { id: flareAnim
        NumberAnimation { target: root; property: "flare"; to: 1; duration: 90 * Theme.motionScale }
        NumberAnimation { target: root; property: "flare"; to: 0; duration: 380 * Theme.motionScale; easing.type: Easing.OutCubic }
    }
    Timer {
        interval: root.mood === "thinking" || root.mood === "working" ? 420 : 2800; running: root.lively && !root.asleep; repeat: true
        onTriggered: if (Math.random() < 0.7) flareAnim.restart()
    }

    // ------------------------------------------------------------------ the sequencer: a gesture is a list of timed poses
    // Every step only sets targets; the springs above do the moving, so every gesture has weight and settles by itself.
    property bool busyGesture: false
    property var queue: []
    property string current: ""
    Timer { id: seq; onTriggered: root.nextStep() }
    function nextStep() {
        if (queue.length === 0) { busyGesture = false; current = ""; restPose(); return; }
        const s = queue.shift();
        s.fn();
        // a big movement is often accompanied by a blink
        if (Math.random() < 0.14 && !asleep) blinkNow();
        wake();
        seq.interval = Math.max(1, queue.length > 0 ? queue[0].t - s.t : 260);
        seq.restart();
    }
    function run(steps, name) {
        // steps: [[ms, fn], ...] with ms measured from the start
        // no two performances are the same: the pace and the sizes vary a little, and each step lands a hair early or late
        const pace = 0.9 + Math.random() * 0.2;
        vary = 0.93 + Math.random() * 0.14;
        let last = 0;
        queue = steps.map(s => { const t = Math.max(last, Math.round(s[0] * pace + (s[0] > 0 ? (Math.random() - 0.5) * 36 : 0))); last = t; return { t: t, fn: s[1] }; });
        busyGesture = true;
        current = name || "";
        seq.stop();
        seq.interval = Math.max(1, queue[0].t);
        seq.restart();
    }
    // A hand does not go in a straight line: it swings in an arc (a push to the side of the way it goes) and a gesture is never
    // exactly the same twice (the sizes vary a little).
    property real vary: 1
    function handL(x, y, turn, sc, finger) {
        if (busyGesture && !pointing) { x *= vary; y *= vary; }
        const dx = x - tlx, dy = y - tly;
        if (Math.abs(dx) + Math.abs(dy) > 14 && busyGesture) { lvx += -dy * 1.7; lvy += dx * 1.7; }
        tlx = x; tly = y; tlr = turn || 0; tls = sc === undefined ? 1 : sc; tlf = finger || 0;
    }
    function handR(x, y, turn, sc, finger) {
        if (busyGesture && !pointing) { x *= vary; y *= vary; }
        const dx = x - trx, dy = y - tryy;
        if (Math.abs(dx) + Math.abs(dy) > 14 && busyGesture) { rvx += dy * 1.7; rvy += -dx * 1.7; }
        trx = x; tryy = y; trr = turn || 0; trs = sc === undefined ? 1 : sc; trf = finger || 0;
    }
    // the face goes back to what the mood says (gestures set the numbers by hand, which ends the bindings)
    function bindFace() {
        eyeOpen = Qt.binding(() => ({ idle: 1.06, thinking: 0.95, listening: 1.15, working: 0.9, happy: 1.05, confused: 1, sleeping: 0.06 })[root.mood]);
        lidL = Qt.binding(() => ({ idle: 0, thinking: 0.12, listening: 0, working: 0.16, happy: 0, confused: 0.05, sleeping: 1 })[root.mood]);
        lidR = Qt.binding(() => ({ idle: 0, thinking: 0.12, listening: 0, working: 0.16, happy: 0, confused: 0.42, sleeping: 1 })[root.mood]);
        lidTilt = Qt.binding(() => ({ idle: 0, thinking: -5, listening: 0, working: -4, happy: 0, confused: 8, sleeping: 0 })[root.mood]);
        smileEyes = Qt.binding(() => root.mood === "happy" ? 1 : 0);
        mouthCurve = Qt.binding(() => ({ idle: 0.8, thinking: 0.25, listening: 0.45, working: 0.4, happy: 1, confused: -0.1, sleeping: 0.1 })[root.mood]);
        mouthOpen = Qt.binding(() => root.mood === "listening" ? 0.4 : 0);
        smirk = Qt.binding(() => root.mood === "idle" ? 0.18 : root.mood === "confused" ? 0.4 : 0);
    }
    function restPose() {
        handL(-46, 12); handR(46, 12);
        ttilt = 0; tsq = 0; tbx = 0; aim = 0; prop = "";
        cross = 0; tintAmount = 0; turn = 0; flipAngle = 0;
        bindFace();
        applyMood();
    }
    // the ambient pose of a mood (what it does between gestures)
    function applyMood() {
        if (busyGesture) return;
        if (mood === "listening") { handR(40, -22, -25, 1.1); ttilt = 5; }
        else if (mood === "thinking") { handR(22, -4, -35, 1); handL(-46, 12); ttilt = -4; }
        else if (mood === "sleeping") { handL(-34, 30, 0, 0.9); handR(34, 30, 0, 0.9); tsq = -0.1; ttilt = -4; }
        else if (mood === "confused") { ttilt = 6; handR(48, -2, 20, 1); }
        else if (mood === "happy") { handL(-48, 4, -8, 1.04); handR(48, 4, 8, 1.04); }
        else if (mood === "working") { handL(-24, 34, 0, 1); handR(24, 34, 0, 1); tsq = -0.04; }
        else { handL(-46, 12); handR(46, 12); ttilt = 0; tsq = 0; }
    }
    // a gesture in the middle of a mood change ends there (its face and wash go back), except pointing, which stays
    function cancelGesture() {
        seq.stop(); queue = []; busyGesture = false; current = "";
        gx = 0; gy = 0;
        restPose();
    }
    onMoodChanged: {
        const wasAsleep = lastMood === "sleeping";
        lastMood = mood;
        // a trick is finished first: the mood changes all the time while the assistant answers, and that cut every trick short
        if (busyGesture && !pointing && mood === "sleeping") cancelGesture();
        applyMood(); wake();
        if (wasAsleep && mood !== "sleeping" && !pointing) Qt.callLater(() => root.play("stretch"));
    }
    // working: the hands tap on an invisible keyboard; thinking: a hand goes to the chin now and then
    property int tapSide: 0
    Timer {
        interval: 130; running: root.lively && root.mood === "working" && !root.busyGesture; repeat: true
        onTriggered: {
            root.tapSide = 1 - root.tapSide;
            if (root.tapSide === 0) { root.handL(-24, 40 + Math.random() * 4, 0, 1); root.handR(24, 32, 0, 1); } else { root.handR(24, 40 + Math.random() * 4, 0, 1); root.handL(-24, 32, 0, 1); }
            root.wake();
        }
    }
    Timer {
        interval: 2600; running: root.lively && root.mood === "thinking" && !root.busyGesture; repeat: true
        onTriggered: { root.handR(16 + Math.random() * 14, -14 - Math.random() * 10, -50 + Math.random() * 20, 1); root.gx = (Math.random() - 0.5); root.wake(); }
    }
    // the sleeper breathes out now and then
    Timer { interval: 2300; running: root.lively && root.asleep; repeat: true; onTriggered: root.fx("z", 1, 18, -8) }

    // ------------------------------------------------------------------ pointing: the hand turns toward (px, py), the body leans, the eyes follow
    property bool pointing: false
    function pointAt(px, py) {
        const dx = px - cx, dy = py - (cy - 10);
        const ang = Math.atan2(dy, dx);
        const dist = Math.hypot(dx, dy);
        const reach = Math.min(58, 38 + dist * 0.06);
        const right = dx >= 0;
        pointing = true;
        busyGesture = true;
        current = "point";
        queue = [];
        seq.stop();
        prop = "";
        const deg = ang * 180 / Math.PI;
        const hx = Math.cos(ang) * reach, hy = Math.sin(ang) * reach - 6;
        if (right) { handR(hx, hy, deg, 1.1, 1); handL(-46, 12); } else { handL(hx, hy, deg - 180, 1.1, 1); handR(46, 12); }
        ttilt = Math.max(-8, Math.min(8, dx / 34));
        aimX = Math.cos(ang); aimY = Math.sin(ang); aim = 1;
        jump(170);
        wake();
    }
    // drawing: a hand holds the pen (the pen itself is on the page) at (px, py) and stays with it; stopPoint() lowers it
    function drawAt(px, py) {
        const dx = px - cx, dy = py - cy, d = Math.hypot(dx, dy) || 1, k = Math.min(1, 125 / d), right = dx >= 0;
        if (!pointing || current !== "draw") { queue = []; seq.stop(); prop = ""; pointing = true; busyGesture = true; current = "draw"; }
        const hx = dx * k, hy = dy * k;
        if (right) { trx = hx; tryy = hy; trr = 20; trs = 1; trf = 0; rx += (cx + bx + hx - rx) * 0.8; ry += (cy - by + hy - ry) * 0.8; rvx = 0; rvy = 0; handL(-46, 12); }
        else { tlx = hx; tly = hy; tlr = 20; tls = 1; tlf = 0; lx += (cx + bx + hx - lx) * 0.8; ly += (cy - by + hy - ly) * 0.8; lvx = 0; lvy = 0; handR(46, 12); }
        ttilt = Math.max(-7, Math.min(7, dx / 14));
        aimX = dx / d; aimY = dy / d; aim = 1;
        wake();
    }
    // it starts pointing again somewhere else: the old aim is dropped without going back to the rest pose
    function cancelPointOnly() { pointing = false; aim = 0; }
    function stopPoint() {
        if (!pointing) return;
        pointing = false;
        aim = 0;
        busyGesture = false; current = "";
        restPose();
        wake();
    }

    // ------------------------------------------------------------------ particles: rust flakes, sparks, notes, puffs, drops
    property int fxLive: 0
    property int nextPart: 0
    // kinds: flake spark z note drop bang ask puff item
    function fx(kind, n, ox, oy) {
        for (let i = 0; i < n; i++) {
            const q = parts.itemAt(nextPart);
            nextPart = (nextPart + 1) % parts.count;
            if (!q) continue;
            q.kind = kind;
            q.x = ox + (Math.random() - 0.5) * 12; q.y = oy + (Math.random() - 0.5) * 8;
            const a = Math.random() * Math.PI * 2;
            switch (kind) {
            case "flake": q.vx = (Math.random() - 0.5) * 60; q.vy = -Math.random() * 50; q.grav = 240; q.life = 0.7 + Math.random() * 0.4; q.vr = (Math.random() - 0.5) * 500; break;
            case "spark": q.vx = Math.cos(a) * 60; q.vy = Math.sin(a) * 60 - 20; q.grav = 140; q.life = 0.5 + Math.random() * 0.3; q.vr = 300; break;
            case "z": q.vx = 12; q.vy = -16; q.grav = -4; q.life = 1.8; q.vr = 0; break;
            case "note": q.vx = (Math.random() - 0.5) * 24; q.vy = -30; q.grav = -4; q.life = 1.4; q.vr = (Math.random() - 0.5) * 50; break;
            case "drop": q.vx = 8; q.vy = 10; q.grav = 260; q.life = 0.7; q.vr = 0; break;
            case "puff": q.vx = 14 + Math.random() * 8; q.vy = -10 - Math.random() * 6; q.grav = -4; q.life = 1.1; q.vr = 0; break;
            case "heart": q.vx = (Math.random() - 0.5) * 30; q.vy = -34; q.grav = -6; q.life = 1.6; q.vr = (Math.random() - 0.5) * 40; break;
            case "item": q.vx = 20; q.vy = -50; q.grav = 520; q.life = 0.9; q.vr = 240; break;
            default: q.vx = 0; q.vy = -20; q.grav = 0; q.life = 1.1; q.vr = 0;
            }
            q.spin = 0;
        }
        fxLive = fxLive + n;
        wake();
    }
    function flakes(n, scaleX) { fx("flake", n, cx + bx, 124); }
    function burst(ox, oy, n) { fx("spark", n, ox, oy); }

    // ------------------------------------------------------------------ the gestures
    readonly property var gestureNames: [
        "wave", "nod", "no", "shrug", "facepalm", "clap", "slowclap", "thumbsup", "salute", "bow", "stretch", "yawn", "scratch", "look", "sideeye",
        "eyeroll", "sigh", "deadpan", "skeptic", "ahem", "knuckles", "sip", "micdrop", "crossed", "watch", "shush", "think", "read", "search",
        "type", "tada", "fistpump", "celebrate", "dance", "spin", "flip", "jump", "laugh", "sad", "angry", "dizzy", "shiver", "whistle",
        "nervous", "surprised", "tilt", "wink", "drumroll", "sneeze",
        "hiccup", "juggle", "balance", "stomp", "peek", "shy", "headbang", "pace", "sniff", "cheer", "peekaboo", "dust", "lookaround", "hum", "bounce", "heart"
    ]
    function play(name) {
        pointing = false; aim = 0;
        // a new gesture starts from a clean face (the last one may have been cut short)
        cross = 0; tintAmount = 0; turn = 0; flipAngle = 0; gx = 0; gy = 0; tbx = 0; prop = "";
        bindFace();
        // a big move starts with a small dip (anticipation)
        if (["jump", "spin", "flip", "celebrate", "dance", "tada", "fistpump", "cheer", "stomp", "bounce", "peekaboo", "micdrop"].indexOf(name) >= 0) sqv -= 1.8;
        const R = (x, y, t, s, f) => handR(x, y, t, s, f);
        const L = (x, y, t, s, f) => handL(x, y, t, s, f);
        const lids = (l, r, t) => { lidL = l; lidR = r; if (t !== undefined) lidTilt = t; };
        switch (name) {
        case "wave":
            run([[0, () => { R(54, -34, -20, 1.1); ttilt = 4; }],
                 [220, () => R(60, -42, 25)], [420, () => R(54, -32, -25)], [620, () => R(60, -42, 25)], [820, () => R(54, -32, -25)],
                 [1100, () => R(58, -40, 20)], [1400, () => {}]], name); break;
        case "nod":
            run([[0, () => { tsq = -0.1; ttilt = 3; }], [170, () => { tsq = 0.03; ttilt = 0; }], [340, () => { tsq = -0.1; }], [500, () => { tsq = 0; }], [720, () => {}]], name); break;
        case "no":
            run([[0, () => { ttilt = 8; R(44, -2, 10); }], [120, () => { ttilt = -8; }], [240, () => { ttilt = 7; }], [360, () => { ttilt = -6; }], [480, () => { ttilt = 0; }], [800, () => {}]], name); break;
        case "shrug":
            run([[0, () => { tsq = -0.08; R(56, -6, -40, 1.05); L(-56, -6, 40, 1.05); lids(0.3, 0.3, 0); mouthCurve = -0.3; ttilt = 4; }], [1100, () => {}]], name); break;
        case "facepalm":
            run([[0, () => { R(10, -26, -90, 1.1); ttilt = 7; tsq = -0.08; lids(0.9, 0.9, 0); }], [1300, () => {}]], name); break;
        case "clap":
            run([[0, () => { R(10, 4, 0, 1); L(-10, 4, 0, 1); }],
                 [160, () => { R(46, 4); L(-46, 4); }], [320, () => { R(7, 4, 0, 1.06); L(-7, 4, 0, 1.06); fx("spark", 2, 60, 84); }],
                 [460, () => { R(46, 4); L(-46, 4); }], [620, () => { R(7, 4, 0, 1.06); L(-7, 4, 0, 1.06); fx("spark", 2, 60, 84); }],
                 [760, () => { R(46, 4); L(-46, 4); }], [920, () => { R(7, 4, 0, 1.06); L(-7, 4, 0, 1.06); fx("spark", 3, 60, 84); }], [1300, () => {}]], name); break;
        case "slowclap":
            run([[0, () => { lids(0.38, 0.38, 0); mouthCurve = 0; smirk = 0.8; R(36, 6); L(-36, 6); }],
                 [500, () => { R(7, 6, 0, 1.05); L(-7, 6, 0, 1.05); }], [800, () => { R(36, 6); L(-36, 6); }],
                 [1500, () => { R(7, 6, 0, 1.05); L(-7, 6, 0, 1.05); }], [1800, () => { R(36, 6); L(-36, 6); }],
                 [2500, () => { R(7, 6, 0, 1.05); L(-7, 6, 0, 1.05); }], [2800, () => { R(36, 6); L(-36, 6); }], [3400, () => {}]], name); break;
        case "thumbsup":
            run([[0, () => { R(48, -10, -90, 1.12, 0.5); tsq = 0.04; smirk = 0.9; }], [1200, () => {}]], name); break;
        case "salute":
            run([[0, () => { R(26, -34, -80, 1.05); ttilt = 2; tsq = 0.05; }], [1100, () => {}]], name); break;
        case "bow":
            run([[0, () => { tsq = -0.26; ttilt = 12; R(30, 34, 20); L(-30, 34, -20); }], [800, () => { tsq = 0; ttilt = 0; }], [1100, () => {}]], name); break;
        case "stretch":
            run([[0, () => { tsq = -0.1; R(40, 18); L(-40, 18); }], [240, () => { tsq = 0.2; R(40, -54, -20, 1.08); L(-40, -54, 20, 1.08); lids(0.7, 0.7, 0); }],
                 [1000, () => { tsq = 0; }], [1300, () => {}]], name); break;
        case "yawn":
            run([[0, () => { tsq = 0.05; R(36, -8, -40); mouthOpen = 1; lids(0.8, 0.8, 0); }], [1300, () => { tsq = 0; }], [1600, () => {}]], name); break;
        case "scratch":
            run([[0, () => { R(26, -26, -50, 1); ttilt = -4; }], [170, () => R(32, -30, -30)], [340, () => R(26, -26, -55)], [510, () => R(32, -30, -30)], [680, () => R(26, -26, -55)], [950, () => {}]], name); break;
        case "look":
            run([[0, () => { gx = -1; gy = 0; ttilt = -3; }], [700, () => { gx = 1; ttilt = 3; }], [1400, () => { gx = 0.3; gy = -0.7; ttilt = 0; }], [2000, () => { gx = 0; gy = 0; }], [2200, () => {}]], name); break;
        case "sideeye":
            run([[0, () => { gx = 1; lids(0.4, 0.4, -4); smirk = 0.8; }], [1800, () => {}]], name); break;
        case "eyeroll":
            run([[0, () => { gx = 0; gy = -1; lids(0.2, 0.2, 0); }], [250, () => { gx = 1; gy = -0.7; }], [500, () => { gx = 0.6; gy = 0.1; }], [800, () => { gx = -0.6; gy = 0; lids(0.45, 0.45, 0); }], [1500, () => { gx = 0; gy = 0; }], [1700, () => {}]], name); break;
        case "sigh":
            run([[0, () => { tsq = 0.06; lids(0.2, 0.2, 0); }], [400, () => { tsq = -0.1; ttilt = -3; mouthOpen = 0.5; lids(0.6, 0.6, 0); fx("puff", 2, 74, 56); R(50, 24, 10, 0.97); L(-50, 24, -10, 0.97); }], [1500, () => {}]], name); break;
        case "deadpan":
            run([[0, () => { lids(0.5, 0.5, 0); mouthCurve = 0; smirk = 0; gx = 0; gy = 0; }], [1600, () => {}]], name); break;
        case "skeptic":
            run([[0, () => { lids(0, 0.62, 6); smirk = 1; gx = 0.6; gy = -0.1; ttilt = 4; R(46, 8, 6); }], [1700, () => {}]], name); break;
        case "ahem":
            run([[0, () => { R(14, -8, -70, 1.05); tsq = 0.04; }], [300, () => { tsq = -0.12; fx("puff", 1, 70, 54); }], [450, () => { tsq = 0.02; }], [600, () => { tsq = -0.12; fx("puff", 1, 70, 54); }], [1100, () => { tsq = 0; lids(0.3, 0.3, 0); }], [1500, () => {}]], name); break;
        case "knuckles":
            run([[0, () => { R(10, 12, 0, 1); L(-10, 12, 0, 1); lids(0.4, 0.4, -4); smirk = 1; }], [260, () => { R(7, 12, 0, 1.12); L(-7, 12, 0, 1.12); tsq = -0.05; }], [420, () => { R(14, 12, 0, 1); L(-14, 12, 0, 1); tsq = 0; }],
                 [650, () => { R(7, 12, 0, 1.12); L(-7, 12, 0, 1.12); tsq = -0.05; }], [820, () => { R(14, 12); L(-14, 12); tsq = 0; }], [1400, () => {}]], name); break;
        case "sip":
            run([[0, () => { prop = "cup"; R(18, 6, -20, 1); lids(0.25, 0.25, 0); }], [500, () => { R(16, -14, -50, 1); tsq = 0.03; }], [900, () => { fx("puff", 2, 76, 36); lids(0.7, 0.7, 0); }],
                 [1500, () => { R(18, 6, -20, 1); lids(0.25, 0.25, 0); }], [2000, () => { R(50, 24, 0, 1); }], [2300, () => {}]], name); break;
        case "micdrop":
            run([[0, () => { prop = "mic"; R(46, -20, -30, 1.05); lids(0.4, 0.4, -4); smirk = 1; }], [900, () => { R(52, -8, 0, 1.05); }],
                 [1200, () => { prop = ""; fx("item", 1, 108, 66); R(46, 12, 0, 1); tsq = 0.04; lids(0.5, 0.5, 0); }], [1700, () => { ttilt = 0; }], [2000, () => {}]], name); break;
        case "crossed":
            run([[0, () => { R(10, 18, -10, 1.04); L(-10, 20, 10, 1.04); lids(0.4, 0.4, -4); mouthCurve = 0; smirk = 0; tsq = -0.03; }], [500, () => { ttilt = 2; }], [900, () => { ttilt = -2; }], [1300, () => { ttilt = 2; }], [1700, () => { ttilt = 0; }], [2000, () => {}]], name); break;
        case "watch":
            run([[0, () => { L(-22, -2, -70, 1.05); gy = 0.6; ttilt = -3; }], [900, () => { gy = 0; lids(0.5, 0.5, 0); }], [1300, () => { tsq = -0.08; fx("puff", 1, 40, 56); }], [2000, () => {}]], name); break;
        case "shush":
            run([[0, () => { R(8, -10, -90, 1, 0.4); gx = 0; lids(0.3, 0.3, -4); }], [1300, () => {}]], name); break;
        case "think":
            run([[0, () => { R(22, 6, -60, 1); ttilt = -4; gx = -0.6; gy = -0.7; }], [900, () => R(20, 8, -40)], [1800, () => R(22, 6, -60)], [2600, () => { gx = 0; gy = 0; }], [2800, () => {}]], name); break;
        case "read":
            run([[0, () => { prop = "book"; R(18, 30, -20, 1); L(-18, 30, 20, 1); gy = 0.7; tsq = -0.05; }], [900, () => { gx = -0.6; }], [1500, () => { gx = 0.6; }], [2100, () => { gx = -0.6; }], [2800, () => { gx = 0; gy = 0; }], [3000, () => {}]], name); break;
        case "search":
            run([[0, () => { prop = "lens"; R(48, -2, -20, 1); gx = 1; lids(0.3, 0.3, 0); }], [500, () => { R(40, -14, 10, 1); gx = 0.4; }], [1000, () => { R(52, 0, -10, 1); gx = 1; }], [1500, () => { R(42, -10, 10, 1); }], [2000, () => { gx = 0; }], [2200, () => {}]], name); break;
        case "type":
            run([[0, () => { gy = 0.5; lids(0.35, 0.35, -6); L(-24, 34); R(24, 34); }], [100, () => { L(-24, 42); R(24, 32); }], [200, () => { L(-24, 32); R(24, 42); }], [300, () => { L(-24, 42); R(24, 32); }], [400, () => { L(-24, 32); R(24, 42); }],
                 [500, () => { L(-24, 42); R(24, 32); }], [600, () => { L(-24, 32); R(24, 42); }], [700, () => { L(-24, 42); R(24, 32); }], [800, () => { L(-24, 32); R(24, 42); }], [900, () => { L(-24, 42); R(24, 32); }], [1000, () => { L(-24, 32); R(24, 42); }],
                 [1200, () => { R(52, -20, -40, 1.05); L(-30, 30); tsq = 0.04; smirk = 1; }], [1700, () => {}]], name); break;
        case "tada":
            run([[0, () => { tsq = -0.14; R(40, 16); L(-40, 16); }], [200, () => { tsq = 0.06; jump(400); R(46, -40, -30, 1.1); L(-46, -40, 30, 1.1); burst(60, 40, 8); }], [1100, () => {}]], name); break;
        case "fistpump":
            run([[0, () => { tsq = -0.1; R(40, 12); }], [150, () => { tsq = 0.04; R(46, -36, -60, 1.1); smirk = 1; jump(200); }], [330, () => { R(44, -26, -50); }], [480, () => { R(46, -38, -60, 1.12); }], [1000, () => {}]], name); break;
        case "celebrate":
            run([[0, () => { tsq = -0.16; R(40, 14); L(-40, 14); }],
                 [180, () => { tsq = 0; jump(500); R(52, -52, -30, 1.1); L(-52, -52, 30, 1.1); burst(60, 30, 8); }],
                 [700, () => { burst(30, 40, 4); burst(90, 40, 4); }], [900, () => { jump(360); R(58, -30, -50); L(-58, -30, 50); burst(60, 20, 6); }], [1500, () => {}]], name); break;
        case "dance":
            run([[0, () => { ttilt = -7; R(44, -20, -20); L(-44, 22, 20); jump(230); }], [280, () => { ttilt = 7; R(44, 22, -20); L(-44, -20, 20); jump(230); }],
                 [560, () => { ttilt = -7; R(44, -20, -20); L(-44, 22, 20); jump(230); }], [840, () => { ttilt = 7; R(44, 22, -20); L(-44, -20, 20); jump(230); fx("note", 1, 80, 30); }],
                 [1120, () => { ttilt = -7; R(48, -44, -40, 1.08); L(-48, -44, 40, 1.08); jump(320); }], [1400, () => { ttilt = 7; R(44, 22); L(-44, -20); jump(230); }],
                 [1680, () => { ttilt = -7; R(44, -20); L(-44, 22); jump(230); fx("note", 1, 40, 30); }], [2000, () => {}]], name); break;
        case "spin":
            run([[0, () => { tsq = -0.12; R(40, 18, 0, 1); L(-40, 18); }], [150, () => { tsq = 0; jump(620); spinAnim.restart(); R(60, -10, -30, 1.08); L(-60, -10, 30, 1.08); }], [950, () => {}]], name); break;
        case "flip":
            run([[0, () => { tsq = -0.22; R(36, 18); L(-36, 18); }], [150, () => { tsq = 0.08; jump(900); flipAnim.restart(); R(34, -10, -60, 1); L(-34, -10, 60, 1); }], [1000, () => { tsq = 0; }], [1300, () => {}]], name); break;
        case "jump":
            run([[0, () => { tsq = -0.16; R(40, 14); L(-40, 14); }], [150, () => { tsq = 0; jump(520); R(48, -26, -30, 1.08); L(-48, -26, 30, 1.08); }], [900, () => {}]], name); break;
        case "laugh":
            run([[0, () => { mouthOpen = 1; smileEyes = 1; tsq = 0.06; }],
                 [120, () => { jump(170); tsq = -0.06; }], [320, () => { jump(180); tsq = 0.06; ttilt = 4; }], [520, () => { jump(180); tsq = -0.06; ttilt = -4; }],
                 [720, () => { jump(160); ttilt = 3; }], [1000, () => { ttilt = 0; tsq = 0; }], [1300, () => {}]], name); break;
        case "sad":
            run([[0, () => { tsq = -0.12; ttilt = -4; lids(0.45, 0.45, 14); mouthCurve = -0.8; R(36, 26, 20, 0.95); L(-36, 26, -20, 0.95); gy = 0.7; }],
                 [900, () => fx("puff", 1, 40, 56)], [2300, () => { tsq = 0; ttilt = 0; gy = 0; }], [2600, () => {}]], name); break;
        case "angry":
            run([[0, () => { tint = "#e0382a"; tintAmount = 0.45; lids(0.55, 0.55, -20); mouthCurve = -0.6; R(40, 10, 20, 1.08); L(-40, 10, -20, 1.08); tsq = -0.08; }],
                 [200, () => { ttilt = 3; }], [320, () => { ttilt = -3; }], [440, () => { ttilt = 3; fx("spark", 2, 60, 30); }], [560, () => { ttilt = -3; }],
                 [1500, () => { tintAmount = 0; ttilt = 0; tsq = 0; }], [1800, () => {}]], name); break;
        case "dizzy":
            run([[0, () => { cross = 1; ttilt = 8; R(44, 6); L(-44, 6); }], [250, () => { ttilt = -8; }], [500, () => { ttilt = 7; }], [750, () => { ttilt = -7; }], [1000, () => { ttilt = 5; fx("spark", 3, 60, 36); }],
                 [1250, () => { ttilt = -4; }], [1500, () => { ttilt = 0; cross = 0; }], [1800, () => {}]], name); break;
        case "shiver":
            run([[0, () => { tint = "#6fa8dc"; tintAmount = 0.3; tsq = -0.05; R(20, 24, 0, 0.95); L(-20, 24, 0, 0.95); }], [60, () => { ttilt = 3; }], [120, () => { ttilt = -3; }], [180, () => { ttilt = 3; }], [240, () => { ttilt = -3; }],
                 [300, () => { ttilt = 3; }], [360, () => { ttilt = -3; }], [420, () => { ttilt = 3; }], [480, () => { ttilt = -3; }], [540, () => { ttilt = 0; tintAmount = 0; tsq = 0; }], [800, () => {}]], name); break;
        case "whistle":
            run([[0, () => { mouthOpen = 0.3; ttilt = 3; R(40, 18); L(-40, 18); lids(0.3, 0.3, 0); }], [300, () => fx("note", 1, 84, 50)], [900, () => fx("note", 1, 84, 50)], [1500, () => fx("note", 1, 84, 50)], [2000, () => { ttilt = 0; }], [2200, () => {}]], name); break;
        case "nervous":
            run([[0, () => { R(22, 22, 0, 0.95); L(-22, 22, 0, 0.95); gx = -0.8; fx("drop", 1, 78, 40); lids(0, 0, 6); }], [500, () => { gx = 0.8; }], [1000, () => { gx = -0.8; fx("drop", 1, 80, 40); }], [1500, () => { gx = 0; }], [1700, () => {}]], name); break;
        case "surprised":
            run([[0, () => { jump(380); eyeOpen = 1.5; lids(0, 0, 0); mouthOpen = 1; R(50, -22, -30, 1.1); L(-50, -22, 30, 1.1); fx("bang", 1, 60, 10); }], [1100, () => {}]], name); break;
        case "tilt":
            run([[0, () => { ttilt = 9; mouthCurve = 0.1; smirk = 0.8; R(46, -4, 15); lids(0.12, 0.3, 6); }], [1100, () => { ttilt = 0; }], [1400, () => {}]], name); break;
        case "wink":
            run([[0, () => { winkAnim.restart(); R(50, -6, -10); tsq = 0.03; smirk = 1; }], [900, () => {}]], name); break;
        case "drumroll":
            run([[0, () => { R(26, 34, 0, 1); L(-26, 34, 0, 1); lids(0.3, 0.3, -4); }], [90, () => { R(26, 26); L(-26, 40); }], [180, () => { R(26, 40); L(-26, 26); }], [270, () => { R(26, 26); L(-26, 40); }], [360, () => { R(26, 40); L(-26, 26); }],
                 [450, () => { R(26, 26); L(-26, 40); }], [540, () => { R(26, 40); L(-26, 26); }], [630, () => { R(26, 26); L(-26, 40); }], [720, () => { R(26, 40); L(-26, 26); }],
                 [810, () => { R(50, -40, -30, 1.1); L(-50, -40, 30, 1.1); jump(330); burst(60, 40, 6); }], [1400, () => {}]], name); break;
        case "sneeze":
            run([[0, () => { tsq = 0.1; ttilt = -7; eyeOpen = 0.2; mouthOpen = 0.5; }], [340, () => { tsq = -0.22; ttilt = 9; mouthOpen = 1; fx("flake", 8, 60, 62); fx("drop", 2, 70, 62); jump(160); }],
                 [900, () => { ttilt = 0; tsq = 0; lids(0.3, 0.3, 0); }], [1700, () => {}]], name); break;
        case "hiccup":
            run([[0, () => { jump(170); eyeOpen = 1.35; mouthOpen = 0.5; fx("puff", 1, 74, 40); }], [380, () => { eyeOpen = 1.0; mouthOpen = 0; }],
                 [900, () => { jump(190); eyeOpen = 1.4; mouthOpen = 0.6; fx("puff", 1, 74, 40); ttilt = 3; }], [1280, () => { eyeOpen = 1.0; mouthOpen = 0; ttilt = 0; lids(0.3, 0.3, 0); }],
                 [1900, () => { jump(150); eyeOpen = 1.3; mouthOpen = 0.4; fx("puff", 1, 74, 40); }], [2300, () => { lids(0, 0, 0); }], [2700, () => {}]], name); break;
        case "juggle":
            run([[0, () => { R(34, 10); L(-34, 10); lids(0.15, 0.15, 0); }],
                 [200, () => { R(30, -34, -20); fx("item", 1, 82, 40); }], [520, () => { L(-30, -34, 20); fx("item", 1, 38, 40); R(34, 12); }],
                 [840, () => { R(30, -34, -20); L(-34, 12); fx("item", 1, 82, 40); }], [1160, () => { L(-30, -34, 20); R(34, 12); fx("item", 1, 38, 40); }],
                 [1480, () => { R(30, -34, -20); L(-34, 12); fx("item", 1, 82, 40); }], [1800, () => { L(-30, -34, 20); R(34, 12); fx("item", 1, 38, 40); }],
                 [2100, () => { tsq = -0.06; R(44, 6); L(-44, 6); mouthCurve = 1; }], [2600, () => {}]], name); break;
        case "balance":
            run([[0, () => { R(60, -10, -60, 1.05); L(-60, -10, 60, 1.05); ttilt = 5; gy = -0.6; lids(0, 0, 0); eyeOpen = 1.2; }],
                 [250, () => { ttilt = -10; }], [550, () => { ttilt = 11; }], [850, () => { ttilt = -8; }], [1150, () => { ttilt = 7; }], [1450, () => { ttilt = -4; }], [1750, () => { ttilt = 2; }],
                 [2100, () => { ttilt = 0; jump(160); fx("drop", 1, 78, 36); mouthCurve = 0.9; gy = 0; }], [2700, () => {}]], name); break;
        case "stomp":
            run([[0, () => { tsq = -0.2; lids(0.4, 0.4, -10); mouthCurve = -0.6; R(40, 20); L(-40, 20); }],
                 [200, () => { tsq = 0.06; jump(260); }], [560, () => { tsq = -0.1; flakes(6, 1); ttilt = 4; }], [760, () => { ttilt = -4; }], [900, () => { ttilt = 0; tsq = 0; }],
                 [1100, () => { tsq = -0.2; }], [1250, () => { jump(250); }], [1620, () => { flakes(8, 1); ttilt = 3; }], [2100, () => {}]], name); break;
        case "peek":
            run([[0, () => { tbx = -34; ttilt = -9; gx = 1; R(44, 8, 10); }], [800, () => { tbx = -30; ttilt = -11; }],
                 [1400, () => { gx = 0.1; blinkNow(); }], [2000, () => { tbx = 0; ttilt = 0; gx = 0; }], [2500, () => {}]], name); break;
        case "shy":
            run([[0, () => { R(16, -30, -90, 1.08); L(-16, -30, 90, 1.08); lids(0.5, 0.5, 0); smileEyes = 1; ttilt = 6; tint = "#ff6f91"; tintAmount = 0.22; gx = -0.5; }],
                 [1500, () => { R(30, -22, -50); L(-30, -22, 50); ttilt = 3; }], [2300, () => {}]], name); break;
        case "headbang":
            run([[0, () => { R(46, -26, -30, 1.05); L(-46, -26, 30, 1.05); lids(0.3, 0.3, -6); smileEyes = 1; }],
                 [0, () => {}], [260, () => { tsq = -0.14; ttilt = 8; R(46, -10, -30); L(-46, -40, 30); }], [520, () => { tsq = 0.04; ttilt = -8; R(46, -40, -30); L(-46, -10, 30); fx("note", 1, 84, 36); }],
                 [780, () => { tsq = -0.14; ttilt = 8; R(46, -10, -30); L(-46, -40, 30); }], [1040, () => { tsq = 0.04; ttilt = -8; R(46, -40, -30); L(-46, -10, 30); fx("note", 1, 36, 36); }],
                 [1300, () => { tsq = -0.14; ttilt = 8; R(46, -10, -30); L(-46, -40, 30); }], [1560, () => { tsq = 0.04; ttilt = -8; R(46, -40, -30); L(-46, -10, 30); fx("note", 1, 84, 36); }],
                 [1820, () => { tsq = -0.14; ttilt = 8; }], [2080, () => { tsq = 0; ttilt = 0; }], [2500, () => {}]], name); break;
        case "pace":
            run([[0, () => { R(30, 16, 0, 0.95); L(-30, 16, 0, 0.95); lids(0.2, 0.2, 0); ttilt = -3; }],
                 [100, () => { tbx = -26; jump(120); }], [500, () => { jump(120); }], [900, () => { tbx = 26; ttilt = 3; jump(120); }], [1500, () => { jump(120); }],
                 [1900, () => { tbx = -20; ttilt = -3; jump(120); }], [2400, () => { tbx = 0; ttilt = 0; gx = 0.4; }], [2800, () => { gx = 0; }], [3200, () => {}]], name); break;
        case "sniff":
            run([[0, () => { gy = 0.8; tsq = -0.05; lids(0.2, 0.2, 0); }], [300, () => { tsq = 0.02; fx("puff", 1, 40, 60); }], [600, () => { tsq = -0.05; gx = 0.5; }],
                 [900, () => { tsq = 0.02; fx("puff", 1, 40, 60); }], [1200, () => { gx = -0.5; tsq = -0.05; }], [1500, () => { tsq = 0.02; }], [1800, () => { gy = 0; gx = 0; tsq = 0; eyeOpen = 1.3; }], [2200, () => {}]], name); break;
        case "cheer":
            run([[0, () => { tsq = -0.16; R(40, 14); L(-40, 14); }],
                 [150, () => { tsq = 0; jump(460); R(52, -56, -20, 1.1); L(-52, -30, 20, 1.1); mouthOpen = 0.8; smileEyes = 1; burst(60, 30, 6); }],
                 [700, () => { tsq = -0.1; R(40, 14); L(-40, 14); }], [850, () => { jump(440); R(52, -30, -20, 1.1); L(-52, -56, 20, 1.1); burst(60, 30, 6); }],
                 [1400, () => { tsq = -0.1; }], [1550, () => { jump(500); R(54, -58, -30, 1.12); L(-54, -58, 30, 1.12); burst(40, 30, 5); burst(80, 30, 5); }], [2300, () => {}]], name); break;
        case "peekaboo":
            run([[0, () => { tsq = -0.3; lids(1, 1, 0); R(20, 20); L(-20, 20); }], [900, () => { tsq = -0.24; }],
                 [1300, () => { tsq = 0; jump(480); lids(0, 0, 0); eyeOpen = 1.45; mouthOpen = 1; R(52, -44, -30, 1.12); L(-52, -44, 30, 1.12); fx("bang", 1, 60, 10); burst(60, 40, 6); }], [2100, () => {}]], name); break;
        case "dust":
            run([[0, () => { R(14, -6, -30); L(-30, 10); lids(0.2, 0.2, 0); }], [260, () => { R(14, 18, -30); }], [520, () => { R(14, -6, -30); fx("flake", 2, 60, 60); }], [780, () => { R(14, 18, -30); }],
                 [1040, () => { L(-14, -6, 30); R(30, 10); }], [1300, () => { L(-14, 18, 30); }], [1560, () => { L(-14, -6, 30); fx("flake", 2, 60, 60); }],
                 [1900, () => { tsq = -0.06; mouthCurve = 0.9; R(44, 6); L(-44, 6); }], [2400, () => {}]], name); break;
        case "lookaround":
            run([[0, () => { gx = -1; ttilt = -4; }], [500, () => { blinkNow(); }], [800, () => { gx = 1; ttilt = 4; }], [1400, () => { gx = 0.4; gy = -0.7; ttilt = 0; }],
                 [2000, () => { gy = 0.6; gx = -0.3; }], [2600, () => { gx = 0; gy = 0; eyeOpen = 1.2; }], [3000, () => {}]], name); break;
        case "hum":
            run([[0, () => { mouthOpen = 0.25; mouthCurve = 0.9; smileEyes = 1; ttilt = 5; R(44, 4, 10); L(-44, 4, -10); }],
                 [200, () => fx("note", 1, 84, 50)], [700, () => { ttilt = -5; }], [900, () => fx("note", 1, 40, 50)], [1400, () => { ttilt = 5; }],
                 [1600, () => fx("note", 1, 84, 50)], [2100, () => { ttilt = -5; }], [2300, () => fx("note", 1, 40, 50)], [2800, () => { ttilt = 0; }], [3200, () => {}]], name); break;
        case "bounce":
            run([[0, () => { smileEyes = 1; R(44, 2); L(-44, 2); }], [0, () => jump(260)], [520, () => { jump(280); R(46, -10, -10); L(-46, -10, 10); }],
                 [1040, () => jump(300)], [1560, () => { jump(330); R(50, -24, -20, 1.06); L(-50, -24, 20, 1.06); }], [2200, () => {}]], name); break;
        case "heart":
            run([[0, () => { smileEyes = 1; mouthCurve = 1; tint = "#ff6f91"; tintAmount = 0.16; R(38, -34, -35, 1.08); L(-38, -34, 35, 1.08); ttilt = 4; }],
                 [250, () => { fx("heart", 1, 60, 8); jump(140); }], [700, () => fx("heart", 1, 48, 8)], [1100, () => { fx("heart", 1, 72, 8); jump(120); }], [1700, () => {}]], name); break;
        default: restPose();
        }
    }
    // spin and flip: the whole body turns once (a number that runs 0 to 360)
    property real turn: 0
    NumberAnimation { id: spinAnim; target: root; property: "turn"; from: 0; to: 360; duration: 400 * Theme.motionScale; easing.type: Easing.InOutCubic; onFinished: root.turn = 0 }
    property real flipAngle: 0
    NumberAnimation { id: flipAnim; target: root; property: "flipAngle"; from: 0; to: -360; duration: 540 * Theme.motionScale; easing.type: Easing.InOutCubic; onFinished: root.flipAngle = 0 }
    // the whole body turns by some degrees, stays like that for a while, and comes back (lying down, a handstand, a lean to the side)
    property real rotTo: 0
    property int rotMs: 500
    property int rotHold: 0
    SequentialAnimation { id: rotSeq
        NumberAnimation { target: root; property: "flipAngle"; to: root.rotTo; duration: root.rotMs * Theme.motionScale; easing.type: Easing.InOutCubic }
        PauseAnimation { duration: root.rotHold }
        NumberAnimation { target: root; property: "flipAngle"; to: 0; duration: root.rotMs * Theme.motionScale; easing.type: Easing.InOutCubic }
    }
    // ------------------------------------------------------------------ free moves: what the assistant puts together (a double backflip, three spins, a hop hop hop)
    // m: {do: flip|spin|jump|hop|rotate|shake|pose, ...}; it returns how many ms the move takes
    function stunt(m) {
        const n = v => (typeof v === "number" && isFinite(v) ? v : 0);
        const turns = Math.max(0.25, Math.min(6, n(m.turns) || 1));
        const R = (x, y, t, s) => handR(x, y, t, s), L = (x, y, t, s) => handL(x, y, t, s);
        pointing = false; aim = 0; rotSeq.stop(); flipAnim.stop(); spinAnim.stop();
        switch (m.do) {
        case "flip": case "spin": {
            // the longer the turn, the longer the air: a body in the air for `air` seconds needs a push of 1650 x air
            const spin = m.do === "spin", air = Math.min(0.95, 0.52 + (spin ? 0.08 : 0.13) * (turns - 1)), v = 1650 * air;
            const sign = m.dir === "front" || m.dir === "right" ? 1 : -1;
            run([[0, () => { tsq = -0.22; R(36, 18); L(-36, 18); }],
                 [150, () => { tsq = 0.08; jump(v); if (spin) { spinAnim.to = 360 * turns * (sign > 0 ? 1 : -1); spinAnim.duration = air * 800 * Theme.motionScale; spinAnim.restart(); } else { flipAnim.to = sign * 360 * turns; flipAnim.duration = air * 920 * Theme.motionScale; flipAnim.restart(); } R(34, -10, -60, 1); L(-34, -10, 60, 1); }],
                 [150 + air * 1000, () => { tsq = 0; }], [150 + air * 1000 + 350, () => {}]], "stunt");
            return 150 + air * 1000 + 450;
        }
        case "jump": case "hop": {
            const high = typeof m.height === "number" ? m.height : ({ low: 350, high: 900, huge: 1500 })[m.height] || 560, count = m.do === "hop" ? Math.max(1, Math.min(12, Math.round(n(m.times) || 3))) : 1, gap = 2 * Math.min(2000, high) / 3300 * 1000 + 160;
            const steps = [[0, () => { tsq = -0.16; R(40, 14); L(-40, 14); }]];
            for (let i = 0; i < count; i++) steps.push([150 + i * gap, () => { tsq = 0; jump(Math.min(2000, high)); R(48, -26, -30, 1.08); L(-48, -26, 30, 1.08); }]);
            steps.push([150 + count * gap + 250, () => {}]);
            run(steps, "stunt");
            return 150 + count * gap + 350;
        }
        case "rotate": {
            const deg = Math.max(-360, Math.min(360, n(m.deg))), ms = Math.max(150, Math.min(1500, n(m.ms) || 500)), hold = Math.max(0, Math.min(6000, n(m.hold)));
            rotTo = deg; rotMs = ms; rotHold = hold; rotSeq.restart();
            run([[0, () => { R(40, -10, -30); L(-40, -10, 30); }], [2 * ms + hold + 200, () => {}]], "stunt");
            return 2 * ms + hold + 300;
        }
        case "shake": {
            const amp = Math.max(2, Math.min(20, n(m.amount) || 8)), count = Math.max(2, Math.min(24, Math.round(n(m.times) || 8)));
            const steps = [];
            for (let i = 0; i < count; i++) steps.push([i * 110, () => { ttilt = (i % 2 ? -1 : 1) * amp; R(44, 2 * (i % 2 ? 1 : -1)); L(-44, 2 * (i % 2 ? -1 : 1)); }]);
            steps.push([count * 110 + 150, () => {}]);
            run(steps, "stunt");
            return count * 110 + 250;
        }
        case "pose": {
            // the hands (and the lean) where it says; held for `ms`
            const p = (h, f) => { if (h && h.length >= 2) f(Math.max(-90, Math.min(90, n(h[0]))), Math.max(-70, Math.min(70, n(h[1]))), n(h[2]), 1); };
            const ms = Math.max(200, Math.min(8000, n(m.ms) || 1500));
            run([[0, () => { p(m.right, R); p(m.left, L); if (typeof m.lean === "number") ttilt = Math.max(-40, Math.min(40, m.lean)); }], [ms, () => {}]], "stunt");
            return ms + 100;
        }
        }
        return 200;
    }
    property real wink: 0
    SequentialAnimation { id: winkAnim
        NumberAnimation { target: root; property: "wink"; to: 1; duration: 110 * Theme.motionScale }
        PauseAnimation { duration: 450 * Theme.motionScale }
        NumberAnimation { target: root; property: "wink"; to: 0; duration: 160 * Theme.motionScale }
    }
    // little things when it is idle for long: a random gesture now and then (a fidget)
    Timer {
        id: fidget
        interval: 14000; running: root.lively && root.mood === "idle" && !root.busyGesture; repeat: true
        onTriggered: {
            interval = 11000 + Math.random() * 16000;
            const g = ["look", "stretch", "scratch", "whistle", "tilt", "yawn", "nod", "sideeye", "eyeroll", "sigh", "knuckles", "watch", "crossed", "think", "sip", "deadpan",
                       "hiccup", "juggle", "balance", "peek", "sniff", "dust", "lookaround", "hum", "bounce", "pace", "shy"];
            // what suits the time of day: late, it yawns; in the morning, coffee
            const h = new Date().getHours();
            if (h < 5 || h >= 23) g.push("yawn", "yawn", "sigh", "stretch");
            else if (h >= 6 && h < 10) g.push("sip", "sip", "stretch");
            else if (h >= 12 && h < 14) g.push("sip", "watch");
            root.play(g[Math.floor(Math.random() * g.length)]);
        }
    }
    onAliveChanged: if (alive) { haveLast = false; wake(); }
    Component.onCompleted: restPose()
    function hello() { play("wave"); }

    // one moving part of an avatar
    Component {
        id: partDelegate
        Image {
            id: pi
            required property var modelData
            readonly property string role: modelData.role || ""
            readonly property var lp: modelData.loop
            readonly property real k: avatarBox.k
            readonly property real pvx: (modelData.pivot ? modelData.pivot[0] : 64) * k
            readonly property real pvy: (modelData.pivot ? modelData.pivot[1] : 64) * k
            property real loopV: 0
            SequentialAnimation on loopV {
                running: !!pi.lp && root.lively && !root.asleep
                loops: Animation.Infinite
                NumberAnimation { to: pi.lp ? pi.lp.to : 0; duration: (pi.lp ? pi.lp.ms : 700) * Theme.motionScale; easing.type: Easing.InOutSine }
                NumberAnimation { to: pi.lp ? pi.lp.from : 0; duration: (pi.lp ? pi.lp.ms : 700) * Theme.motionScale; easing.type: Easing.InOutSine }
            }
            readonly property string lprop: lp ? lp.prop : ""
            // what the role asks of it (read from the body's own state, so every gesture moves it)
            readonly property real rRot: role === "armL" ? root.lr * 0.7 : role === "armR" ? root.rr * 0.7 : role === "head" ? root.tilt * 0.5 : (role === "tail" || role === "ear" || role === "antenna") ? root.ant * 1.4 : 0
            readonly property real rX: role === "armL" ? (root.lx - 14) * 0.8 : role === "armR" ? (root.rx - 106) * 0.8 : role === "eyes" ? root.eyeX * 3 : role === "head" ? root.faceDX * 1.2 : 0
            readonly property real rY: role === "armL" ? (root.ly - 92) * 0.8 : role === "armR" ? (root.ry - 92) * 0.8 : role === "eyes" ? root.eyeY * 2 : role === "head" ? root.faceDY * 1.2 : 0
            readonly property real rSX: role === "armL" ? root.ls : role === "armR" ? root.rs : 1
            readonly property real rSY: role === "eyes" ? Math.max(0.06, (1 - root.blink) * Math.min(1.2, root.eyeOpen) * (1 - 0.25 * (root.lidL + root.lidR))) : role === "mouth" ? 1 + 0.35 * root.avTalk + 0.5 * root.mouthOpen : role === "armL" ? root.ls : role === "armR" ? root.rs : 1
            width: avatarBox.width; height: avatarBox.height
            source: "file://" + Theme.configDir + "/avatars/" + modelData.file
            sourceSize: Qt.size(Math.round(width * 2), Math.round(height * 2))
            fillMode: Image.PreserveAspectFit
            smooth: true; mipmap: true; cache: false; asynchronous: true
            transform: [
                Scale { origin.x: pi.pvx; origin.y: pi.pvy; xScale: pi.rSX * (pi.lprop === "scale" ? 1 + pi.loopV / 100 : 1); yScale: pi.rSY * (pi.lprop === "scale" ? 1 + pi.loopV / 100 : 1) },
                Rotation { origin.x: pi.pvx; origin.y: pi.pvy; angle: pi.rRot + (pi.lprop === "rotation" ? pi.loopV : 0) },
                Translate { x: (pi.rX + (pi.lprop === "x" ? pi.loopV : 0)) * pi.k / 1; y: (pi.rY + (pi.lprop === "y" ? pi.loopV : 0)) * pi.k / 1 }
            ]
        }
    }

    // ------------------------------------------------------------------ drawing
    readonly property color visorColor: Qt.darker(Theme.bg, 1.35)
    Item {
        id: stage
        width: 120; height: 132
        scale: root.unit
        transformOrigin: Item.TopLeft

        // the floor shadow (smaller and fainter the higher it hops)
        Rectangle {
            x: 60 + root.bx - width / 2; y: 123
            width: 52 * Math.max(0.35, 1 - root.by / 160); height: 8 * Math.max(0.35, 1 - root.by / 160); radius: height / 2
            color: "#000000"; opacity: 0.25 * Math.max(0.2, 1 - root.by / 140)
        }

        // the left hand (the logo's pale tile)
        Item {
            id: leftHand
            visible: !root.wearing || !!(root.avatarInfo && root.avatarInfo.hands)
            x: root.lx - 13; y: root.ly - 13; width: 26; height: 26
            rotation: root.lr
            scale: root.ls
            Rectangle { anchors.fill: parent; radius: 5; color: root.bodySoft; opacity: 0.7; border.width: 1; border.color: Qt.darker(root.bodySoft, 1.6) }
            Rectangle { x: 3; y: 3; width: parent.width - 10; height: 3; radius: 1.5; color: "#ffffff"; opacity: 0.2 }
            Rectangle { x: parent.width - 3; y: parent.height / 2 - 3; width: 14 * root.lf; height: 6; radius: 3; color: root.bodySoft; opacity: 0.7 * root.lf }
            // a book
            Rectangle { visible: root.prop === "book"; x: -4; y: -14; width: 30; height: 22; radius: 2; color: Qt.darker(Theme.blue, 1.6); border.width: 1; border.color: Qt.lighter(Theme.blue, 1.2)
                Rectangle { x: 14; y: 2; width: 1.5; height: 18; color: Qt.lighter(Theme.blue, 1.3); opacity: 0.6 } }
        }

        // the body: the logo's tall tile
        Item {
            id: bodyItem
            width: 58; height: 86
            x: root.cx - width / 2 + root.bx
            y: 124 - height - root.by
            // squash and stretch keep the volume; the turn and flip are whole-body moves
            transform: [
                Scale { origin.x: 29; origin.y: 86; xScale: (1 - root.sq * 0.6) * Math.max(0.08, Math.abs(Math.cos(root.turn * Math.PI / 180))); yScale: (1 + root.sq) * (1 + 0.01 * root.breath) },
                Rotation { origin.x: 29; origin.y: 86; angle: root.tilt + root.flipAngle }
            ]

            // the antenna with its status light
            Item {
                id: antenna
                visible: !root.wearing
                x: 29; y: 1; width: 0; height: 0
                rotation: root.ant
                Rectangle { x: -1.1; y: -12; width: 2.2; height: 13; radius: 1.1; color: Theme.muted; opacity: 0.85 }
                Item {
                    x: 0; y: -14
                    Rectangle { x: -9; y: -9; width: 18; height: 18; radius: 9; color: root.ember; opacity: (0.14 + 0.2 * root.flare) * root.emberGlow }
                    Rectangle { x: -3.2; y: -3.2; width: 6.4; height: 6.4; radius: 3.2; color: root.ember; opacity: 0.55 + 0.45 * root.emberGlow }
                    Rectangle { x: -1.4; y: -1.4; width: 2.8; height: 2.8; radius: 1.4; color: "#fff6e8"; opacity: 0.8 * root.emberGlow }
                }
            }

            // the avatar: a picture that gets all the body's movement (it stands on the floor, its middle at the body's middle), made of
            // a main picture and moving parts (drawn on their own): a part with a role follows the body's own animation (the hands swing
            // and wave, the eyes look and blink, the mouth opens while it talks ...) and a part with a loop moves by itself (a tail)
            Item {
                id: avatarBox
                visible: root.wearing
                width: 120 * root.avatarScale; height: width
                x: 29 - width / 2; y: 86 - height
                transformOrigin: Item.Bottom
                scale: 1 + 0.01 * root.breath
                readonly property real k: width / 128
                Repeater { model: root.avatarParts.filter(p => p.behind); delegate: partDelegate }
                // an avatar made from a photo: masked to its shape, breathing and swaying, blinking and talking with the body's own state
                Item {
                    id: photoBox
                    visible: root.isPhoto
                    anchors.fill: parent
                    readonly property string shape: (root.avatarInfo && root.avatarInfo.shape) || "circle"
                    readonly property string anim: (root.avatarInfo && root.avatarInfo.anim) || "alive"
                    readonly property bool moves: anim !== "none"
                    readonly property bool lively: anim === "alive"
                    readonly property var er: (root.avatarInfo && root.avatarInfo.eyes) || [0.2, 0.32, 0.6, 0.12]
                    readonly property var mr: (root.avatarInfo && root.avatarInfo.mouth) || [0.33, 0.6, 0.34, 0.13]
                    property real sway: 0
                    property real bob: 0
                    SequentialAnimation on sway {
                        running: photoBox.visible && photoBox.moves && root.lively && !root.asleep; loops: Animation.Infinite
                        NumberAnimation { to: 1.6; duration: 3200 * Theme.motionScale; easing.type: Easing.InOutSine }
                        NumberAnimation { to: -1.6; duration: 3200 * Theme.motionScale; easing.type: Easing.InOutSine }
                    }
                    SequentialAnimation on bob {
                        running: photoBox.visible && photoBox.moves && root.lively && !root.asleep; loops: Animation.Infinite
                        NumberAnimation { to: 1.6; duration: 2300 * Theme.motionScale; easing.type: Easing.InOutSine }
                        NumberAnimation { to: -0.8; duration: 2500 * Theme.motionScale; easing.type: Easing.InOutSine }
                    }
                    Item {
                        id: pic
                        width: parent.width; height: parent.height
                        transformOrigin: Item.Bottom
                        rotation: photoBox.sway
                        y: photoBox.bob
                        layer.enabled: true
                        layer.effect: MultiEffect { maskEnabled: photoBox.shape !== "square"; maskSource: maskItem; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                        Image {
                            id: photo
                            anchors.fill: parent
                            fillMode: Image.PreserveAspectCrop
                            source: root.isPhoto ? root.avatarFile : ""
                            sourceSize: Qt.size(640, 640)
                            smooth: true; mipmap: true; cache: false; asynchronous: true
                        }
                        // the eyes close (a blink, or asleep): skin from just above them is drawn over them
                        ShaderEffectSource {
                            sourceItem: photo
                            sourceRect: Qt.rect(photoBox.er[0] * photo.width, Math.max(0, (photoBox.er[1] - photoBox.er[3] * 1.15) * photo.height), photoBox.er[2] * photo.width, photoBox.er[3] * photo.height)
                            x: photoBox.er[0] * photo.width; y: photoBox.er[1] * photo.height; width: photoBox.er[2] * photo.width; height: photoBox.er[3] * photo.height
                            opacity: photoBox.lively ? Math.max(root.blink, (root.lidL + root.lidR) / 2 > 0.7 ? 1 : 0) : 0
                            visible: opacity > 0.01
                            live: true
                        }
                        // the mouth: its strip stretches down while it talks
                        ShaderEffectSource {
                            sourceItem: photo
                            sourceRect: Qt.rect(photoBox.mr[0] * photo.width, photoBox.mr[1] * photo.height, photoBox.mr[2] * photo.width, photoBox.mr[3] * photo.height)
                            x: photoBox.mr[0] * photo.width; y: photoBox.mr[1] * photo.height; width: photoBox.mr[2] * photo.width
                            height: photoBox.mr[3] * photo.height * (1 + 0.55 * (root.avTalk + root.mouthOpen * 0.5))
                            opacity: photoBox.lively && (root.speaking || root.mouthOpen > 0.05) ? 1 : 0
                            visible: opacity > 0.01
                            live: true
                        }
                    }
                    Rectangle {
                        id: maskItem
                        anchors.fill: parent
                        visible: false
                        layer.enabled: true
                        radius: photoBox.shape === "circle" ? width / 2 : photoBox.shape === "rounded" ? width * 0.18 : 0
                    }
                }
                Image {
                    anchors.fill: parent
                    visible: source != "" && !root.isPhoto
                    source: root.avatarFile
                    sourceSize: Qt.size(Math.round(width * 2), Math.round(height * 2))
                    fillMode: Image.PreserveAspectFit
                    smooth: true; mipmap: true; cache: false; asynchronous: true
                }
                Repeater { model: root.avatarParts.filter(p => !p.behind); delegate: partDelegate }
            }

            // the shell: brushed rust, lighter at the top where the light is, a seam, rivets, patina
            Rectangle {
                id: shell
                visible: !root.wearing
                anchors.fill: parent
                radius: 9
                gradient: Gradient {
                    GradientStop { position: 0; color: Qt.lighter(root.bodyColor, 1.12) }
                    GradientStop { position: 0.5; color: root.bodyColor }
                    GradientStop { position: 1; color: Qt.darker(root.bodyColor, 1.5) }
                }
                border.width: 1.2
                border.color: Qt.darker(root.bodyColor, 1.7)
                Repeater {
                    model: [[7, 50, 5, 0], [44, 56, 4, 1], [10, 76, 3, 0], [46, 8, 3, 1], [40, 76, 4, 0], [6, 62, 3, 1]]
                    Rectangle {
                        required property var modelData
                        x: modelData[0]; y: modelData[1]; width: modelData[2]; height: modelData[2] * 0.8; radius: width / 2
                        color: modelData[3] === 1 ? Qt.rgba(0.42, 0.75, 0.62, 1) : Qt.darker(root.bodyColor, 1.7)
                        opacity: modelData[3] === 1 ? 0.28 : 0.3
                    }
                }
                // rivets
                Repeater {
                    model: [[5, 5], [50, 5], [5, 78], [50, 78]]
                    Rectangle { required property var modelData; x: modelData[0]; y: modelData[1]; width: 3; height: 3; radius: 1.5; color: Qt.darker(root.bodyColor, 1.9); opacity: 0.8 }
                }
                // the seam under the visor
                Rectangle { x: 5; y: 49; width: parent.width - 10; height: 1; color: Qt.darker(root.bodyColor, 1.8); opacity: 0.55 }
                Rectangle { x: 8; y: 3; width: parent.width - 20; height: 3; radius: 1.5; color: "#ffffff"; opacity: 0.18 }
                Rectangle { anchors.fill: parent; radius: parent.radius; color: root.tint; opacity: root.tintAmount }
            }

            // ---- the visor: a dark screen with a face of light
            Rectangle {
                id: visor
                visible: !root.wearing
                x: 6 + root.faceDX; y: 11 + root.faceDY; width: 46; height: 36; radius: 7
                color: root.visorColor
                border.width: 1; border.color: Qt.darker(root.bodyColor, 2.2)
                Rectangle { x: 3; y: 2; width: parent.width - 6; height: 6; radius: 3; color: "#ffffff"; opacity: 0.05 }

                // the eyes: lit blocks that move inside the visor; lids slide over them
                Repeater {
                    model: 2
                    Item {
                        id: eye
                        required property int index
                        readonly property bool winking: index === 1 && root.wink > 0.5
                        readonly property real lid: index === 0 ? root.lidL : root.lidR
                        x: (index === 0 ? 8 : 27) + root.eyeX * 2.6; y: 6 + root.eyeY * 1.8
                        width: 11; height: 14
                        // the glow around
                        Rectangle { visible: root.smileEyes < 0.5 && root.cross < 0.5 && !eye.winking; x: -3; y: -3; width: parent.width + 6; height: parent.height + 6; radius: 6; color: root.ember; opacity: 0.12 * root.emberGlow + 0.06 }
                        Item {
                            id: socket
                            visible: root.smileEyes < 0.5 && root.cross < 0.5 && !eye.winking
                            anchors.fill: parent
                            clip: true
                            Rectangle {
                                id: led
                                width: parent.width
                                height: Math.max(1.6, parent.height * root.eyeOpen * (1 - root.blink))
                                anchors.verticalCenter: parent.verticalCenter
                                radius: Math.min(3.5, height / 2)
                                color: Qt.lighter(root.ember, 1.45)
                                Rectangle { x: 2; y: 1.5; width: 3.5; height: 2.5; radius: 1; color: "#ffffff"; opacity: 0.55; visible: parent.height > 7 }
                            }
                            // the lid: a slab of visor that slides down over the eye, slanted by lidTilt (angry / worried)
                            Rectangle {
                                width: 20; height: 14; x: -4.5
                                y: -14 + eye.lid * 14 + (root.mood === "confused" && eye.index === 0 ? 0 : 0)
                                color: root.visorColor
                                transformOrigin: Item.Center
                                rotation: (eye.index === 0 ? 1 : -1) * root.lidTilt
                            }
                        }
                        // ^ ^ (happy, wink, laughing)
                        Shape {
                            visible: (root.smileEyes >= 0.5 && root.cross < 0.5) || eye.winking
                            anchors.fill: parent
                            ShapePath {
                                strokeColor: Qt.lighter(root.ember, 1.25); strokeWidth: 2.6; fillColor: "transparent"; capStyle: ShapePath.RoundCap
                                startX: 1; startY: 9
                                PathQuad { x: 10; y: 9; controlX: 5.5; controlY: 1 }
                            }
                        }
                        // x x (dizzy)
                        Shape {
                            visible: root.cross >= 0.5
                            anchors.fill: parent
                            ShapePath { strokeColor: Qt.lighter(root.ember, 1.25); strokeWidth: 2.2; capStyle: ShapePath.RoundCap; fillColor: "transparent"; startX: 2; startY: 3; PathLine { x: 9; y: 11 } }
                            ShapePath { strokeColor: Qt.lighter(root.ember, 1.25); strokeWidth: 2.2; capStyle: ShapePath.RoundCap; fillColor: "transparent"; startX: 9; startY: 3; PathLine { x: 2; y: 11 } }
                        }
                    }
                }
                // the mouth: a thin line of light under the eyes (a smirk when one corner is higher)
                Shape {
                    id: mouth
                    x: visor.width / 2 - 9 + root.eyeX * 1.6; y: 25
                    width: 18; height: 10
                    readonly property real talk: root.speaking ? 0.5 + 0.5 * Math.abs(Math.sin(talkPhase)) * (0.55 + 0.45 * Math.abs(Math.sin(talkPhase * 0.43 + 1))) : 0
                    property real talkPhase: 0
                    NumberAnimation on talkPhase { running: root.speaking && Theme.motionScale > 0; from: 0; to: 6.2832 * 3; duration: 900 * Theme.motionScale; loops: Animation.Infinite }
                    ShapePath {
                        strokeColor: Qt.lighter(root.ember, 1.35); strokeWidth: 2.3; capStyle: ShapePath.RoundCap
                        fillColor: (root.mouthOpen + mouth.talk) > 0.25 ? Qt.rgba(root.ember.r, root.ember.g, root.ember.b, 0.25) : "transparent"
                        startX: 2; startY: 3 + (1 - root.mouthCurve) * 1.6 + root.smirk * 1.8
                        PathQuad { x: mouth.width - 2; y: 3 + (1 - root.mouthCurve) * 1.6 - root.smirk * 1.8; controlX: mouth.width / 2; controlY: 3 + root.mouthCurve * 5 + (root.mouthOpen + mouth.talk) * 6 }
                        PathQuad { x: 2; y: 3 + (1 - root.mouthCurve) * 1.6 + root.smirk * 1.8; controlX: mouth.width / 2; controlY: 3 + (root.mouthOpen + mouth.talk) * 2 + (root.mouthCurve > 0 ? 0 : root.mouthCurve * 2) }
                    }
                }
            }

            // the chest: a panel with the four tiles of the logo; they run round while it thinks or works
            Rectangle { visible: !root.wearing; x: 10; y: 57; width: 38; height: 22; radius: 5; color: "#1b0f0b"; opacity: 0.5 }
            Item {
                visible: !root.wearing
                x: 29 - 13; y: 61
                Rectangle { x: 0; y: 0; width: 8; height: 14; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(0) }
                Rectangle { x: 10; y: 0; width: 7; height: 6.5; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(1) }
                Rectangle { x: 10; y: 7.5; width: 7; height: 6.5; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(2) * 0.6 }
                Rectangle { x: 19; y: 0; width: 7; height: 14; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(3) * 0.5 }
            }
        }

        // (the right hand follows, in front of the body)
        // the right hand (the logo's solid small tile), in front of the body
        Item {
            id: rightHand
            visible: !root.wearing || !!(root.avatarInfo && root.avatarInfo.hands)
            x: root.rx - 13; y: root.ry - 13; width: 26; height: 26
            rotation: root.rr
            scale: root.rs
            Rectangle { anchors.fill: parent; radius: 5; color: root.bodyColor; border.width: 1; border.color: Qt.darker(root.bodyColor, 1.6) }
            Rectangle { x: 3; y: 3; width: parent.width - 10; height: 3; radius: 1.5; color: "#ffffff"; opacity: 0.28 }
            // the pointing finger (it lights at the tip)
            Rectangle { x: parent.width - 4; y: parent.height / 2 - 3.5; width: 16 * root.rf; height: 7; radius: 3.5; color: root.bodyColor; border.width: 1; border.color: Qt.darker(root.bodyColor, 1.6); opacity: root.rf }
            Rectangle { x: parent.width + 11 * root.rf; y: parent.height / 2 - 3; width: 6; height: 6; radius: 3; color: "#fff6e8"; opacity: 0.9 * root.rf }
            // a cup
            Item { visible: root.prop === "cup"; x: 8; y: -12
                Rectangle { width: 12; height: 13; radius: 2; color: "#e8e2da"; border.width: 1; border.color: "#9a928a" }
                Rectangle { x: 11; y: 3; width: 5; height: 6; radius: 3; color: "transparent"; border.width: 1.6; border.color: "#e8e2da" }
                Rectangle { x: 1; y: 1; width: 10; height: 3; color: "#4a2c1a" } }
            // a magnifying lens
            Item { visible: root.prop === "lens"; x: 16; y: -16
                Rectangle { width: 18; height: 18; radius: 9; color: Qt.rgba(1, 1, 1, 0.12); border.width: 2.2; border.color: "#e8e2da" }
                Rectangle { x: -3; y: 15; width: 8; height: 2.4; radius: 1.2; color: "#e8e2da"; rotation: 45 } }
            // a microphone
            Item { visible: root.prop === "mic"; x: 14; y: -18
                Rectangle { width: 9; height: 11; radius: 4.5; color: "#3a3532"; border.width: 1; border.color: "#9a928a" }
                Rectangle { x: 3.5; y: 10; width: 2; height: 11; color: "#9a928a" } }
        }

        // the particles
        Repeater {
            id: parts
            model: 18
            Item {
                id: q
                property string kind: "flake"
                property real vx: 0
                property real vy: 0
                property real grav: 0
                property real life: 0
                property real vr: 0
                property real spin: 0
                visible: life > 0
                opacity: Math.min(1, life * 2.2)
                rotation: spin
                Rectangle { visible: q.kind === "flake"; x: -2; y: -1.5; width: 4; height: 3; radius: 1; color: Qt.darker(root.bodyColor, 1.3) }
                Rectangle { visible: q.kind === "spark"; x: -2.5; y: -2.5; width: 5; height: 5; rotation: 45; radius: 1; color: Theme.warn }
                Text { visible: q.kind === "heart"; anchors.centerIn: parent; text: "♥"; color: "#ff6f91"; font.pixelSize: 14 }
                Text { visible: q.kind === "z"; anchors.centerIn: parent; text: "z"; color: Theme.muted; font { pixelSize: 12; bold: true } }
                Text { visible: q.kind === "note"; anchors.centerIn: parent; text: "♪"; color: Theme.blue; font.pixelSize: 13 }
                Rectangle { visible: q.kind === "drop"; x: -1.5; y: -2.5; width: 3; height: 5; radius: 1.5; color: Theme.blue }
                Rectangle { visible: q.kind === "puff"; x: -4; y: -4; width: 8; height: 8; radius: 4; color: Theme.muted; opacity: 0.35 }
                Rectangle { visible: q.kind === "item"; x: -4.5; y: -5.5; width: 9; height: 11; radius: 4.5; color: "#3a3532"; border.width: 1; border.color: "#9a928a" }
                Text { visible: q.kind === "bang"; anchors.centerIn: parent; text: "!"; color: Theme.warn; font { pixelSize: 16; bold: true } }
                Text { visible: q.kind === "ask"; anchors.centerIn: parent; text: "?"; color: Theme.warn; font { pixelSize: 16; bold: true } }
            }
        }
    }

    // the four chest tiles: bright while it thinks and works (running round), calm otherwise
    property int tilePhase: 0
    function tileGlow(i) {
        if (asleep) return 0.18;
        if (mood === "working" || mood === "thinking") return 0.35 + 0.65 * ((tilePhase + i) % 4 === 0 ? 1 : 0.15);
        return 0.7;
    }
    Timer { id: tilesTick; interval: root.mood === "working" ? 160 : 260; running: root.lively && (root.mood === "working" || root.mood === "thinking"); repeat: true; onTriggered: root.tilePhase = (root.tilePhase + 1) % 4 }
}
