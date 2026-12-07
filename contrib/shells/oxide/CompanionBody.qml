// Ferro, the Oxide mascot: the Oxide logo come alive. The tall tile is its body (rust on the outside, a face on it), the two
// small tiles are its hands: they float next to it, trail behind when it moves, wave, point, clap and hold things. Everything
// is drawn with plain shapes (no images), so it follows the theme and costs nothing while it is still.
//
// Physics: the body, the antenna and both hands are springs (a hop has gravity, a bounce and a squash on landing; moving the
// character makes the hands lag and the body lean; a hit of rust flakes falls with gravity). The simulation only runs while
// something moves; a still Ferro draws no frames.
//
// Mood: "idle" | "thinking" | "listening" | "working" | "happy" | "confused" | "sleeping", each with its own ambient motion.
// Gestures: play("wave"), play("clap") ... see `gestureNames`; pointAt(x, y) in stage coordinates (120 x 132 units).
import QtQuick
import QtQuick.Shapes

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
    readonly property bool asleep: mood === "sleeping"

    width: 120 * unit
    height: 132 * unit

    // ------------------------------------------------------------------ the mood as numbers
    readonly property var look: ({
        idle: [0, 0], thinking: [-0.55, -0.7], listening: [0, 0], working: [0, 0.55], happy: [0, 0], confused: [0.5, -0.2], sleeping: [0, 0.4]
    })
    // the face: eyes open (1 = normal), arch-eyes (^ ^), mouth curve (-1 sad .. 1 smile) and open, brows (angle in degrees, height)
    property real eyeOpen: ({ idle: 1, thinking: 0.85, listening: 1.18, working: 0.6, happy: 1, confused: 1, sleeping: 0.06 })[mood]
    property real smileEyes: mood === "happy" ? 1 : 0
    property real mouthCurve: ({ idle: 0.65, thinking: 0, listening: 0.05, working: 0.15, happy: 1, confused: -0.55, sleeping: 0.1 })[mood]
    property real mouthOpen: mood === "listening" ? 0.5 : (mood === "happy" ? 0.25 : 0)
    property real browTilt: mood === "confused" ? 14 : mood === "thinking" ? -8 : 0     // + raises the outer end (worried), - lowers it (focused)
    property real browLift: mood === "listening" ? 2.5 : 0
    property real cross: 0            // x-eyes (dizzy) 0..1
    property real heartEyes: 0        // 0..1
    property real flush: 0            // blush 0..1
    property color ember: ({ idle: Theme.accentSoft, thinking: Theme.warn, listening: Theme.blue, working: Theme.accentSoft, happy: Theme.good, confused: Theme.warn, sleeping: Theme.muted })[mood]
    property real emberGlow: ({ idle: 0.55, thinking: 0.9, listening: 0.9, working: 0.8, happy: 1, confused: 0.7, sleeping: 0.12 })[mood]
    property color tint: "transparent" // a color wash on the body (anger red, shivering blue)
    property real tintAmount: 0
    Behavior on eyeOpen { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on smileEyes { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on mouthCurve { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    Behavior on mouthOpen { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on browTilt { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on browLift { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on cross { NumberAnimation { duration: Theme.fast } }
    Behavior on heartEyes { NumberAnimation { duration: Theme.fast } }
    Behavior on flush { NumberAnimation { duration: Theme.normal } }
    Behavior on emberGlow { NumberAnimation { duration: Theme.normal } }
    Behavior on ember { ColorAnimation { duration: Theme.normal } }
    Behavior on tintAmount { NumberAnimation { duration: Theme.normal } }

    // where the eyes look: the mood's own direction plus the pointer, glances and what it points at
    property real gx: 0
    property real gy: 0
    property real aimX: 0             // set while pointing
    property real aimY: 0
    property real aim: 0
    readonly property real eyeX: Math.max(-1, Math.min(1, look[mood][0] + lookX + gx + aimX * aim))
    readonly property real eyeY: Math.max(-1, Math.min(1, look[mood][1] + lookY + gy + aimY * aim))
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
    // springs: stiffness and damping per part (lower damping = more jelly)
    property real handK: 150
    property real handC: 11
    property bool moving: false

    // where the whole thing was last time (the character is dragged and moved by the shell around it)
    property real lastSX: 0
    property real lastSY: 0
    property bool haveLast: false

    function sx(v) { return v; }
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
        // an outside move (dragging, walking to a corner) drags the hands and tips the body
        const p = root.mapToItem(null, 0, 0);
        let ex = 0, ey = 0;
        if (haveLast) { ex = (p.x - lastSX) / root.unit; ey = (p.y - lastSY) / root.unit; }
        lastSX = p.x; lastSY = p.y; haveLast = true;
        if (Math.abs(ex) + Math.abs(ey) > 0.01) {
            busy = true;
            tiltv += ex * 22;
            antv += -ex * 9;
            lx -= ex * 0.55; ly -= ey * 0.55; rx -= ex * 0.55; ry -= ey * 0.55;
            lvx -= ex * 6; rvx -= ex * 6;
        }
        // gravity and the floor
        if (by > 0 || bvy !== 0) {
            bvy -= 2700 * dt;
            by += bvy * dt;
            if (by <= 0) {
                if (bvy < -160) {
                    sqv -= Math.min(7, -bvy / 200);          // the squash of landing
                    flakes(Math.min(5, Math.round(-bvy / 280)), 0.9);
                    bvy = -bvy * 0.32;
                    by = 0.001;
                } else { bvy = 0; by = 0; }
            }
            busy = true;
        }
        let r = spring(sq, sqv, tsq, 260, 13, dt); sq = r[0]; sqv = r[1];
        r = spring(tilt, tiltv, ttilt + lean * 5, 190, 11, dt); tilt = r[0]; tiltv = r[1];
        r = spring(bx, bvx, tbx, 140, 12, dt); bx = r[0]; bvx = r[1];
        r = spring(ant, antv, -tilt * 0.9 + Math.sin(Date.now() / 700) * 0.0, 300, 7, dt); ant = r[0]; antv = r[1];
        // the hands follow the body (with its hop and sway) plus their own aim
        const ox = cx + bx, oy = cy - by;
        r = spring(lx, lvx, ox + tlx, handK, handC, dt); lx = r[0]; lvx = r[1];
        r = spring(ly, lvy, oy + tly, handK, handC, dt); ly = r[0]; lvy = r[1];
        r = spring(lr, lrv, tlr, 200, 12, dt); lr = r[0]; lrv = r[1];
        r = spring(ls, lsv, tls, 260, 14, dt); ls = r[0]; lsv = r[1];
        lf += (tlf - lf) * Math.min(1, dt * 14);
        r = spring(rx, rvx, ox + trx, handK, handC, dt); rx = r[0]; rvx = r[1];
        r = spring(ry, rvy, oy + tryy, handK, handC, dt); ry = r[0]; rvy = r[1];
        r = spring(rr, rrv, trr, 200, 12, dt); rr = r[0]; rrv = r[1];
        r = spring(rs, rsv, trs, 260, 14, dt); rs = r[0]; rsv = r[1];
        rf += (trf - rf) * Math.min(1, dt * 14);
        // is anything still moving?
        const e = Math.abs(bvy) + Math.abs(sqv) + Math.abs(tiltv) + Math.abs(bvx) + Math.abs(antv) + Math.abs(lvx) + Math.abs(lvy) + Math.abs(rvx) + Math.abs(rvy) + Math.abs(lrv) + Math.abs(rrv)
            + Math.abs(sq - tsq) * 20 + Math.abs(tilt - ttilt - lean * 5) + Math.abs(by) + Math.abs(lx - ox - tlx) + Math.abs(rx - ox - trx) + Math.abs(ly - oy - tly) + Math.abs(ry - oy - tryy);
        busy = busy || e > 0.6 || fxLive > 0;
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

    // ------------------------------------------------------------------ small pieces of life
    property real blink: 0
    function blinkNow() { blinkAnim.restart(); }
    SequentialAnimation { id: blinkAnim
        NumberAnimation { target: root; property: "blink"; to: 1; duration: 70; easing.type: Easing.OutCubic }
        NumberAnimation { target: root; property: "blink"; to: 0; duration: 130; easing.type: Easing.OutCubic }
    }
    function hopNow() { jump(560); }
    function shake() { play("no"); }
    function jump(v) { bvy = v; by = Math.max(by, 0.01); sqv += 5; wake(); }
    property real breath: 0
    SequentialAnimation { id: breathAnim
        NumberAnimation { target: root; property: "breath"; to: 1; duration: root.asleep ? 1500 : 900; easing.type: Easing.InOutSine }
        NumberAnimation { target: root; property: "breath"; to: 0; duration: root.asleep ? 1900 : 1100; easing.type: Easing.InOutSine }
    }
    Timer { interval: root.asleep ? 3400 : 3900; running: root.alive; repeat: true; onTriggered: breathAnim.restart() }
    Timer {
        interval: 2600 + Math.random() * 3200; running: root.alive && !root.asleep; repeat: true
        onTriggered: { root.blinkNow(); interval = 2200 + Math.random() * 4200; }
    }
    // a look to the side now and then, and back
    Timer {
        id: glance
        interval: 5200; running: root.alive && root.mood === "idle" && !root.busyGesture; repeat: true
        onTriggered: {
            interval = 4500 + Math.random() * 6000;
            root.gx = (Math.random() - 0.5) * 1.3; root.gy = (Math.random() - 0.5) * 0.5;
            back.restart();
        }
    }
    Timer { id: back; interval: 1100; onTriggered: { root.gx = 0; root.gy = 0; } }
    // an ember that flickers: a quick random flare, only while it is awake
    property real flare: 0
    SequentialAnimation { id: flareAnim
        NumberAnimation { target: root; property: "flare"; to: 1; duration: 90 }
        NumberAnimation { target: root; property: "flare"; to: 0; duration: 380; easing.type: Easing.OutCubic }
    }
    Timer {
        interval: root.mood === "thinking" || root.mood === "working" ? 420 : 2800; running: root.alive && !root.asleep; repeat: true
        onTriggered: if (Math.random() < 0.7) flareAnim.restart()
    }

    // ------------------------------------------------------------------ the sequencer: a gesture is a list of timed poses
    // Every step only sets targets; the springs above do the moving, so every gesture has weight, overshoot and settles by itself.
    property bool busyGesture: false
    property var queue: []
    property string current: ""
    Timer {
        id: seq
        onTriggered: root.nextStep()
    }
    function nextStep() {
        if (queue.length === 0) { busyGesture = false; current = ""; restPose(); return; }
        const s = queue.shift();
        s.fn();
        wake();
        seq.interval = Math.max(1, queue.length > 0 ? queue[0].t - s.t : 1);
        if (queue.length > 0) seq.restart(); else { seq.interval = 260; seq.restart(); queue = []; }
    }
    function run(steps, name) {
        // steps: [[ms, fn], ...] with ms measured from the start
        queue = steps.map(s => ({ t: s[0], fn: s[1] }));
        busyGesture = true;
        current = name || "";
        seq.stop();
        seq.interval = Math.max(1, queue[0].t);
        seq.restart();
    }
    // the poses (all relative to the body's middle). Hands: hand(side, x, y, turn, scale, finger)
    function hand(side, x, y, turn, sc, finger) {
        if (side !== "r") { tlx = x; tly = y; tlr = turn || 0; tls = sc === undefined ? 1 : sc; tlf = finger || 0; }
        if (side !== "l") { trx = side === "r" ? x : -x; tryy = y; trr = side === "r" ? (turn || 0) : -(turn || 0); trs = sc === undefined ? 1 : sc; trf = finger || 0; }
    }
    function handL(x, y, turn, sc, finger) { tlx = x; tly = y; tlr = turn || 0; tls = sc === undefined ? 1 : sc; tlf = finger || 0; }
    function handR(x, y, turn, sc, finger) { trx = x; tryy = y; trr = turn || 0; trs = sc === undefined ? 1 : sc; trf = finger || 0; }
    function restPose() {
        handL(-46, 12); handR(46, 12);
        ttilt = 0; tsq = 0; tbx = 0; aim = 0;
        cross = 0; heartEyes = 0; flush = 0; tintAmount = 0;
        // the face goes back to what the mood says (gestures set the numbers by hand, which ends the bindings)
        eyeOpen = Qt.binding(() => ({ idle: 1, thinking: 0.85, listening: 1.18, working: 0.6, happy: 1, confused: 1, sleeping: 0.06 })[root.mood]);
        smileEyes = Qt.binding(() => root.mood === "happy" ? 1 : 0);
        mouthCurve = Qt.binding(() => ({ idle: 0.65, thinking: 0, listening: 0.05, working: 0.15, happy: 1, confused: -0.55, sleeping: 0.1 })[root.mood]);
        mouthOpen = Qt.binding(() => root.mood === "listening" ? 0.5 : (root.mood === "happy" ? 0.25 : 0));
        browTilt = Qt.binding(() => root.mood === "confused" ? 14 : root.mood === "thinking" ? -8 : 0);
        applyMood();
    }
    // the ambient pose of a mood (what it does between gestures)
    function applyMood() {
        if (busyGesture) return;
        if (mood === "listening") { handR(40, -22, -25, 1.1); ttilt = 6; }
        else if (mood === "thinking") { handR(22, -4, -35, 1); handL(-46, 12); ttilt = -5; }
        else if (mood === "sleeping") { handL(-34, 30, 0, 0.9); handR(34, 30, 0, 0.9); tsq = -0.12; ttilt = -4; }
        else if (mood === "confused") { ttilt = 7; handR(48, -2, 20, 1); }
        else if (mood === "happy") { handL(-48, -2, -10, 1.06); handR(48, -2, 10, 1.06); }
        else if (mood === "working") { handL(-24, 34, 0, 1); handR(24, 34, 0, 1); tsq = -0.05; }
        else { handL(-46, 12); handR(46, 12); ttilt = 0; tsq = 0; }
    }
    // a gesture in the middle of a mood change ends there (its face and wash go back), except pointing, which stays
    function cancelGesture() {
        seq.stop(); queue = []; busyGesture = false; current = "";
        turn = 0; flipAngle = 0; gx = 0; gy = 0;
        restPose();
    }
    onMoodChanged: { if (busyGesture && !pointing) cancelGesture(); applyMood(); wake(); }
    // working: the hands tap on an invisible keyboard; thinking: a hand scratches near the head now and then
    property int tapSide: 0
    Timer {
        interval: 130; running: root.alive && root.mood === "working" && !root.busyGesture; repeat: true
        onTriggered: {
            root.tapSide = 1 - root.tapSide;
            if (root.tapSide === 0) root.handL(-24, 40 + Math.random() * 4, 0, 1); else root.handR(24, 40 + Math.random() * 4, 0, 1);
            if (root.tapSide === 0) root.handR(24, 32, 0, 1); else root.handL(-24, 32, 0, 1);
            root.wake();
        }
    }
    Timer {
        interval: 2600; running: root.alive && root.mood === "thinking" && !root.busyGesture; repeat: true
        onTriggered: { root.handR(16 + Math.random() * 14, -14 - Math.random() * 10, -50 + Math.random() * 20, 1); root.gx = (Math.random() - 0.5); root.wake(); }
    }
    // the sleeper breathes in z's
    Timer { interval: 1900; running: root.alive && root.asleep; repeat: true; onTriggered: root.fx("z", 1, 18, -8) }

    // ------------------------------------------------------------------ pointing: the hand turns toward (px, py), the body leans, the eyes follow
    property bool pointing: false
    function pointAt(px, py) {
        const dx = px - cx, dy = py - (cy - 10);
        const ang = Math.atan2(dy, dx);
        const dist = Math.hypot(dx, dy);
        const reach = Math.min(58, 36 + dist * 0.06);
        const right = dx >= 0;
        pointing = true;
        busyGesture = true;
        current = "point";
        queue = [];
        seq.stop();
        const deg = ang * 180 / Math.PI;
        const hx = Math.cos(ang) * reach, hy = Math.sin(ang) * reach - 6;
        if (right) { handR(hx, hy, deg, 1.12, 1); handL(-46, 12); } else { handL(hx, hy, deg - 180, 1.12, 1); handR(46, 12); }
        // the body tips toward it, the eyes look at it, it smiles
        ttilt = Math.max(-9, Math.min(9, dx / 30));
        aimX = Math.cos(ang); aimY = Math.sin(ang); aim = 1;
        jump(220);
        wake();
    }
    function stopPoint() {
        if (!pointing) return;
        pointing = false;
        aim = 0;
        busyGesture = false; current = "";
        restPose();
        wake();
    }

    // ------------------------------------------------------------------ particles: rust flakes, sparks, hearts, z's, notes, drops
    property int fxLive: 0
    property int nextPart: 0
    // kinds: flake spark heart z note drop bang ask
    function fx(kind, n, ox, oy) {
        for (let i = 0; i < n; i++) {
            const q = parts.itemAt(nextPart);
            nextPart = (nextPart + 1) % parts.count;
            if (!q) continue;
            q.kind = kind;
            q.x = ox + (Math.random() - 0.5) * 12; q.y = oy + (Math.random() - 0.5) * 8;
            const a = Math.random() * Math.PI * 2;
            switch (kind) {
            case "flake": q.vx = (Math.random() - 0.5) * 70; q.vy = -Math.random() * 60; q.grav = 220; q.life = 0.8 + Math.random() * 0.5; q.vr = (Math.random() - 0.5) * 500; break;
            case "spark": q.vx = Math.cos(a) * 70; q.vy = Math.sin(a) * 70 - 20; q.grav = 120; q.life = 0.55 + Math.random() * 0.3; q.vr = 300; break;
            case "heart": q.vx = (Math.random() - 0.5) * 24; q.vy = -34 - Math.random() * 18; q.grav = -6; q.life = 1.3; q.vr = 0; break;
            case "z": q.vx = 12; q.vy = -18; q.grav = -4; q.life = 1.8; q.vr = 0; break;
            case "note": q.vx = (Math.random() - 0.5) * 30; q.vy = -34; q.grav = -4; q.life = 1.4; q.vr = (Math.random() - 0.5) * 60; break;
            case "drop": q.vx = 8; q.vy = 10; q.grav = 260; q.life = 0.7; q.vr = 0; break;
            default: q.vx = 0; q.vy = -22; q.grav = 0; q.life = 1.1; q.vr = 0;
            }
            q.spin = 0;
        }
        fxLive = fxLive + n;
        wake();
    }
    function flakes(n, scaleX) { fx("flake", n, cx + bx, 124); }
    // confetti-like: a burst of sparks around a point
    function burst(ox, oy, n) { fx("spark", n, ox, oy); }

    // ------------------------------------------------------------------ the gestures
    readonly property var gestureNames: [
        "wave", "wave2", "clap", "cheer", "celebrate", "dance", "spin", "flip", "jump", "nod", "no", "shrug", "bow", "stretch", "yawn",
        "scratch", "look", "salute", "thumbsup", "facepalm", "dizzy", "sneeze", "laugh", "sad", "angry", "love", "surprised", "whistle",
        "think", "read", "search", "shiver", "wink", "tada", "drumroll", "hug", "nervous", "tilt", "bounce", "wobble", "peek", "sparkle"
    ]
    function play(name) {
        if (!alive && name !== "jump") { /* it is away: a gesture would draw frames for nothing */ }
        pointing = false; aim = 0;
        // a new gesture starts from a clean face (the last one may have been cut short)
        cross = 0; heartEyes = 0; flush = 0; tintAmount = 0; smileEyes = Qt.binding(() => root.mood === "happy" ? 1 : 0); turn = 0; flipAngle = 0; gx = 0; gy = 0; tbx = 0;
        const R = (x, y, t, s, f) => handR(x, y, t, s, f);
        const L = (x, y, t, s, f) => handL(x, y, t, s, f);
        switch (name) {
        case "wave":
            run([[0, () => { R(54, -34, -20, 1.1); ttilt = 4; flush = 0.3; }],
                 [200, () => R(60, -42, 25)], [380, () => R(54, -32, -25)], [560, () => R(60, -42, 25)], [740, () => R(54, -32, -25)],
                 [920, () => R(58, -40, 20)], [1250, () => { flush = 0; }]], name); break;
        case "wave2":
            run([[0, () => { R(54, -36, -20, 1.1); L(-54, -36, 20, 1.1); jump(260); }],
                 [220, () => { R(60, -44, 25); L(-60, -30, -25); }], [440, () => { R(54, -30, -25); L(-54, -44, 25); }],
                 [660, () => { R(60, -44, 25); L(-60, -30, -25); }], [880, () => { R(54, -30, -25); L(-54, -44, 25); }], [1300, () => {}]], name); break;
        case "clap":
            run([[0, () => { R(10, 4, 0, 1); L(-10, 4, 0, 1); heartEyes = 0; }],
                 [140, () => { R(46, 4, 0, 1); L(-46, 4, 0, 1); }],
                 [300, () => { R(7, 4, 0, 1.08); L(-7, 4, 0, 1.08); fx("spark", 3, 60, 84); jump(150); }],
                 [440, () => { R(46, 4); L(-46, 4); }], [600, () => { R(7, 4, 0, 1.08); L(-7, 4, 0, 1.08); fx("spark", 3, 60, 84); }],
                 [740, () => { R(46, 4); L(-46, 4); }], [900, () => { R(7, 4, 0, 1.08); L(-7, 4, 0, 1.08); fx("spark", 4, 60, 84); jump(200); }], [1300, () => {}]], name); break;
        case "cheer":
            run([[0, () => { tsq = -0.2; R(40, 10); L(-40, 10); }],
                 [160, () => { tsq = 0; jump(600); R(50, -52, -30, 1.15); L(-50, -52, 30, 1.15); mouthOpenHold(0.9); }],
                 [700, () => { burst(60, 40, 6); }], [1100, () => { mouthOpenHold(0.2); }], [1500, () => {}]], name); break;
        case "celebrate":
            run([[0, () => { tsq = -0.22; R(40, 14); L(-40, 14); }],
                 [180, () => { tsq = 0; jump(640); R(52, -56, -30, 1.15); L(-52, -56, 30, 1.15); burst(60, 30, 10); heartEyes = 0; }],
                 [650, () => { burst(30, 40, 6); burst(90, 40, 6); }],
                 [900, () => { jump(560); R(58, -30, -50); L(-58, -30, 50); burst(60, 20, 8); }],
                 [1500, () => {}]], name); break;
        case "dance":
            run([[0, () => { ttilt = -8; R(44, -20, -20); L(-44, 22, 20); jump(300); }],
                 [260, () => { ttilt = 8; R(44, 22, -20); L(-44, -20, 20); jump(300); }],
                 [520, () => { ttilt = -8; R(44, -20, -20); L(-44, 22, 20); jump(300); }],
                 [780, () => { ttilt = 8; R(44, 22, -20); L(-44, -20, 20); jump(300); fx("note", 1, 80, 30); }],
                 [1040, () => { ttilt = -8; R(50, -46, -40, 1.1); L(-50, -46, 40, 1.1); jump(420); }],
                 [1300, () => { ttilt = 8; R(44, 22); L(-44, -20); jump(300); }],
                 [1560, () => { ttilt = -8; R(44, -20); L(-44, 22); jump(300); fx("note", 1, 40, 30); }],
                 [1900, () => {}]], name); break;
        case "spin":
            run([[0, () => { tsq = -0.15; R(40, 18, 0, 1); L(-40, 18); }],
                 [140, () => { tsq = 0; jump(520); spinAnim.restart(); R(60, -10, -30, 1.1); L(-60, -10, 30, 1.1); }],
                 [900, () => {}]], name); break;
        case "flip":
            run([[0, () => { tsq = -0.25; R(36, 18); L(-36, 18); }],
                 [150, () => { tsq = 0.1; jump(780); flipAnim.restart(); R(34, -10, -60, 1); L(-34, -10, 60, 1); }],
                 [1000, () => { tsq = 0; }], [1300, () => {}]], name); break;
        case "jump":
            run([[0, () => { tsq = -0.2; R(40, 14); L(-40, 14); }], [150, () => { tsq = 0; jump(680); R(48, -26, -30, 1.1); L(-48, -26, 30, 1.1); }], [900, () => {}]], name); break;
        case "nod":
            run([[0, () => { tsq = -0.12; ttilt = 4; }], [160, () => { tsq = 0.04; ttilt = 0; }], [320, () => { tsq = -0.12; }], [480, () => { tsq = 0; }], [700, () => {}]], name); break;
        case "no":
            run([[0, () => { ttilt = 9; R(44, -4, 10); }], [110, () => { ttilt = -9; }], [220, () => { ttilt = 8; }], [330, () => { ttilt = -8; }], [440, () => { ttilt = 0; }], [800, () => {}]], name); break;
        case "shrug":
            run([[0, () => { tsq = -0.1; R(56, -6, -40, 1.05); L(-56, -6, 40, 1.05); browTilt = 14; ttilt = 5; mouthOpenHold(0.1); }],
                 [900, () => {}]], name); break;
        case "bow":
            run([[0, () => { tsq = -0.3; ttilt = 14; R(30, 34, 20); L(-30, 34, -20); }], [700, () => { tsq = 0; ttilt = 0; }], [1000, () => {}]], name); break;
        case "stretch":
            run([[0, () => { tsq = -0.12; R(40, 18); L(-40, 18); }], [220, () => { tsq = 0.22; R(40, -54, -20, 1.1); L(-40, -54, 20, 1.1); eyeHold(0.1); }],
                 [1000, () => { tsq = 0.0; eyeHold(1); }], [1300, () => {}]], name); break;
        case "yawn":
            run([[0, () => { tsq = 0.06; R(36, -8, -40); mouthOpenHold(1.2); eyeHold(0.15); }], [1200, () => { mouthOpenHold(0); eyeHold(1); tsq = 0; }], [1500, () => {}]], name); break;
        case "scratch":
            run([[0, () => { R(26, -26, -50, 1); ttilt = -4; }], [160, () => R(32, -30, -30)], [320, () => R(26, -26, -55)], [480, () => R(32, -30, -30)], [640, () => R(26, -26, -55)],
                 [900, () => {}]], name); break;
        case "look":
            run([[0, () => { gx = -1; gy = 0; ttilt = -3; }], [650, () => { gx = 1; ttilt = 3; }], [1300, () => { gx = 0.3; gy = -0.7; ttilt = 0; }], [1900, () => { gx = 0; gy = 0; }], [2100, () => {}]], name); break;
        case "salute":
            run([[0, () => { R(26, -34, -80, 1.05); ttilt = 2; tsq = 0.06; }], [1000, () => {}]], name); break;
        case "thumbsup":
            run([[0, () => { R(48, -10, -90, 1.15, 0.5); tsq = 0.05; jump(220); mouthOpenHold(0.2); }], [150, () => fx("spark", 4, 108, 66)], [1100, () => {}]], name); break;
        case "facepalm":
            run([[0, () => { R(10, -26, -90, 1.1); ttilt = 8; tsq = -0.1; eyeHold(0.2); }], [1100, () => { eyeHold(1); }], [1400, () => {}]], name); break;
        case "dizzy":
            run([[0, () => { cross = 1; tintAmount = 0; ttilt = 8; R(44, 6); L(-44, 6); }], [250, () => { ttilt = -8; }], [500, () => { ttilt = 7; }], [750, () => { ttilt = -7; }], [1000, () => { ttilt = 5; fx("spark", 3, 60, 36); }],
                 [1250, () => { ttilt = -4; }], [1500, () => { ttilt = 0; cross = 0; }], [1800, () => {}]], name); break;
        case "sneeze":
            run([[0, () => { tsq = 0.12; ttilt = -8; eyeHold(0.1); mouthOpenHold(0.6); }], [320, () => { tsq = -0.25; ttilt = 10; mouthOpenHold(1.2); fx("flake", 10, 60, 62); fx("drop", 2, 70, 62); jump(200); }],
                 [900, () => { eyeHold(1); mouthOpenHold(0); ttilt = 0; tsq = 0; flush = 0.6; }], [1900, () => { flush = 0; }], [2100, () => {}]], name); break;
        case "laugh":
            run([[0, () => { mouthOpenHold(1.2); eyeHold(0.2); smileEyes = 1; flush = 0.5; tsq = 0.08; }],
                 [120, () => { jump(200); tsq = -0.08; }], [320, () => { jump(220); tsq = 0.08; ttilt = 4; }], [520, () => { jump(220); tsq = -0.08; ttilt = -4; }],
                 [720, () => { jump(200); ttilt = 3; }], [1000, () => { mouthOpenHold(0.25); smileEyes = 0; eyeHold(1); flush = 0; ttilt = 0; tsq = 0; }], [1300, () => {}]], name); break;
        case "sad":
            run([[0, () => { tsq = -0.14; ttilt = -4; browTilt = 16; mouthCurveHold(-0.8); R(36, 26, 20, 0.95); L(-36, 26, -20, 0.95); gy = 0.7; }],
                 [900, () => fx("drop", 1, 40, 56)], [2200, () => { browTilt = 0; mouthCurveHold(0.65); tsq = 0; ttilt = 0; gy = 0; }], [2500, () => {}]], name); break;
        case "angry":
            run([[0, () => { tint = "#e0382a"; tintAmount = 0.5; browTilt = -22; mouthCurveHold(-0.7); R(40, 10, 20, 1.1); L(-40, 10, -20, 1.1); tsq = -0.1; }],
                 [200, () => { ttilt = 3; }], [320, () => { ttilt = -3; }], [440, () => { ttilt = 3; fx("spark", 3, 60, 30); }], [560, () => { ttilt = -3; }],
                 [1400, () => { tintAmount = 0; browTilt = 0; mouthCurveHold(0.65); ttilt = 0; tsq = 0; }], [1700, () => {}]], name); break;
        case "love":
            run([[0, () => { heartEyes = 1; flush = 1; R(26, -4, -20, 1.1); L(-26, -4, 20, 1.1); tsq = 0.05; }], [200, () => fx("heart", 2, 60, 36)], [700, () => fx("heart", 2, 50, 36)], [1200, () => fx("heart", 2, 70, 36)],
                 [1900, () => { heartEyes = 0; flush = 0; }], [2100, () => {}]], name); break;
        case "surprised":
            run([[0, () => { jump(640); eyeHold(1.5); mouthOpenHold(1.1); R(50, -22, -30, 1.1); L(-50, -22, 30, 1.1); fx("bang", 1, 60, 10); }], [1100, () => { eyeHold(1); mouthOpenHold(0); }], [1300, () => {}]], name); break;
        case "whistle":
            run([[0, () => { mouthOpenHold(0.3); ttilt = 3; R(40, 18); L(-40, 18); }], [300, () => fx("note", 1, 84, 50)], [900, () => fx("note", 1, 84, 50)], [1500, () => fx("note", 1, 84, 50)], [2000, () => { mouthOpenHold(0); ttilt = 0; }], [2200, () => {}]], name); break;
        case "think":
            run([[0, () => { R(22, 6, -60, 1); ttilt = -5; gx = -0.6; gy = -0.7; }], [900, () => R(20, 8, -40)], [1800, () => R(22, 6, -60)], [2600, () => { gx = 0; gy = 0; }], [2800, () => {}]], name); break;
        case "read":
            run([[0, () => { R(18, 30, -20, 1.3); L(-18, 30, 20, 1.3); gy = 0.7; tsq = -0.06; }], [900, () => { gx = -0.6; }], [1500, () => { gx = 0.6; }], [2100, () => { gx = -0.6; }], [2800, () => { gx = 0; gy = 0; tsq = 0; }], [3000, () => {}]], name); break;
        case "search":
            run([[0, () => { R(48, -2, -20, 1.45); gx = 1; }], [500, () => { R(40, -14, 10, 1.45); gx = 0.4; }], [1000, () => { R(52, 0, -10, 1.45); gx = 1; }], [1500, () => { R(42, -10, 10, 1.45); }], [2000, () => { gx = 0; }], [2200, () => {}]], name); break;
        case "shiver":
            run([[0, () => { tint = "#6fa8dc"; tintAmount = 0.3; tsq = -0.05; R(20, 24, 0, 0.95); L(-20, 24, 0, 0.95); }], [60, () => { ttilt = 3; }], [120, () => { ttilt = -3; }], [180, () => { ttilt = 3; }], [240, () => { ttilt = -3; }],
                 [300, () => { ttilt = 3; }], [360, () => { ttilt = -3; }], [420, () => { ttilt = 3; }], [480, () => { ttilt = -3; }], [540, () => { ttilt = 0; tintAmount = 0; tsq = 0; }], [800, () => {}]], name); break;
        case "wink":
            run([[0, () => { winkAnim.restart(); R(50, -6, -10); tsq = 0.04; }], [900, () => {}]], name); break;
        case "tada":
            run([[0, () => { tsq = -0.18; R(40, 16); L(-40, 16); }], [200, () => { tsq = 0.08; jump(540); R(46, -40, -30, 1.2); L(-46, -40, 30, 1.2); burst(60, 40, 12); }], [1100, () => {}]], name); break;
        case "drumroll":
            run([[0, () => { R(26, 34, 0, 1); L(-26, 34, 0, 1); }], [90, () => { R(26, 26); L(-26, 40); }], [180, () => { R(26, 40); L(-26, 26); }], [270, () => { R(26, 26); L(-26, 40); }], [360, () => { R(26, 40); L(-26, 26); }],
                 [450, () => { R(26, 26); L(-26, 40); }], [540, () => { R(26, 40); L(-26, 26); }], [630, () => { R(26, 26); L(-26, 40); }], [720, () => { R(26, 40); L(-26, 26); }],
                 [810, () => { R(50, -40, -30, 1.15); L(-50, -40, 30, 1.15); jump(420); burst(60, 40, 8); }], [1400, () => {}]], name); break;
        case "hug":
            run([[0, () => { R(14, 8, -40, 1.1); L(-14, 8, 40, 1.1); tsq = -0.1; flush = 0.7; smileEyes = 1; }], [1300, () => { flush = 0; smileEyes = 0; tsq = 0; }], [1500, () => {}]], name); break;
        case "nervous":
            run([[0, () => { R(22, 22, 0, 0.95); L(-22, 22, 0, 0.95); gx = -0.8; fx("drop", 1, 78, 40); }], [500, () => { gx = 0.8; }], [1000, () => { gx = -0.8; fx("drop", 1, 80, 40); }], [1500, () => { gx = 0; }], [1700, () => {}]], name); break;
        case "tilt":
            run([[0, () => { ttilt = 10; mouthCurveHold(0.3); R(46, -4, 15); }], [1000, () => { ttilt = 0; mouthCurveHold(0.65); }], [1300, () => {}]], name); break;
        case "bounce":
            run([[0, () => jump(380)], [380, () => jump(380)], [760, () => jump(380)], [1300, () => {}]], name); break;
        case "wobble":
            run([[0, () => { ttilt = 10; }], [140, () => { ttilt = -9; }], [280, () => { ttilt = 7; }], [420, () => { ttilt = -5; }], [560, () => { ttilt = 3; }], [700, () => { ttilt = 0; }], [900, () => {}]], name); break;
        case "peek":
            run([[0, () => { tbx = 36; ttilt = 12; gx = 1; R(60, 8, 10); }], [900, () => { tbx = 0; ttilt = 0; gx = 0; }], [1200, () => {}]], name); break;
        case "sparkle":
            run([[0, () => { R(46, -30, -20, 1.1); smileEyes = 1; }], [100, () => burst(60, 40, 5)], [400, () => burst(60, 40, 5)], [800, () => { smileEyes = 0; }], [1100, () => {}]], name); break;
        default: restPose();
        }
    }
    // face holds that a gesture sets and the pose reset gives back (the moods own these numbers otherwise)
    function mouthOpenHold(v) { mouthOpen = v; }
    function mouthCurveHold(v) { mouthCurve = v; }
    function eyeHold(v) { eyeOpen = v; }
    // spin and flip: the whole body turns once (a number that runs 0 to 360)
    property real turn: 0
    NumberAnimation { id: spinAnim; target: root; property: "turn"; from: 0; to: 360; duration: 620; easing.type: Easing.InOutCubic; onFinished: root.turn = 0 }
    property real flipAngle: 0
    NumberAnimation { id: flipAnim; target: root; property: "flipAngle"; from: 0; to: -360; duration: 760; easing.type: Easing.InOutCubic; onFinished: root.flipAngle = 0 }
    property real wink: 0
    SequentialAnimation { id: winkAnim
        NumberAnimation { target: root; property: "wink"; to: 1; duration: 110 }
        PauseAnimation { duration: 450 }
        NumberAnimation { target: root; property: "wink"; to: 0; duration: 160 }
    }
    // little things when it is idle for long: a random gesture now and then (a fidget), and a hello when it appears
    Timer {
        id: fidget
        interval: 14000; running: root.alive && root.mood === "idle" && !root.busyGesture; repeat: true
        onTriggered: {
            interval = 11000 + Math.random() * 16000;
            const g = ["look", "stretch", "scratch", "whistle", "tilt", "wobble", "yawn", "sparkle", "nod", "bounce", "think", "wink"];
            root.play(g[Math.floor(Math.random() * g.length)]);
        }
    }
    onAliveChanged: if (alive) { haveLast = false; wake(); }
    Component.onCompleted: restPose()

    // ------------------------------------------------------------------ drawing
    Item {
        id: stage
        width: 120; height: 132
        scale: root.unit
        transformOrigin: Item.TopLeft

        // the floor shadow (smaller and fainter the higher it hops)
        Rectangle {
            x: 60 + root.bx - width / 2; y: 123
            width: 52 * Math.max(0.35, 1 - root.by / 160); height: 8 * Math.max(0.35, 1 - root.by / 160); radius: height / 2
            color: "#000000"; opacity: 0.22 * Math.max(0.2, 1 - root.by / 140)
        }

        // the left hand (the logo's pale tile)
        Item {
            id: leftHand
            x: root.lx - 13; y: root.ly - 13; width: 26; height: 26
            rotation: root.lr
            scale: root.ls
            Rectangle { anchors.fill: parent; radius: 7; color: Theme.accentSoft; opacity: 0.62 }
            Rectangle { x: 3; y: 3; width: parent.width - 10; height: 4; radius: 2; color: "#ffffff"; opacity: 0.25 }
            // the pointing finger
            Rectangle { x: parent.width - 3; y: parent.height / 2 - 3; width: 14 * root.lf; height: 6; radius: 3; color: Theme.accentSoft; opacity: 0.62 * root.lf }
        }

        // the body: the logo's tall tile
        Item {
            id: bodyItem
            width: 58; height: 86
            x: root.cx - width / 2 + root.bx
            y: 124 - height - root.by
            // squash and stretch keep the volume; the turn and flip are whole-body moves
            transform: [
                Scale { origin.x: 29; origin.y: 86; xScale: (1 - root.sq * 0.6) * (Math.abs(Math.cos(root.turn * Math.PI / 180)) < 0.08 ? 0.08 : Math.abs(Math.cos(root.turn * Math.PI / 180))) ; yScale: (1 + root.sq) * (1 + 0.012 * root.breath) },
                Rotation { origin.x: 29; origin.y: 86; angle: root.tilt + root.flipAngle },
                Translate { x: 0; y: 0 }
            ]

            // the antenna with its ember
            Item {
                id: antenna
                x: 29; y: 1; width: 0; height: 0
                rotation: root.ant
                transformOrigin: Item.Center
                Rectangle { x: -1.2; y: -14; width: 2.4; height: 15; radius: 1.2; color: Theme.muted; opacity: 0.8 }
                Item {
                    x: 0; y: -17
                    Rectangle { x: -11; y: -11; width: 22; height: 22; radius: 11; color: root.ember; opacity: (0.16 + 0.22 * root.flare) * root.emberGlow }
                    Rectangle { x: -4; y: -4; width: 8; height: 8; radius: 4; color: root.ember; opacity: 0.55 + 0.45 * root.emberGlow }
                    Rectangle { x: -1.8; y: -1.8; width: 3.6; height: 3.6; radius: 1.8; color: "#fff6e8"; opacity: 0.8 * root.emberGlow }
                }
            }

            // the shell: rust, lighter at the top where the light is, patina in places
            Rectangle {
                id: shell
                anchors.fill: parent
                radius: 14
                gradient: Gradient {
                    GradientStop { position: 0; color: Qt.lighter(Theme.accent, 1.18) }
                    GradientStop { position: 0.55; color: Theme.accent }
                    GradientStop { position: 1; color: Qt.darker(Theme.accent, 1.38) }
                }
                border.width: 1.2
                border.color: Qt.darker(Theme.accent, 1.55)
                // the rust speckle and the green of old copper
                Repeater {
                    model: [[8, 14, 5, 0], [44, 30, 4, 1], [14, 52, 3, 0], [40, 8, 3, 1], [47, 54, 5, 0], [6, 36, 3, 1]]
                    Rectangle {
                        required property var modelData
                        x: modelData[0]; y: modelData[1]; width: modelData[2]; height: modelData[2] * 0.8; radius: width / 2
                        color: modelData[3] === 1 ? Qt.rgba(0.42, 0.75, 0.62, 1) : Qt.darker(Theme.accent, 1.6)
                        opacity: modelData[3] === 1 ? 0.30 : 0.28
                    }
                }
                // a soft highlight along the top edge
                Rectangle { x: 8; y: 4; width: parent.width - 22; height: 5; radius: 2.5; color: "#ffffff"; opacity: 0.22; rotation: -2 }
                // a color wash (anger, cold)
                Rectangle { anchors.fill: parent; radius: parent.radius; color: root.tint; opacity: root.tintAmount }
            }

            // ---- the face
            Item {
                id: face
                x: 0; y: 0; width: parent.width; height: parent.height
                // the eyes
                Repeater {
                    model: 2
                    Item {
                        id: eye
                        required property int index
                        readonly property bool winking: index === 1 && root.wink > 0.5
                        x: index === 0 ? 8 : 34; y: 18; width: 16; height: 18
                        // sclera
                        Rectangle {
                            id: sclera
                            visible: root.smileEyes < 0.5 && root.cross < 0.5 && root.heartEyes < 0.5 && !eye.winking
                            width: parent.width; height: Math.max(1.6, parent.height * root.eyeOpen * (1 - root.blink) * (root.mood === "confused" ? (index === 0 ? 1.18 : 0.78) : 1))
                            anchors.verticalCenter: parent.verticalCenter
                            radius: Math.min(width / 2, height / 2); color: "#fff7ee"
                            Rectangle {
                                width: 8; height: Math.min(parent.height - 1, 9); radius: width / 2; color: "#2b1a14"
                                x: parent.width / 2 - width / 2 + root.eyeX * 3.2; y: parent.height / 2 - height / 2 + root.eyeY * 2.6
                                Rectangle { x: width * 0.52; y: height * 0.14; width: 3; height: 3; radius: 1.5; color: "#ffffff"; opacity: 0.9; visible: parent.height > 5 }
                            }
                        }
                        // ^ ^ (happy, wink, laughing)
                        Shape {
                            visible: root.smileEyes >= 0.5 && root.heartEyes < 0.5 || eye.winking
                            anchors.fill: parent
                            ShapePath {
                                strokeColor: "#fff1e2"; strokeWidth: 2.8; fillColor: "transparent"; capStyle: ShapePath.RoundCap
                                startX: 2; startY: 12
                                PathQuad { x: 14; y: 12; controlX: 8; controlY: 2 }
                            }
                        }
                        // x x (dizzy)
                        Shape {
                            visible: root.cross >= 0.5
                            anchors.fill: parent
                            ShapePath { strokeColor: "#fff1e2"; strokeWidth: 2.4; capStyle: ShapePath.RoundCap; fillColor: "transparent"; startX: 3; startY: 4; PathLine { x: 13; y: 14 } }
                            ShapePath { strokeColor: "#fff1e2"; strokeWidth: 2.4; capStyle: ShapePath.RoundCap; fillColor: "transparent"; startX: 13; startY: 4; PathLine { x: 3; y: 14 } }
                        }
                        // hearts
                        Text { visible: root.heartEyes >= 0.5; anchors.centerIn: parent; text: "♥"; color: "#ff6b8a"; font.pixelSize: 17 * (1 + 0.12 * Math.sin(Date.now() / 160)) }
                    }
                }
                // the brows
                Repeater {
                    model: 2
                    Rectangle {
                        required property int index
                        x: index === 0 ? 8 : 34; y: 11 - root.browLift - (root.eyeOpen - 1) * 4
                        width: 16; height: 3; radius: 1.5; color: Qt.darker(Theme.accent, 2.1); opacity: 0.85
                        // worried: the outer ends rise; angry (negative): the inner ends drop
                        transform: Rotation { origin.x: 8; origin.y: 1.5; angle: (index === 0 ? -1 : 1) * root.browTilt * 0.7 }
                    }
                }
                // the cheeks
                Repeater {
                    model: 2
                    Rectangle {
                        required property int index
                        width: 10; height: 6; radius: 3
                        x: index === 0 ? 5 : 43; y: 40
                        color: "#ff9a86"; opacity: Math.max(root.smileEyes * 0.5, root.flush * 0.7)
                    }
                }
                // the mouth
                Shape {
                    id: mouth
                    x: face.width / 2 - 9 + root.eyeX * 2; y: 42
                    width: 18; height: 12
                    readonly property real talk: root.speaking ? 0.5 + 0.5 * Math.abs(Math.sin(talkPhase)) : 0
                    property real talkPhase: 0
                    NumberAnimation on talkPhase { running: root.speaking; from: 0; to: 6.2832 * 3; duration: 900; loops: Animation.Infinite }
                    ShapePath {
                        strokeColor: "#fff1e2"; strokeWidth: 2.4; capStyle: ShapePath.RoundCap
                        fillColor: (root.mouthOpen + mouth.talk) > 0.2 ? Qt.rgba(0.30, 0.08, 0.05, 0.92) : "transparent"
                        startX: 1; startY: 3 + (1 - root.mouthCurve) * 2
                        PathQuad { x: mouth.width - 1; y: 3 + (1 - root.mouthCurve) * 2; controlX: mouth.width / 2; controlY: 3 + root.mouthCurve * 8 + (root.mouthOpen + mouth.talk) * 7 }
                        PathQuad { x: 1; y: 3 + (1 - root.mouthCurve) * 2; controlX: mouth.width / 2; controlY: 3 + (root.mouthOpen + mouth.talk) * 2 + (root.mouthCurve > 0 ? 0 : root.mouthCurve * 3) }
                    }
                }
            }

            // the chest: a small panel with the four tiles of the logo; they run round while it thinks or works
            Rectangle {
                x: 10; y: 60; width: 38; height: 20; radius: 6; color: "#1b0f0b"; opacity: 0.42
            }
            Item {
                x: 29 - 13; y: 63
                // the logo: the tall tile and the two small ones
                Rectangle { id: t0; x: 0; y: 0; width: 8; height: 14; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(0) }
                Rectangle { id: t1; x: 10; y: 0; width: 7; height: 6.5; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(1) }
                Rectangle { id: t2; x: 10; y: 7.5; width: 7; height: 6.5; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(2) * 0.6 }
                Rectangle { id: t3; x: 19; y: 0; width: 7; height: 14; radius: 2; color: "#fff1e2"; opacity: root.tileGlow(3) * 0.5 }
            }
        }

        // the right hand (the logo's solid small tile), in front of the body
        Item {
            id: rightHand
            x: root.rx - 13; y: root.ry - 13; width: 26; height: 26
            rotation: root.rr
            scale: root.rs
            Rectangle { anchors.fill: parent; radius: 7; color: Theme.accent; border.width: 1; border.color: Qt.darker(Theme.accent, 1.5) }
            Rectangle { x: 3; y: 3; width: parent.width - 10; height: 4; radius: 2; color: "#ffffff"; opacity: 0.3 }
            // the pointing finger (it lights at the tip)
            Rectangle { x: parent.width - 4; y: parent.height / 2 - 3.5; width: 16 * root.rf; height: 7; radius: 3.5; color: Theme.accent; border.width: 1; border.color: Qt.darker(Theme.accent, 1.5); opacity: root.rf }
            Rectangle { x: parent.width + 11 * root.rf; y: parent.height / 2 - 3; width: 6; height: 6; radius: 3; color: "#fff6e8"; opacity: 0.9 * root.rf }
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
                Rectangle { visible: q.kind === "flake"; x: -2; y: -1.5; width: 4; height: 3; radius: 1; color: Qt.darker(Theme.accent, 1.3) }
                Rectangle { visible: q.kind === "spark"; x: -2.5; y: -2.5; width: 5; height: 5; rotation: 45; radius: 1; color: Theme.warn }
                Text { visible: q.kind === "heart"; anchors.centerIn: parent; text: "♥"; color: "#ff6b8a"; font.pixelSize: 11 }
                Text { visible: q.kind === "z"; anchors.centerIn: parent; text: "z"; color: Theme.muted; font { pixelSize: 12; bold: true } }
                Text { visible: q.kind === "note"; anchors.centerIn: parent; text: "♪"; color: Theme.blue; font.pixelSize: 13 }
                Rectangle { visible: q.kind === "drop"; x: -1.5; y: -2.5; width: 3; height: 5; radius: 1.5; color: Theme.blue }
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
    Timer { id: tilesTick; interval: root.mood === "working" ? 160 : 260; running: root.alive && (root.mood === "working" || root.mood === "thinking"); repeat: true; onTriggered: root.tilePhase = (root.tilePhase + 1) % 4 }

    // it says hello when it shows up: a hop and a wave
    function hello() { play("wave"); }
}
