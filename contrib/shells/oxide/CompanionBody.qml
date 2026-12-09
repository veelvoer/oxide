// The mascot: an expressive blob, soft and wavy, in green, with a dark screen for a face (one tall eye, one round eye, a small smile),
// an antenna with a status light and two small round hands that float next to it, trail behind when it moves, point, clap and hold
// things. The humor is in the timing (an eye roll, a sigh, a slow clap).
// Everything is drawn with plain shapes (no images), so it follows the theme and costs nothing while it is still.
//
// Physics: the body, the antenna and both hands are springs (a hop has gravity and a short squash on landing; moving the
// character makes the hands lag and the body lean; flakes fall). The simulation only runs while something moves; a
// still mascot draws no frames.
//
// Mood: "idle" | "thinking" | "listening" | "working" | "happy" | "confused" | "sleeping", each with its own ambient motion.
// Gestures: play("shrug") ... see `gestureNames`; pointAt(x, y) in stage coordinates (120 x 132 units); step(speed) while walking.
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
    property color ember: ({ idle: "#84FFFF", thinking: Theme.warn, listening: Theme.blue, working: "#84FFFF", happy: Theme.good, confused: Theme.warn, sleeping: Theme.muted })[mood]
    property real emberGlow: ({ idle: 0.55, thinking: 0.9, listening: 0.9, working: 0.8, happy: 1, confused: 0.7, sleeping: 0.12 })[mood]
    property color tint: "transparent" // a color wash on the body (anger red, cold blue)
    property real tintAmount: 0
    // what the hands hold: "" | "cup" | "lens" | "book" | "mic"
    property string prop: ""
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
    // springs: stiffness and damping per part (well damped: it has weight, it does not wobble like jelly)
    property real handK: 190
    property real handC: 15
    property bool moving: false
    // a hand held by the mouse: which ("l" / "r" / "") and where (stage units); the arm limits how far it comes
    property string grabSide: ""
    property real grabX: 0
    property real grabY: 0
    onGrabSideChanged: wake()
    // a hard knock (hitting the floor or a wall): a squash, flakes and a startled face
    function bumped(k) { if (!rigid) blobKick(0, 520 * k); sqv -= 2 * k; fx("flake", Math.round(2 + 4 * k), 60 + bx, 100); if (k > 0.5) { fx("bang", 1, 60, 10); } }

    // where the whole thing was last time (the character is dragged and walked around by the shell)
    property real lastSX: 0
    property real lastSY: 0
    property bool haveLast: false
    property real lastExv: 0
    property real lastEyv: 0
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
        const lastEx = lastExv, lastEy = lastEyv; lastExv = ex; lastEyv = ey;
        if (Math.abs(ex) + Math.abs(ey) > 0.01) {
            busy = true;
            tiltv += ex * 16;
            // the slime lags behind a push of the whole window (not while Companion.qml feeds it the real motion)
            if (!rigid) blobKick(-(ex - lastEx) / Math.max(dt, 0.004) * 0.35, -(ey - lastEy) / Math.max(dt, 0.004) * 0.35);
            antv += -ex * 8;
            lx -= ex * 0.5; ly -= ey * 0.5; rx -= ex * 0.5; ry -= ey * 0.5;
            lvx -= ex * 4; rvx -= ex * 4;
        }
        // gravity and the floor
        if (by > 0 || bvy !== 0) {
            bvy -= 3300 * dt;
            by += bvy * dt;
            if (by <= 0) {
                if (bvy < -190) {
                    sqv -= Math.min(5, -bvy / 280);          // a short squash when it lands
                    blobKick(0, -bvy * 0.7);
                    flakes(Math.min(4, Math.round(-bvy / 340)), 0.9);
                    bvy = -bvy * 0.12;
                    by = 0.001;
                } else { bvy = 0; by = 0; }
            }
            busy = true;
        }
        let r = spring(sq, sqv, tsq, 300, 17, dt); sq = Math.max(-0.3, Math.min(0.3, r[0])); sqv = r[1];
        r = spring(tilt, tiltv, ttilt + lean * 4, 230, 16, dt); tilt = r[0]; tiltv = r[1];
        r = spring(bx, bvx, tbx, 170, 15, dt); bx = r[0]; bvx = r[1];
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

    // ------------------------------------------------------------------ small pieces of life
    property real blink: 0
    function blinkNow() { blinkAnim.restart(); }
    SequentialAnimation { id: blinkAnim
        NumberAnimation { target: root; property: "blink"; to: 1; duration: 70; easing.type: Easing.OutCubic }
        NumberAnimation { target: root; property: "blink"; to: 0; duration: 130; easing.type: Easing.OutCubic }
    }
    function hopNow() { jump(420); }
    function shake() { play("no"); }
    function jump(v) { blobKick(0, v * 0.45); bvy = v; by = Math.max(by, 0.01); sqv += 3; wake(); }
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
    // the status light flickers: a quick random flare, only while it is awake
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
    // Every step only sets targets; the springs above do the moving, so every gesture has weight and settles by itself.
    property bool busyGesture: false
    property var queue: []
    property string current: ""
    Timer { id: seq; onTriggered: root.nextStep() }
    function nextStep() {
        if (queue.length === 0) { busyGesture = false; current = ""; restPose(); return; }
        const s = queue.shift();
        s.fn();
        wake();
        seq.interval = Math.max(1, queue.length > 0 ? queue[0].t - s.t : 260);
        seq.restart();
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
    function handL(x, y, turn, sc, finger) { tlx = x; tly = y; tlr = turn || 0; tls = sc === undefined ? 1 : sc; tlf = finger || 0; }
    function handR(x, y, turn, sc, finger) { trx = x; tryy = y; trr = turn || 0; trs = sc === undefined ? 1 : sc; trf = finger || 0; }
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
    onMoodChanged: { if (busyGesture && !pointing) cancelGesture(); applyMood(); wake(); }
    // working: the hands tap on an invisible keyboard; thinking: a hand goes to the chin now and then
    property int tapSide: 0
    Timer {
        interval: 130; running: root.alive && root.mood === "working" && !root.busyGesture; repeat: true
        onTriggered: {
            root.tapSide = 1 - root.tapSide;
            if (root.tapSide === 0) { root.handL(-24, 40 + Math.random() * 4, 0, 1); root.handR(24, 32, 0, 1); } else { root.handR(24, 40 + Math.random() * 4, 0, 1); root.handL(-24, 32, 0, 1); }
            root.wake();
        }
    }
    Timer {
        interval: 2600; running: root.alive && root.mood === "thinking" && !root.busyGesture; repeat: true
        onTriggered: { root.handR(16 + Math.random() * 14, -14 - Math.random() * 10, -50 + Math.random() * 20, 1); root.gx = (Math.random() - 0.5); root.wake(); }
    }
    // the sleeper breathes out now and then
    Timer { interval: 2300; running: root.alive && root.asleep; repeat: true; onTriggered: root.fx("z", 1, 18, -8) }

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
        "nervous", "surprised", "tilt", "wink", "drumroll", "sneeze"
    ]
    function play(name) {
        pointing = false; aim = 0;
        // a new gesture starts from a clean face (the last one may have been cut short)
        cross = 0; tintAmount = 0; turn = 0; flipAngle = 0; gx = 0; gy = 0; tbx = 0; prop = "";
        bindFace();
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
            run([[0, () => { tsq = -0.12; R(40, 18, 0, 1); L(-40, 18); }], [150, () => { tsq = 0; jump(400); spinAnim.restart(); R(60, -10, -30, 1.08); L(-60, -10, 30, 1.08); }], [950, () => {}]], name); break;
        case "flip":
            run([[0, () => { tsq = -0.22; R(36, 18); L(-36, 18); }], [150, () => { tsq = 0.08; jump(650); flipAnim.restart(); R(34, -10, -60, 1); L(-34, -10, 60, 1); }], [1000, () => { tsq = 0; }], [1300, () => {}]], name); break;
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
        default: restPose();
        }
    }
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
    // little things when it is idle for long: a random gesture now and then (a fidget)
    Timer {
        id: fidget
        interval: 14000; running: root.alive && root.mood === "idle" && !root.busyGesture; repeat: true
        onTriggered: {
            interval = 11000 + Math.random() * 16000;
            const g = ["look", "stretch", "scratch", "whistle", "tilt", "yawn", "nod", "sideeye", "eyeroll", "sigh", "knuckles", "watch", "crossed", "think", "sip", "deadpan"];
            root.play(g[Math.floor(Math.random() * g.length)]);
        }
    }
    onAliveChanged: if (alive) { haveLast = false; wake(); }
    Component.onCompleted: { restPose(); blobInit(); }
    function hello() { play("wave"); }

    // ------------------------------------------------------------------ the soft body (slime)
    // The outline is a ring of points that are really simulated (stage units, the origin is the middle of the blob): each one is
    // pulled back to its place in the resting shape by a spring and smoothed with its neighbours, and the ring keeps its volume
    // (an inner pressure), so pushing it flat makes it bulge out to the sides, and a pull makes a stretch that the rest follows.
    // The window's rigid motion (dragging, falling, bouncing, see Companion.qml) reaches the points as inertia: the body is
    // stopped, the slime is not, so it splats; or it is dragged and the slime trails behind.
    readonly property int nPts: 28
    property real gAccX: 0             // the pull on a free point in the body's frame (gravity minus the body's own acceleration)
    property real gAccY: 2300
    property var planes: null          // walls and floor in the body's frame: [[nx, ny, d], ...] (points may not pass n.p = d); null: the floor
    property bool rigid: false         // Companion.qml moves it (held, thrown, falling) and feeds gAcc and planes itself
    property bool softGrab: false      // held by the mouse at (sgx, sgy) of the body, the mouse is at (smx, smy), pulling within sgSigma
    property real sgx: 0
    property real sgy: 0
    property real smx: 0
    property real smy: 0
    property real sgSigma: 18
    // tuning: stiffness of the shape, smoothing, damping, pressure, how much of the inertia the slime feels, how hard the grab pulls
    property real kShape: 55
    property real kSmooth: 50
    property real cDamp: 3.0
    property real kPress: 9000
    property real gFeel: 0.2
    property real kGrab: 190
    property var sim: null
    property string blobPathDyn: ""
    property real faceX: 0
    property real faceY: 0
    property real faceSX: 1
    property real faceSY: 1
    property real topX: 37
    property real topY: 0
    property real topRot: 0
    property bool landed: false        // set by Companion.qml: the body lies on the floor (held and thrown ones are not)
    property bool softAwake: true
    property real quiet: 0
    property real slump: 0             // 0 standing up round .. 1 lying about as a puddle (when it rests on the floor)
    readonly property real halfBox: 37

    function blobInit() {
        const n = nPts, a = { x: new Float64Array(n), y: new Float64Array(n), vx: new Float64Array(n), vy: new Float64Array(n), rx: new Float64Array(n), ry: new Float64Array(n), bx: new Float64Array(n), by: new Float64Array(n), a0: 0 };
        for (let i = 0; i < n; i++) {
            const th = -Math.PI / 2 + i * 2 * Math.PI / n;
            const r = 37.5 * (1 + 0.045 * Math.sin(3 * th + 0.6) + 0.03 * Math.sin(5 * th + 2.0));
            a.rx[i] = r * Math.cos(th); a.ry[i] = r * Math.sin(th);
            a.x[i] = a.rx[i]; a.y[i] = a.ry[i]; a.bx[i] = a.rx[i]; a.by[i] = a.ry[i];
        }
        a.a0 = polyArea(a.rx, a.ry);
        sim = a;
        blobPaint();
    }
    function polyArea(xs, ys) {
        let A = 0; const n = xs.length;
        for (let i = 0; i < n; i++) { const j = (i + 1) % n; A += xs[i] * ys[j] - xs[j] * ys[i]; }
        return Math.abs(A) / 2;
    }
    // a push on the whole slime (a landing, a jump, a shove): (dvx, dvy) is how fast it moves against the body, px/s
    function blobKick(dvx, dvy) {
        if (!sim) return;
        for (let i = 0; i < nPts; i++) { sim.vx[i] += dvx; sim.vy[i] += dvy; }
        wakeSoft();
    }
    function wakeSoft() { quiet = 0; softAwake = true; }

    function blobStep(dt) {
        const s = sim; if (!s) return;
        dt = Math.min(dt, 0.033);
        const n = nPts, sub = dt > 0.02 ? 4 : 3, h = dt / sub;
        const pl = planes || [[0, 1, 35.6 + by]];
        let maxV = 0;
        // resting on the floor it slumps: wide and low with a flat base and a soft dome, like slime does; up in the air or held it is round
        const onFloor = !softGrab && (rigid ? false : by < 0.5);
        const target = onFloor || (rigid && !softGrab && landed) ? 1 : 0;
        slump += (target - slump) * Math.min(1, dt * (target > slump ? 1.4 : 5));
        const sl = slump, wide = 1 + 0.2 * sl, bot = 35.6;
        let lowest = -1e9;
        for (let i = 0; i < n; i++) { const yy = s.by[i] * (s.by[i] > 0 ? 1 - 0.34 * sl : 1 - 0.18 * sl); lowest = Math.max(lowest, yy); s.ry[i] = yy; s.rx[i] = s.bx[i] * (wide + (s.by[i] > 0 ? 0.08 * sl : 0)); }
        for (let i = 0; i < n; i++) s.ry[i] += bot - lowest;
        s.a0 = polyArea(s.rx, s.ry);
        // where on the outline it is held: the grab point pushed out to the rim (held in the middle: it pulls all of it)
        const gl = Math.hypot(sgx, sgy), gUniform = gl < 12, gpx = gUniform ? 0 : sgx * 35.5 / gl, gpy = gUniform ? 0 : sgy * 35.5 / gl;
        for (let k = 0; k < sub; k++) {
            const A = Math.max(1, polyArea(s.x, s.y));
            const press = Math.max(-1.2, Math.min(2.5, s.a0 / A - 1)) * kPress;
            for (let i = 0; i < n; i++) {
                const ip = (i + n - 1) % n, inx = (i + 1) % n;
                let fx = kShape * (s.rx[i] - s.x[i]) + kSmooth * (s.x[ip] + s.x[inx] - 2 * s.x[i]) - cDamp * s.vx[i] + gAccX * gFeel;
                let fy = kShape * (s.ry[i] - s.y[i]) + kSmooth * (s.y[ip] + s.y[inx] - 2 * s.y[i]) - cDamp * s.vy[i] + gAccY * gFeel;
                const tx = s.x[inx] - s.x[ip], ty = s.y[inx] - s.y[ip], tl = Math.hypot(tx, ty) || 1;
                fx += (ty / tl) * press; fy += (-tx / tl) * press;
                if (softGrab) {
                    // the points near where it is held follow the mouse: held at the side, that side stretches out; held in the middle, all of it
                    const dx = s.rx[i] - gpx, dy = s.ry[i] - gpy;
                    const w = gUniform ? 0.4 : Math.exp(-(dx * dx + dy * dy) / (2 * sgSigma * sgSigma));
                    fx += w * kGrab * (s.rx[i] + (smx - sgx) * 2.0 - s.x[i]) - w * 7 * s.vx[i];
                    fy += w * kGrab * (s.ry[i] + (smy - sgy) * 2.0 - s.y[i]) - w * 7 * s.vy[i];
                }
                s.vx[i] += fx * h; s.vy[i] += fy * h;
            }
            for (let i = 0; i < n; i++) { s.x[i] += s.vx[i] * h; s.y[i] += s.vy[i] * h; }
            // walls and floor: a point cannot go through, it stays on it (slime sticks) and the rest bulges
            for (const q of pl) {
                for (let i = 0; i < n; i++) {
                    const pen = q[0] * s.x[i] + q[1] * s.y[i] - q[2];
                    if (pen > 0) {
                        s.x[i] -= q[0] * pen; s.y[i] -= q[1] * pen;
                        const vn = s.vx[i] * q[0] + s.vy[i] * q[1];
                        if (vn > 0) { s.vx[i] -= vn * q[0]; s.vy[i] -= vn * q[1]; }
                        s.vx[i] *= 0.9; s.vy[i] *= 0.9;
                    }
                }
            }
        }
        for (let i = 0; i < n; i++) maxV = Math.max(maxV, Math.abs(s.vx[i]) + Math.abs(s.vy[i]));
        blobPaint();
        if (softGrab || rigid || maxV > 3 || Math.abs(target - slump) > 0.01) quiet = 0; else { quiet += dt; if (quiet > 0.4) softAwake = false; }
    }

    // the outline as a smooth closed curve through the points (Catmull-Rom as Beziers), the face and the antenna ride on it
    function blobPaint() {
        const s = sim, n = nPts, o = halfBox;
        let d = "M " + (s.x[0] + o).toFixed(2) + " " + (s.y[0] + o).toFixed(2);
        let sx = 0, sy = 0, minx = 1e9, maxx = -1e9, miny = 1e9, maxy = -1e9;
        for (let i = 0; i < n; i++) {
            const p0 = (i + n - 1) % n, p1 = i, p2 = (i + 1) % n, p3 = (i + 2) % n;
            const c1x = s.x[p1] + (s.x[p2] - s.x[p0]) / 6, c1y = s.y[p1] + (s.y[p2] - s.y[p0]) / 6;
            const c2x = s.x[p2] - (s.x[p3] - s.x[p1]) / 6, c2y = s.y[p2] - (s.y[p3] - s.y[p1]) / 6;
            d += " C " + (c1x + o).toFixed(2) + " " + (c1y + o).toFixed(2) + " " + (c2x + o).toFixed(2) + " " + (c2y + o).toFixed(2) + " " + (s.x[p2] + o).toFixed(2) + " " + (s.y[p2] + o).toFixed(2);
            sx += s.x[i]; sy += s.y[i];
            if (s.x[i] < minx) minx = s.x[i]; if (s.x[i] > maxx) maxx = s.x[i];
            if (s.y[i] < miny) miny = s.y[i]; if (s.y[i] > maxy) maxy = s.y[i];
        }
        blobPathDyn = d + " Z";
        // the face sits where the middle of the slime is, and is squeezed and stretched with it
        faceX = sx / n * 0.9; faceY = sy / n * 0.9;
        faceSX = Math.max(0.55, Math.min(1.5, (maxx - minx) / 71)); faceSY = Math.max(0.55, Math.min(1.5, (maxy - miny) / 71));
        topX = s.x[0] + o; topY = s.y[0] + o;
        topRot = Math.atan2(s.y[1] - s.y[n - 1], s.x[1] - s.x[n - 1]) * 180 / Math.PI;
    }
    FrameAnimation {
        running: root.alive && (root.softAwake || root.softGrab || root.rigid)
        onTriggered: root.blobStep(frameTime)
    }

    // ------------------------------------------------------------------ drawing
    readonly property color visorColor: "#131712"
    readonly property color blobColor: "#95D977"
    readonly property string blobPath: "M64 18 C72 18 76 23 84 21 C92 19 98 25 98 33 C98 41 105 44 107 52 C109 60 104 66 107 74 C110 82 105 90 97 93 C89 96 88 104 80 107 C72 110 66 105 58 107 C50 109 44 103 38 97 C32 91 24 91 21 83 C18 75 23 68 21 60 C19 52 24 45 29 38 C34 31 35 23 43 21 C51 19 56 18 64 18 Z"
    Item {
        id: stage
        width: 120; height: 132
        scale: root.unit
        transformOrigin: Item.TopLeft

        // the floor shadow (smaller and fainter the higher it hops)
        Rectangle {
            visible: !root.rigid
            x: 60 + root.bx - width / 2; y: 123
            width: 52 * Math.max(0.35, 1 - root.by / 160); height: 8 * Math.max(0.35, 1 - root.by / 160); radius: height / 2
            color: "#000000"; opacity: 0.25 * Math.max(0.2, 1 - root.by / 140)
        }

        // the left hand: a small blob of the same green
        Item {
            id: leftHand
            x: root.lx - 12; y: root.ly - 12; width: 24; height: 24
            rotation: root.lr
            scale: root.ls
            Rectangle { anchors.fill: parent; radius: width / 2; color: Qt.darker(root.blobColor, 1.1) }
            Rectangle { x: 5; y: 4; width: 8; height: 4; radius: 2; color: "#ffffff"; opacity: 0.25 }
            Rectangle { x: parent.width - 4; y: parent.height / 2 - 3; width: 13 * root.lf; height: 6; radius: 3; color: Qt.darker(root.blobColor, 1.1); opacity: root.lf }
            // a book
            Rectangle { visible: root.prop === "book"; x: -4; y: -14; width: 30; height: 22; radius: 2; color: Qt.darker(Theme.blue, 1.6); border.width: 1; border.color: Qt.lighter(Theme.blue, 1.2)
                Rectangle { x: 14; y: 2; width: 1.5; height: 18; color: Qt.lighter(Theme.blue, 1.3); opacity: 0.6 } }
        }

        // the body: an expressive blob (a soft, wavy outline) with a dark screen for a face, and an antenna with a light
        Item {
            id: bodyItem
            width: 74; height: 74
            x: root.cx - width / 2 + root.bx
            y: 124 - height - root.by
            // squash and stretch keep the volume; the turn and flip are whole-body moves
            transform: [
                Scale { origin.x: 37; origin.y: 74; xScale: (1 - root.sq * 0.6) * Math.max(0.08, Math.abs(Math.cos(root.turn * Math.PI / 180))); yScale: (1 + root.sq) * (1 + 0.01 * root.breath) },
                Rotation { origin.x: 37; origin.y: 74; angle: root.tilt + root.flipAngle }
            ]

            // the antenna: a curl of a stalk with a light on the end (it lags and overshoots, see `ant`)
            Item {
                id: antenna
                x: root.topX; y: root.topY + 1; width: 0; height: 0
                rotation: root.ant + root.topRot
                Shape {
                    preferredRendererType: Shape.CurveRenderer
                    ShapePath {
                        strokeColor: "#80CBC4"; strokeWidth: 4; fillColor: "transparent"; capStyle: ShapePath.RoundCap
                        startX: 0; startY: -4.8
                        PathCubic { x: 11.2; y: -4.8; control1X: 0; control1Y: -11.2; control2X: 9.6; control2Y: -11.2 }
                    }
                }
                Item {
                    x: 12; y: -4.8
                    Rectangle { x: -9; y: -9; width: 18; height: 18; radius: 9; color: root.ember; opacity: (0.14 + 0.2 * root.flare) * root.emberGlow }
                    Rectangle { x: -4.5; y: -4.5; width: 9; height: 9; radius: 4.5; color: root.ember; opacity: 0.75 + 0.25 * root.emberGlow }
                }
            }

            // the blob: the simulated outline
            Shape {
                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer
                ShapePath { fillColor: root.blobColor; strokeWidth: -1; PathSvg { path: root.blobPathDyn } }
                ShapePath { fillColor: Qt.rgba(root.tint.r, root.tint.g, root.tint.b, root.tintAmount); strokeWidth: -1; PathSvg { path: root.blobPathDyn } }
            }

            // ---- the face: a dark screen with light eyes (one tall, one round) and a small smile
            Rectangle {
                id: visor
                x: 13 + root.faceX; y: 19.4 + root.faceY; width: 48; height: 35.2; radius: 17.6
                color: root.visorColor
                transform: Scale { origin.x: 24; origin.y: 17.6; xScale: root.faceSX; yScale: root.faceSY }

                Repeater {
                    model: 2
                    Item {
                        id: eye
                        required property int index
                        readonly property bool winking: index === 1 && root.wink > 0.5
                        readonly property real lid: index === 0 ? root.lidL : root.lidR
                        width: index === 0 ? 10.4 : 12; height: index === 0 ? 15.2 : 12
                        x: (index === 0 ? 13.6 : 34.4) - width / 2 + root.eyeX * 2.4
                        y: (index === 0 ? 14.4 : 15.2) - height / 2 + root.eyeY * 1.7
                        // the glow around
                        Rectangle { visible: root.smileEyes < 0.5 && root.cross < 0.5 && !eye.winking; x: -3; y: -3; width: parent.width + 6; height: parent.height + 6; radius: width / 2; color: root.ember; opacity: 0.1 * root.emberGlow + 0.04 }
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
                                radius: Math.min(width, height) / 2
                                color: Qt.lighter(root.ember, 1.5)
                                Rectangle { x: width * 0.25; y: 1.5; width: 3; height: 2.4; radius: 1.2; color: "#ffffff"; opacity: 0.55; visible: parent.height > 7 }
                            }
                            // the lid: a slab of screen that slides down over the eye, slanted by lidTilt (angry / worried)
                            Rectangle {
                                width: eye.width + 8; height: eye.height; x: -4
                                y: -eye.height + eye.lid * eye.height
                                color: root.visorColor
                                transformOrigin: Item.Center
                                rotation: (eye.index === 0 ? 1 : -1) * root.lidTilt
                            }
                        }
                        // ^ ^ (happy, wink, laughing)
                        Shape {
                            visible: (root.smileEyes >= 0.5 && root.cross < 0.5) || eye.winking
                            anchors.fill: parent
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath {
                                strokeColor: Qt.lighter(root.ember, 1.25); strokeWidth: 2.6; fillColor: "transparent"; capStyle: ShapePath.RoundCap
                                startX: 1; startY: eye.height * 0.7
                                PathQuad { x: eye.width - 1; y: eye.height * 0.7; controlX: eye.width / 2; controlY: eye.height * 0.05 }
                            }
                        }
                        // x x (dizzy)
                        Shape {
                            visible: root.cross >= 0.5
                            anchors.fill: parent
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath { strokeColor: Qt.lighter(root.ember, 1.25); strokeWidth: 2.2; capStyle: ShapePath.RoundCap; fillColor: "transparent"; startX: 2; startY: eye.height * 0.22; PathLine { x: eye.width - 2; y: eye.height * 0.78 } }
                            ShapePath { strokeColor: Qt.lighter(root.ember, 1.25); strokeWidth: 2.2; capStyle: ShapePath.RoundCap; fillColor: "transparent"; startX: eye.width - 2; startY: eye.height * 0.22; PathLine { x: 2; y: eye.height * 0.78 } }
                        }
                    }
                }
                // the mouth: a soft line (a smirk when one corner is higher)
                Shape {
                    id: mouth
                    x: visor.width / 2 - 9 + root.eyeX * 1.6; y: 21
                    width: 18; height: 10
                    preferredRendererType: Shape.CurveRenderer
                    readonly property real talk: root.speaking ? 0.5 + 0.5 * Math.abs(Math.sin(talkPhase)) : 0
                    property real talkPhase: 0
                    NumberAnimation on talkPhase { running: root.speaking; from: 0; to: 6.2832 * 3; duration: 900; loops: Animation.Infinite }
                    ShapePath {
                        strokeColor: Qt.lighter(root.ember, 1.15); strokeWidth: 2.8; capStyle: ShapePath.RoundCap
                        fillColor: (root.mouthOpen + mouth.talk) > 0.25 ? Qt.rgba(root.ember.r, root.ember.g, root.ember.b, 0.25) : "transparent"
                        startX: 2; startY: 3 + (1 - root.mouthCurve) * 1.6 + root.smirk * 1.8
                        PathQuad { x: mouth.width - 2; y: 3 + (1 - root.mouthCurve) * 1.6 - root.smirk * 1.8; controlX: mouth.width / 2; controlY: 3 + root.mouthCurve * 5 + (root.mouthOpen + mouth.talk) * 6 }
                        PathQuad { x: 2; y: 3 + (1 - root.mouthCurve) * 1.6 + root.smirk * 1.8; controlX: mouth.width / 2; controlY: 3 + (root.mouthOpen + mouth.talk) * 2 + (root.mouthCurve > 0 ? 0 : root.mouthCurve * 2) }
                    }
                }
            }
        }

        // the right hand (the logo's solid small tile), in front of the body
        Item {
            id: rightHand
            x: root.rx - 12; y: root.ry - 12; width: 24; height: 24
            rotation: root.rr
            scale: root.rs
            Rectangle { anchors.fill: parent; radius: width / 2; color: root.blobColor }
            Rectangle { x: 5; y: 4; width: 8; height: 4; radius: 2; color: "#ffffff"; opacity: 0.3 }
            // the pointing finger (it lights at the tip)
            Rectangle { x: parent.width - 4; y: parent.height / 2 - 3.5; width: 16 * root.rf; height: 7; radius: 3.5; color: root.blobColor; opacity: root.rf }
            Rectangle { x: parent.width + 11 * root.rf; y: parent.height / 2 - 3; width: 6; height: 6; radius: 3; color: Qt.lighter(root.ember, 1.5); opacity: 0.9 * root.rf }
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
                Rectangle { visible: q.kind === "flake"; x: -2; y: -1.5; width: 4; height: 3; radius: 1; color: Qt.darker(root.blobColor, 1.3) }
                Rectangle { visible: q.kind === "spark"; x: -2.5; y: -2.5; width: 5; height: 5; rotation: 45; radius: 1; color: Theme.warn }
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
    Timer { id: tilesTick; interval: root.mood === "working" ? 160 : 260; running: root.alive && (root.mood === "working" || root.mood === "thinking"); repeat: true; onTriggered: root.tilePhase = (root.tilePhase + 1) % 4 }
}
