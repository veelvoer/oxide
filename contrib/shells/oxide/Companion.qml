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
    // the avatar the assistant drew for itself (companion.json "avatar" names it; its manifest is in the avatars folder)
    readonly property string avatarName: cfg.avatar || ""
    property var avatarInfo: ({})
    FileView {
        path: root.avatarName !== "" ? Theme.configDir + "/avatars/" + root.avatarName + ".json" : ""
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: { try { root.avatarInfo = JSON.parse(text()); } catch (e) { root.avatarInfo = ({}); } }
    }
    onAvatarNameChanged: if (avatarName === "") avatarInfo = ({})
    function saveCfg(patch) {
        const next = Object.assign({}, root.cfg, patch);
        root.cfg = next;
        cfgFile.setText(JSON.stringify(next, null, 2));
    }

    // the body's color: companion.json "color" ("#rrggbb" or a color name; empty = the theme's accent). Changing it changes nothing else.
    readonly property color bodyColor: {
        const c = cfg.color ? Qt.color(String(cfg.color)) : null;
        return c && c.valid ? c : Theme.accent;
    }
    readonly property color bodySoft: cfg.color && bodyColor !== Theme.accent ? Qt.lighter(bodyColor, 1.3) : Theme.accentSoft

    // ------------------------------------------------------------------ what it is doing
    property string cue: ""              // a mood from the assistant (companion tool) or an event, for a moment
    property bool listening: false
    property bool speaking: false
    property bool sleepy: false
    property real lastActivity: Date.now()
    function poke() { lastActivity = Date.now(); if (sleepy) { sleepy = false; body.blinkNow(); } }
    readonly property bool toolRunning: {
        for (let i = ai.messages.count - 1; i >= 0; i--) { const m = ai.messages.get(i); if (m.kind === "tool") return m.status === "running" || m.status === "confirm" || m.status === "ask"; if (m.kind === "user") break; }
        return false;
    }
    readonly property bool confirming: confirmIndex >= 0
    readonly property int confirmIndex: {
        for (let i = ai.messages.count - 1; i >= 0; i--) { const m = ai.messages.get(i); if (m.kind === "tool" && (m.status === "confirm" || m.status === "ask")) return i; if (m.kind === "user") break; }
        return -1;
    }
    readonly property string mood: cue !== "" ? cue : listening ? "listening" : confirming ? "confused" : ai.busy ? (toolRunning ? "working" : "thinking") : sleepy ? "sleeping" : "idle"
    Timer { id: cueTimer; onTriggered: root.cue = "" }
    // ------------------------------------------------------------------ physics: grab any part of it
    // Under the mouse it is a real body: a tile (mass, moment of inertia) that hangs from the point you grab and swings, is thrown
    // when you let go, falls with gravity, bounces off the screen's edges and floor, and then rights itself (a little gyro) and
    // stands up. Its hands are on arms of a fixed length: grab one and the arm pulls the body after it.
    property bool dyn: false               // the body is under physics (held, thrown, falling)
    property real vx: 0
    property real vy: 0
    property real ang: 0                   // radians, the body's turn about its middle
    property real angv: 0
    property int grabPart: 0               // 0 nothing, 1 body, 2 left hand, 3 right hand, 4 antenna
    property real glx: 0                   // where on the body it is held (the body's own frame, px)
    property real gly: 0
    property real mx: 0                    // the mouse (window coordinates)
    property real my: 0
    property real limp: 0                  // seconds it stays limp after being let go
    property real calm: 0
    readonly property real gravity: 2300
    function normAng(a) { return a - 2 * Math.PI * Math.round(a / (2 * Math.PI)); }
    function torsoX() { return wx + 60 * unit; }
    function torsoY() { return wy + 81 * unit; }
    // a point of the 120 x 132 box (stage units) in window coordinates, with the body's turn
    function stageToWorld(sx, sy) {
        const tx = torsoX(), ty = torsoY(), ca = Math.cos(ang), sa = Math.sin(ang);
        const dx = wx + sx * unit - tx, dy = wy + sy * unit - ty;
        return [tx + ca * dx - sa * dy, ty + sa * dx + ca * dy];
    }
    // which part is under (x, y): [part, local x, local y]
    function hitPart(x, y) {
        const u = unit, tx = torsoX(), ty = torsoY(), ca = Math.cos(ang), sa = Math.sin(ang);
        const rp = stageToWorld(body.rx, body.ry), lp = stageToWorld(body.lx, body.ly);
        if (Math.hypot(x - rp[0], y - rp[1]) < 17 * u) return [3, 0, 0];
        if (Math.hypot(x - lp[0], y - lp[1]) < 17 * u) return [2, 0, 0];
        const tip = stageToWorld(60 + body.bx, 14 - body.by);
        if (Math.hypot(x - tip[0], y - tip[1]) < 15 * u) return [4, 0, -67 * u];
        const dx = x - tx, dy = y - ty;
        const lx = ca * dx + sa * dy, ly = -sa * dx + ca * dy;
        const as = body.avatarScale; if (Math.abs(lx) <= 31 * u * Math.max(1, as) && ly >= -45 * u * Math.max(1, as) && ly <= 45 * u) return [1, lx, ly];
        return [0, 0, 0];
    }
    function startGrab(h, x, y) {
        // a grab in the middle of a walk keeps its momentum
        if (!dyn) { vx = wvx; vy = wvy; angv = 0; ang = 0; }
        wvx = 0; wvy = 0; onArrive = null;
        dyn = true; calm = 0; limp = 0;
        grabPart = h[0]; glx = h[1]; gly = h[2]; mx = x; my = y;
        body.grabSide = h[0] === 2 ? "l" : h[0] === 3 ? "r" : "";
        body.cancelGesture();
    }
    function endGrab() {
        grabPart = 0; body.grabSide = "";
        limp = 0.5;
    }
    function finishDyn() {
        dyn = false; ang = 0; angv = 0; vx = 0; vy = 0; wvx = 0; wvy = 0; leanV = 0;
        px = wx; py = wy;
        homeX = (wx + bw / 2) / win.width; homeY = (wy + bh) / win.height;
        saveCfg({ homeX: homeX, homeY: homeY });
        body.play("nod");
    }
    FrameAnimation {
        running: root.shown && root.dyn
        onTriggered: root.dynStep(Math.min(frameTime, 0.033))
    }
    function dynStep(dt) {
        const u = unit, W = 58 * u, H = 86 * u, I = (W * W + H * H) / 12;
        const n = 4, h = dt / n;
        const left = 6, right = win.width - 6, top = 6, floorY = win.height - 6;
        let tx = torsoX(), ty = torsoY();
        let bottom = -1e9, hardest = 0;
        for (let s = 0; s < n; s++) {
            const ca = Math.cos(ang), sa = Math.sin(ang);
            let ax = 0, ay = gravity, alpha = 0;
            if (grabPart === 1 || grabPart === 4) {
                // a spring-damper between the point you hold and the mouse: it hangs from that point, swings, and follows
                const rx = ca * glx - sa * gly, ry = sa * glx + ca * gly;
                const pvx = vx - angv * ry, pvy = vy + angv * rx;
                const fx = 1100 * (mx - (tx + rx)) - 45 * pvx, fy = 1100 * (my - (ty + ry)) - 45 * pvy;
                ax += fx; ay += fy; alpha += (rx * fy - ry * fx) / I;
            } else if (grabPart === 2 || grabPart === 3) {
                // an arm has a length: past it, it pulls the shoulder (and so the whole body) toward the hand
                const side = grabPart === 2 ? -1 : 1, sx = side * 22 * u, sy = -4 * u;
                const rx = ca * sx - sa * sy, ry = sa * sx + ca * sy;
                const dx = mx - (tx + rx), dy = my - (ty + ry), d = Math.hypot(dx, dy), L = 56 * u;
                if (d > L) {
                    const nx = dx / d, ny = dy / d;
                    const along = (vx - angv * ry) * nx + (vy + angv * rx) * ny;
                    const f = 1000 * (d - L) - 42 * along;
                    ax += f * nx; ay += f * ny; alpha += (rx * f * ny - ry * f * nx) / I;
                }
            }
            // after a release it is limp for a moment, then its gyro rights it
            if (grabPart === 0 && limp <= 0) alpha += -70 * normAng(ang) - 11 * angv;
            const lin = grabPart ? 0.8 : 0.22, angd = grabPart ? 3.2 : 1.1;
            vx += (ax - vx * lin) * h; vy += (ay - vy * lin) * h; angv += (alpha - angv * angd) * h;
            tx += vx * h; ty += vy * h; ang += angv * h;
            // the screen's edges and floor: corners against walls, with an impulse at the contact (bounce and friction)
            const ca2 = Math.cos(ang), sa2 = Math.sin(ang);
            bottom = -1e9;
            for (const c of [[-W / 2, -H / 2], [W / 2, -H / 2], [W / 2, H / 2], [-W / 2, H / 2]]) {
                const rx = ca2 * c[0] - sa2 * c[1], ry = sa2 * c[0] + ca2 * c[1];
                const cxw = tx + rx, cyw = ty + ry;
                bottom = Math.max(bottom, cyw);
                let nx = 0, ny = 0, pen = 0;
                if (cyw > floorY) { ny = -1; pen = cyw - floorY; }
                else if (cyw < top) { ny = 1; pen = top - cyw; }
                else if (cxw < left) { nx = 1; pen = left - cxw; }
                else if (cxw > right) { nx = -1; pen = cxw - right; }
                if (pen > 0) {
                    tx += nx * pen; ty += ny * pen;
                    const vrx = vx - angv * ry, vry = vy + angv * rx;
                    const vn = vrx * nx + vry * ny;
                    if (vn < 0) {
                        const e = -vn > 220 ? 0.32 : 0;            // it bounces when it hits hard, rests when it does not
                        const rn = rx * ny - ry * nx;
                        const j = -(1 + e) * vn / (1 + rn * rn / I);
                        vx += j * nx; vy += j * ny; angv += (rx * j * ny - ry * j * nx) / I;
                        const tnx = -ny, tny = nx, vt = vrx * tnx + vry * tny, rt = rx * tny - ry * tnx;
                        const jt = Math.max(-0.55 * j, Math.min(0.55 * j, -vt / (1 + rt * rt / I)));
                        vx += jt * tnx; vy += jt * tny; angv += (rx * jt * tny - ry * jt * tnx) / I;
                        hardest = Math.max(hardest, j);
                    }
                }
            }
        }
        if (hardest > 200) body.bumped(Math.min(1, hardest / 900));
        if (limp > 0) limp = Math.max(0, limp - dt);
        wx = tx - 60 * u; wy = ty - 81 * u;
        leanV = 0;
        // the hand that is held goes where the mouse is (in the box's own coordinates)
        if (grabPart === 2 || grabPart === 3) {
            const ca = Math.cos(ang), sa = Math.sin(ang), dx = mx - tx, dy = my - ty;
            body.grabX = (60 * u + ca * dx + sa * dy) / u; body.grabY = (81 * u - sa * dx + ca * dy) / u;
        }
        // standing again: upright, still, on the floor
        if (grabPart === 0 && limp <= 0 && Math.abs(normAng(ang)) < 0.07 && Math.abs(angv) < 0.6 && Math.hypot(vx, vy) < 30 && bottom >= floorY - 2) {
            calm += dt;
            if (calm > 0.3) finishDyn();
        } else calm = 0;
    }

    // ------------------------------------------------------------------ showing what it does (it costs nothing: it only watches its own tool calls)
    // Where the bar's buttons are comes from a small file the bar writes. When the assistant works with something that has a
    // button (volume, brightness, a new app, a reminder), the mascot walks to that button and presses it, like you would.
    property var uiMap: ({ items: [] })
    FileView {
        path: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/oxide-ui-" + (root.screenObj ? root.screenObj.name : "") + ".json"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: { try { root.uiMap = JSON.parse(text()); } catch (e) { } }
    }
    readonly property var demoMap: ({
        volume: { el: "status", fn: "toggleControl" }, brightness: { el: "status", fn: "toggleControl" }, media: { el: "media", fn: "" },
        open_app: { el: "launcher", fn: "toggleLauncher" }, reminder: { el: "bell", fn: "toggleNotifications" }, notify: { el: "bell", fn: "toggleNotifications" },
        system_info: { el: "memory", fn: "" }, clipboard: { el: "clipboard", fn: "toggleClipboard" }
    })
    Timer { id: closeMenus; interval: 1800; onTriggered: Quickshell.execDetached(["oxide-ctl", "ipc", "shell", "closeMenus"]) }
    function demo(name) {
        if (cfg.showActions === false || !shown || spotOn || dyn || grabPart !== 0) return;
        const d = demoMap[name]; if (!d) return;
        const it = (uiMap.items || []).find(i => i.id === d.el); if (!it) return;
        pointAtRect({ x: it.x - 2, y: it.y - 2, w: it.w + 4, h: it.h + 4 }, 2800, false, () => {
            if (d.fn) { Quickshell.execDetached(["oxide-ctl", "ipc", "shell", d.fn]); closeMenus.restart(); }
        });
    }
    Connections {
        target: root.ai.messages
        function onRowsInserted(parent, first, last) {
            for (let i = first; i <= last; i++) { const m = root.ai.messages.get(i); if (m && m.kind === "tool" && !sketch.open) root.demo(m.name); if (m && m.kind === "user") root.asked(); }
        }
    }
    // when nothing is going on it takes a stroll: onto a window's edge, into a corner, back, with a small gesture
    Timer {
        id: wanderTimer
        interval: 30000; repeat: true
        running: root.shown && root.cfg.wander !== false && !root.sleepy && !root.dyn && Theme.motionScale > 0
        onTriggered: {
            interval = 25000 + Math.random() * 50000;
            if (root.ai.busy || root.listening || input.open || root.bubbleText !== "" || root.spotOn || sketch.open || moveTimer.running || root.grabPart !== 0 || root.panelIds.length > 0 || Date.now() - root.lastActivity < 15000) return;
            root.wander();
        }
    }
    function wander() {
        const W = win.width, H = win.height;
        const f = OxideState.windows.find(w => w.focused);
        const o = OxideState.outputs.find(o => o.name === (win.screen ? win.screen.name : "")) || OxideState.outputs[0];
        let x, y;
        if (f && f.geometry && o && Math.random() < 0.6) {
            // it sits on the top edge of the focused window
            const gx = f.geometry[0] - o.x, gy = f.geometry[1] - o.y;
            x = gx + 30 + Math.random() * Math.max(10, f.geometry[2] - bw - 60); y = gy - bh * 0.78;
        } else { x = 20 + Math.random() * (W - bw - 40); y = H * (0.55 + Math.random() * 0.4) - bh; }
        placeAt(x, y, false);
        const gs = ["look", "stretch", "whistle", "sip", "think", "scratch", "yawn", "sideeye", "knuckles", "watch", "crossed"];
        onArrive = () => { body.play(gs[Math.floor(Math.random() * gs.length)]); wanderBack.restart(); };
    }
    Timer { id: wanderBack; interval: 9000; onTriggered: { if (!root.dyn && root.grabPart === 0 && !root.spotOn) root.place(root.homeX, root.homeY); } }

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
    property var pressThen: null
    Timer { id: pressTimer; interval: 520; onTriggered: { body.jump(150); body.fx("spark", 3, 60 + 52, 70); const f = root.pressThen; root.pressThen = null; if (f) f(); } }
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
    function pointAtRect(r, holdMs, dim, then) {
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
            // a press: a little hop, a spark where the finger is, then whatever the press does
            if (then) { pressThen = then; pressTimer.restart(); }
        };
        if (Math.hypot(st[0] - wx, st[1] - wy) < 6) aim(); else onArrive = aim;
    }
    function stopPointing() {
        unpoint.stop(); spotOn = false; onArrive = null; body.stopPoint();
        // and back to where it lives
        if (!dyn) place(homeX, homeY);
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
        running: root.shown && !root.dyn && (Math.abs(root.px - root.wx) > 0.4 || Math.abs(root.py - root.wy) > 0.4 || Math.abs(root.wvx) + Math.abs(root.wvy) > 2)
        onTriggered: root.walkStep(frameTime)
    }
    function walkStep(dt) {
        dt = Math.min(dt, 0.033);
        const dx = px - wx, dy = py - wy, dist = Math.hypot(dx, dy);
        // it speeds up, walks at a pace that fits the distance, and slows down smoothly so it stops where it meant to
        // (behind the pen it is quick on its feet)
        const pen = sketch.open && sketch.drawing;
        const want = pen ? Math.min(1500, dist * 13) : Math.min(dist > 320 ? 700 : 480, dist * 5.2);
        const a = 1 - Math.exp(-dt * (pen ? 26 : 9));
        wvx += ((dist > 0.01 ? dx / dist * want : 0) - wvx) * a;
        wvy += ((dist > 0.01 ? dy / dist * want : 0) - wvy) * a;
        wx += wvx * dt; wy += wvy * dt;
        const speed = Math.hypot(wvx, wvy);
        stepAcc += speed * dt;
        if (speed > 60 && stepAcc > 36) { stepAcc = 0; if (!pen) body.stepOnce(speed); }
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
    onShownChanged: { if (shown) { sleepy = false; place(homeX, homeY, true); entrance.restart(); input.open = false; } else if (sketch.open) sketch.close(); }
    Connections { target: win; function onWidthChanged() { if (root.shown) root.place(root.homeX, root.homeY, true); } function onHeightChanged() { if (root.shown) root.place(root.homeX, root.homeY, true); } }
    // the character follows the screen you are working on
    onScreenObjChanged: if (shown) place(homeX, homeY, true)

    // ------------------------------------------------------------------ the overlay
    PanelWindow {
        id: win
        screen: root.screenObj
        visible: root.shown || figure.appear > 0.02
        color: "transparent"
        anchors { top: true; bottom: true; left: true; right: true }
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "oxide-companion"
        WlrLayershell.keyboardFocus: root.shown && (input.open) ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None
        // only the character, its bubble and its menus take clicks; the desktop below stays yours
        mask: Region { item: bubbleHit; regions: [Region { item: inputHit }, Region { item: menuHit }, Region { item: charHit }, Region { item: boardHit }, Region { item: boardBarHit }] }
        // what takes clicks: the shape of each part while it is shown, nothing while it is not
        Item { id: bubbleHit; x: bubble.x; y: bubble.y; width: bubble.visible && bubble.opacity > 0.3 ? bubble.width : 0; height: bubble.visible && bubble.opacity > 0.3 ? bubble.height : 0 }
        Item { id: inputHit; x: input.x; y: input.y; width: input.open ? input.width : 0; height: input.open ? input.height : 0 }
        Item { id: charHit; x: root.wx - 60 * root.unit; y: root.wy - 50 * root.unit; width: root.shown ? 240 * root.unit : 0; height: root.shown ? 230 * root.unit : 0 }
        Item { id: boardHit; x: sketch.cardItem.x; y: sketch.cardItem.y; width: sketch.open && !sketch.onScreen ? sketch.cardItem.width : 0; height: sketch.open && !sketch.onScreen ? sketch.cardItem.height : 0 }
        Item { id: boardBarHit; x: sketch.barItem.x; y: sketch.barItem.y; width: sketch.open && sketch.onScreen ? sketch.barItem.width : 0; height: sketch.open && sketch.onScreen ? sketch.barItem.height : 0 }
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
                SequentialAnimation on t { running: root.spotOn && Theme.motionScale > 0; loops: Animation.Infinite; NumberAnimation { to: 1; duration: 700 * Theme.motionScale; easing.type: Easing.InOutSine } NumberAnimation { to: 0; duration: 700 * Theme.motionScale; easing.type: Easing.InOutSine } }
            }
            Rectangle {
                x: root.spotX - 4; y: root.spotY - 4; width: root.spotW + 8; height: root.spotH + 8; radius: 12
                color: Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.07)
                border.width: 3; border.color: Theme.accent
            }
        }

        // ---- its drawing board: it stands at it and draws while it explains
        Sketch {
            id: sketch
            anchors.fill: parent
            voice: root.voiceReplies
            speaking: root.speaking
            status: root.ai.busy && !playing && note === "" ? (root.statusText !== "" ? root.statusText : "Thinking…") : ""
            lag: drawing ? Math.hypot(root.px - root.wx, root.py - root.wy) / (90 * root.unit) : 0
            held: root.dyn || root.grabPart !== 0 || root.toBoard
            onStepStarted: s => root.teach(s)
            onStepDrawn: s => root.explain(s)
            onEnded: { body.play("nod"); if (root.lastWords !== "") { note = root.lastWords; root.lastWords = ""; } }
            onTipXChanged: root.followPen()
            onTipYChanged: root.followPen()
            onHeldChanged: root.followPen()
            onLagChanged: if (lag < 1.2) root.toBoard = false
            onPlayingChanged: if (!playing) root.stopSpeaking()
            onOpenChanged: if (!open) { root.stopSpeaking(); root.toBoard = false; root.bubbleText = ""; root.lastWords = ""; root.stopPointing(); }
            onAskRequested: { playing = false; menu.open = false; input.open = true; input.focusField(); }
            onVoiceToggled: { const on = !root.voiceReplies; root.saveCfg({ voiceReplies: on }); if (on && playing && step && step.say) root.speak(step.say); else root.stopSpeaking(); }
        }

        // ---- the character
        Item {
            id: figure
            width: body.width; height: body.height
            // the position is simulated (root.walkStep, root.dynStep): it walks, or it is held, thrown and falls
            x: root.wx
            y: root.wy
            // it pops in and out: it grows from its feet (one moving value)
            property real appear: root.shown ? 1 : 0
            Behavior on appear { NumberAnimation { duration: root.shown ? Theme.spatial : Theme.normal; easing.type: root.shown ? Theme.spatialType : Easing.OutCubic; easing.overshoot: 1.2 } }
            transform: [
                Scale { origin.x: figure.width / 2; origin.y: figure.height; xScale: (0.6 + 0.4 * figure.appear) * root.stuntScale; yScale: (0.6 + 0.4 * figure.appear) * root.stuntScale },
                Rotation { origin.x: 60 * root.unit; origin.y: 81 * root.unit; angle: root.ang * 180 / Math.PI }
            ]

            CompanionBody {
                id: body
                unit: root.unit
                active: root.shown
                mood: root.mood
                bodyColor: root.bodyColor
                bodySoft: root.bodySoft
                avatar: root.avatarName
                avatarInfo: root.avatarInfo
                music: !!Sys.player && !!Sys.player.isPlaying
                speaking: root.speaking
                lean: root.leanV
                opacity: root.sleepy ? 0.82 : 1
                Behavior on opacity { NumberAnimation { duration: Theme.slow } }
            }
        }

        // ---- grabbing: any part (body, either hand, the antenna); a click without a pull is a click
        MouseArea {
            id: grabArea
            x: root.wx - 60 * root.unit; y: root.wy - 50 * root.unit; width: 240 * root.unit; height: 230 * root.unit
            visible: root.shown
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            cursorShape: root.grabPart !== 0 ? Qt.ClosedHandCursor : Qt.OpenHandCursor
            property real downX: 0
            property real downY: 0
            property real downTime: 0
            property bool pulled: false
            property bool rightDown: false
            onPressed: m => {
                const p = mapToItem(win.contentItem, m.x, m.y);
                const h = root.hitPart(p.x, p.y);
                if (h[0] === 0) { m.accepted = false; return; }
                root.poke();
                downX = p.x; downY = p.y; downTime = Date.now(); pulled = false; rightDown = m.button === Qt.RightButton;
                if (!rightDown) root.startGrab(h, p.x, p.y);
            }
            onPositionChanged: m => {
                const p = mapToItem(win.contentItem, m.x, m.y);
                if (pressed) {
                    if (Math.hypot(p.x - downX, p.y - downY) > 6) pulled = true;
                    root.mx = p.x; root.my = p.y;
                } else {
                    // the eyes follow the pointer while it is near
                    body.lookX = Math.max(-1, Math.min(1, (p.x - root.torsoX()) / (90 * root.unit)));
                    body.lookY = Math.max(-1, Math.min(1, (p.y - root.torsoY()) / (90 * root.unit)));
                }
            }
            onExited: { body.lookX = 0; body.lookY = 0; }
            onReleased: m => {
                if (rightDown) { if (!pulled) { menu.open = !menu.open; } return; }
                root.endGrab();
                if (!pulled && Date.now() - downTime < 400) {
                    root.poke();
                    menu.open = false;
                    if (root.listening) { root.stopListening(); return; }
                    input.open = !input.open;
                    if (input.open) input.focusField();
                }
            }
            onDoubleClicked: { root.setCue("happy", 1800); input.open = false; }
        }

        // ---- the bubble: what it says (it stays until you close it or say something else), what it is doing, a question for you
        Rectangle {
            id: bubble
            readonly property bool toLeft: figure.x > win.width / 2           // it opens toward the middle of the screen
            readonly property string line: root.bubbleText
            readonly property real maxW: Math.min(640, Math.max(360, win.width * 0.38))
            visible: root.shown && opacity > 0.01
            opacity: root.confirming || (!sketch.open && (root.bubbleText !== "" || root.statusText !== "")) ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
            // as wide as the text wants on one line, up to a wide cap (a hidden copy without wrapping measures it)
            width: Math.min(maxW, Math.max(140, Math.max(probe.implicitWidth, probeStatus.implicitWidth * 0.8, root.confirming ? 300 : 0) + 40))
            height: flick.height + 24
            radius: Theme.rPop
            color: Theme.surface
            border.color: root.confirming ? Theme.alpha(Theme.warn, 0.7) : Theme.line
            x: toLeft ? Math.max(8, figure.x - width + body.width * 0.2) : Math.min(win.width - width - 8, figure.x + body.width * 0.8)
            // above the character, and above the box you type in while that is open
            y: Math.max(8, (input.open ? input.y - 10 : figure.y + 10) - height)
            // it grows out of the character
            transformOrigin: toLeft ? Item.BottomRight : Item.BottomLeft
            scale: 0.9 + 0.1 * opacity
            Txt { id: probe; visible: false; text: root.bubbleText; font.pixelSize: Theme.textBody; wrapMode: Text.NoWrap }
            Txt { id: probeStatus; visible: false; text: root.statusText; font.pixelSize: Theme.textSmall; wrapMode: Text.NoWrap }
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
                    Txt { visible: root.bubbleText !== ""; width: parent.width; text: root.bubbleText; wrapMode: Text.Wrap; font.pixelSize: Theme.textBody; lineHeight: 1.18; textFormat: Text.PlainText }
                    Txt { visible: root.statusText !== "" && !root.confirming; width: parent.width; text: root.statusText; color: Theme.muted; font.pixelSize: Theme.textSmall; elide: Text.ElideRight }
                    // permission question
                    Column {
                        visible: root.confirming; width: parent.width; spacing: 8
                        Txt { width: parent.width; wrapMode: Text.Wrap; font { pixelSize: Theme.textSmall; family: Theme.mono }
                            text: root.confirmIndex >= 0 ? root.ai.messages.get(root.confirmIndex).summary : "" }
                        AIAsk {
                            readonly property var m: root.confirmIndex >= 0 ? root.ai.messages.get(root.confirmIndex) : null
                            visible: !!m && m.status === "ask"
                            width: parent.width; typing: false
                            options: visible ? m.options : ""
                            onAnswered: t => root.ai.answer(m.tid, t)
                            onSkipped: root.ai.answer(m.tid, null)
                            onWantsKeyboard: Quickshell.execDetached(["oxide-ctl", "ipc", "ai", "toggle"])
                        }
                        Row { spacing: 8
                            visible: root.confirmIndex >= 0 && root.ai.messages.get(root.confirmIndex).status === "confirm"
                            Chip { label: "Allow"; icon: "check"; on: true; onClicked: root.ai.confirm(root.ai.messages.get(root.confirmIndex).tid, true) }
                            Chip { visible: root.confirmIndex >= 0 && root.ai.messages.get(root.confirmIndex).all; label: "All"; onClicked: root.ai.confirm(root.ai.messages.get(root.confirmIndex).tid, true, true) }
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
                PressArea { id: closeMa; tip: "Close"; onActivated: { root.bubbleText = ""; root.bubbleActions = []; root.poke(); } }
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
            width: Theme.fit(360); height: Theme.fit(46); radius: height / 2
            color: Theme.surface; border.color: Theme.alpha(Theme.accent, 0.55)
            x: Math.max(8, Math.min(win.width - width - 8, figure.x + body.width / 2 - width / 2))
            y: Math.max(8, figure.y - height - 8)
            scale: 0.92 + 0.08 * opacity
            transformOrigin: Item.Bottom
            onOpenChanged: if (open) { field.text = ""; field.forceActiveFocus(); root.poke(); }
            TextInput {
                id: field
                x: 18; width: parent.width - 18 - 84; anchors.verticalCenter: parent.verticalCenter
                color: Theme.text; font { family: Theme.sans; pixelSize: Theme.textBody }
                selectionColor: Theme.alpha(Theme.accent, 0.5); clip: true
                activeFocusOnTab: true
                Keys.onEscapePressed: input.open = false
                Keys.onReturnPressed: root.submit(text)
                Txt { visible: field.text === ""; text: "Ask me, or tell me what to do"; color: Theme.muted; anchors.verticalCenter: parent.verticalCenter }
            }
            Row {
                anchors.right: parent.right; anchors.rightMargin: 8; anchors.verticalCenter: parent.verticalCenter; spacing: 2
                IconButton { icon: "microphone"; tip: "Speak"; tint: root.listening ? Theme.accent : Theme.muted; onClicked: root.listen() }
                IconButton { icon: "send"; tip: "Send"; tint: field.text !== "" ? Theme.accent : Theme.muted; onClicked: root.submit(field.text) }
            }
        }

        // ---- its menu
        Rectangle {
            id: menu
            property bool open: false
            visible: root.shown && opacity > 0.01
            opacity: open ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Theme.fast } }
            width: Theme.fit(220); height: items.implicitHeight + 12; radius: Theme.rBox
            color: Theme.surface; border.color: Theme.line
            x: Math.max(8, Math.min(win.width - width - 8, figure.x + body.width / 2 - width / 2))
            y: Math.max(8, figure.y - height - 6)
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
                        width: items.width; height: Theme.fit(32); radius: Theme.rControl
                        color: mm.containsMouse ? Theme.raised : "transparent"
                        Txt { x: 10; anchors.verticalCenter: parent.verticalCenter; text: modelData.label; font.pixelSize: Theme.textLabel }
                        PressArea { id: mm; onActivated: { menu.open = false; root.menuAct(modelData.act); } }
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
        PauseAnimation { duration: 1100 * Theme.motionScale }
        ScriptAction { script: { body.blinkNow(); if (!sketch.open) { input.open = true; input.focusField(); } } }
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
        case "show": return "Making a panel…";
        case "draw": return "Getting the pen…";
        case "volume": return "Setting the volume…";
        case "oxide_config": return "Changing a setting…";
        case "screenshot": return "Looking at the screen…";
        default: return ai.label(name, input).slice(0, 60) + "…";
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
            if (sketch.open) {
                // at the board its words stand under the drawing: now, or after the last step
                sketch.questionDone();
                if (reply === "") return;
                if (root.drew && !sketch.finished) { root.lastWords = reply; return; }
                sketch.note = reply;
                if (root.voiceReplies) root.speak(reply);
                return;
            }
            root.bubbleText = reply;
            if (reply !== "") { root.setCue("happy", 1500); hideBubble.stop(); }
            if (reply !== "" && root.voiceReplies && (byVoice || root.cfg.voiceAlways)) root.speak(reply);
        }
        function onSketch(spec) { root.takeBoard(spec); }
        function onFailed(message) { if (sketch.open) { sketch.questionDone(); sketch.playing = false; sketch.note = message; } root.setCue("confused", 3000); body.play("shrug"); root.bubbleText = message; hideBubble.stop(); }
        function onPanel(spec) { root.showPanel(spec); }
        function onCompanionCue(c) {
            if (!root.shown) root.shown = true;
            if (c.mood) root.setCue(c.mood, c.mood === "sleeping" ? 4000 : 3500);
            if (c.say) { root.bubbleText = c.say; hideBubble.stop(); if (root.voiceReplies) root.speak(c.say); }
            if (c.go && !sketch.open) root.goTo(c.go);
            if (c.gesture) body.play(c.gesture);
            if (c.point && !sketch.open) root.pointTarget(c.point);
            if (c.point === false && !sketch.open) root.stopPointing();
            if (c.moves && c.moves.length > 0) root.perform(c.moves);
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

    // ------------------------------------------------------------------ free moves: the assistant puts a performance together (the `companion` tool's `moves`)
    property var moveQueue: []
    property int landing: 0
    property real stuntScale: 1
    Behavior on stuntScale { NumberAnimation { duration: 260 * Theme.motionScale; easing.type: Easing.OutBack } }
    Timer { id: moveTimer; onTriggered: root.nextMove() }
    function perform(list) {
        if (!shown) shown = true;
        poke(); input.open = false; menu.open = false;
        if (spotOn) stopPointing();
        moveQueue = list.slice(0, 30);
        nextMove();
    }
    function nextMove() {
        if (moveQueue.length === 0) { stuntScale = 1; return; }
        // it lands before the next one
        if (body.by > 3 && landing < 60) { landing += 1; moveTimer.interval = 50; moveTimer.restart(); return; }
        landing = 0;
        const m = moveQueue[0];
        moveQueue = moveQueue.slice(1);
        let ms = 300;
        try { ms = doMove(m) || 300; } catch (e) { console.warn("move: " + e); }
        moveTimer.interval = Math.max(30, Math.min(10000, ms));
        moveTimer.restart();
    }
    function doMove(m) {
        const n = v => (typeof v === "number" && isFinite(v) ? v : 0);
        switch (m.do) {
        case "flip": case "spin": case "jump": case "hop": case "rotate": case "shake": case "pose": return body.stunt(m);
        case "gesture": body.play(String(m.name)); return n(m.ms) || 1800;
        case "say": {
            const t = String(m.text || "").slice(0, 300);
            bubbleText = t; hideBubble.stop();
            if (voiceReplies && t !== "") speak(t);
            return 500 + t.length * 45;
        }
        case "mood": { const ms = Math.max(300, Math.min(8000, n(m.ms) || 2500)); setCue(String(m.mood), ms); return ms; }
        case "wait": return Math.max(0, Math.min(8000, n(m.ms)));
        case "walk": {
            if (typeof m.to === "string") goTo(m.to);
            else if (typeof m.x === "number" && typeof m.y === "number") place(Math.max(0.03, Math.min(0.97, m.x)), Math.max(0.1, Math.min(0.97, m.y)));
            else placeAt(px + n(m.dx), py + n(m.dy), false);
            return Math.hypot(px - wx, py - wy) / 420 * 1000 + 300;
        }
        case "grow": stuntScale = Math.max(0.4, Math.min(2.5, n(m.scale) || 1)); return Math.max(300, Math.min(6000, n(m.ms) || 800));
        case "burst": body.fx(["spark", "heart", "note", "puff", "flake", "drop"].indexOf(m.kind) >= 0 ? m.kind : "spark", Math.max(1, Math.min(30, Math.round(n(m.count) || 8))), 60, 50); return 600;
        }
        return 100;
    }

    // ------------------------------------------------------------------ at the drawing board (Sketch.qml): the teacher
    property bool drew: false              // this request put something on the board
    property bool toBoard: false           // on its way to where the pen starts
    property string lastWords: ""          // its answer, for when the drawing is done
    Timer { id: toBoardMax; interval: 2500; onTriggered: root.toBoard = false }
    Binding { target: root.ai; property: "boardNote"; value: !sketch.open ? "" : "your drawing" + (sketch.title !== "" ? " \"" + sketch.title + "\"" : "") + " is open " + (sketch.onScreen ? "on the screen" : "on the board") + ", step " + (sketch.index + 1) + " of " + sketch.steps.length + (sketch.finished ? " (all shown)" : "") + (sketch.step && sketch.step.say ? ": \"" + sketch.step.say.slice(0, 200) + "\"" : "") }
    function asked() { drew = false; lastWords = ""; if (sketch.open) sketch.question(); }
    function takeBoard(spec) {
        if (!shown) shown = true;
        poke();
        if (spec.close) { sketch.close(); return; }
        drew = true; input.open = false; menu.open = false; bubbleText = ""; bubbleActions = [];
        unpoint.stop(); spotOn = false;
        sketch.load(spec);
    }
    // a step begins: walk to where the pen starts, say the words
    function teach(s) {
        poke(); cue = "";
        if (sketch.drawing) { followPen(); toBoard = Math.hypot(px - wx, py - wy) > 110 * unit && Theme.motionScale > 0; if (toBoard) toBoardMax.restart(); }
        if (s.say && voiceReplies) speak(s.say); else stopSpeaking();
    }
    // it stands to the right of the pen, so that what it writes stays in view
    function followPen() {
        if (!sketch.open || !sketch.drawing || dyn || grabPart !== 0) return;
        onArrive = null;
        placeAt(sketch.tipX + 16 * unit, sketch.tipY - 40 * unit, false);
        holdPen();
    }
    onWxChanged: holdPen()
    onWyChanged: holdPen()
    function holdPen() {
        if (!sketch.open || !sketch.drawing || dyn || grabPart !== 0) return;
        body.drawAt((sketch.tipX + 15 - wx) / unit, (sketch.tipY - 19 - wy) / unit);
    }
    // the drawing of a step is there: out of the way, and a hand towards what it is about
    function explain(s) {
        body.stopPoint();
        const r = sketch.boardRect, st = sketch.onScreen ? [wx + 40 * unit, wy + 20 * unit] : standSpot({ x: r.x, y: r.y, w: r.width, h: r.height });
        const b = typeof s.point === "string" ? sketch.boxOf(s.point) : null, p = b ? { x: b.x + b.w / 2, y: b.y + b.h / 2 } : s.point && s.point.x !== undefined ? sketch.toWindow(s.point.x, s.point.y) : null;
        placeAt(st[0], st[1], false);
        onArrive = () => { if (sketch.drawing) return; if (p) body.pointAt((p.x - wx) / unit, (p.y - wy) / unit); else if (s.gesture) body.play(s.gesture); };
    }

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
            const left = figure.x > win.width / 2;
            const pos = Object.assign({}, panelPos);
            const colW = 356;
            pos[spec.id] = { x: Math.max(12, Math.min(win.width - colW, left ? figure.x - (k % 3 + 1) * colW + 24 : figure.x + body.width + 16 + (k % 3) * colW)), y: Math.max(40, figure.y + body.height - 440 - Math.floor(k / 3) * 40) };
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
            // the window covers the screen and only the card takes clicks: dragging moves the card inside the window, so it stays
            // exactly under the mouse (moving a small window around with margins lagged a frame behind the pointer)
            anchors { top: true; bottom: true; left: true; right: true }
            mask: Region { item: card }
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "oxide-companion-panel"
            CompanionPanel {
                id: card
                Component.onCompleted: {
                    const p = root.panelPos[pw.modelData] || { x: 100, y: 100 };
                    x = Math.round(Math.max(8, Math.min(p.x, win.width - width - 8)));
                    y = Math.round(Math.max(40, Math.min(p.y, win.height - height - 8)));
                }
                spec: pw.spec
                stats: root.stats
                history: root.hist
                tasks: root.tasks
                onCloseRequested: root.closePanel(pw.modelData)
                onAsk: text => root.ai.send(text, false)
                onToggleTask: i => { const t = root.tasks.slice(); t[i] = Object.assign({}, t[i], { done: !t[i].done }); root.tasks = t; tasksFile.setText(JSON.stringify(t, null, 2)); }
                onFinished: label => { root.setCue("happy", 4000); root.bubbleText = label + " is done"; hideBubble.interval = 8000; hideBubble.restart(); Quickshell.execDetached(["notify-send", "-a", "Oxide", label, "Time is up"]); }
                // moving the card moves its window (margins), not a drawn copy
                onMoved: { const p = Object.assign({}, root.panelPos); p[pw.modelData] = { x: card.x, y: card.y }; root.panelPos = p; }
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
        return full || ai.busy || listening || input.open || sketch.open || (Date.now() - lastBubble < 180000) || bubbleText !== "";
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
            if (root.lastWindows >= 0 && root.shown && !root.sleepy && root.mood === "idle") { body.blinkNow(); const f = OxideState.windows.find(w => w.focused); if (f && root.screenObj) { const cx = f.geometry[0] + f.geometry[2] / 2 - root.screenObj.x; body.gx = Math.max(-1, Math.min(1, (cx - figure.x) / 600)); glanceBack.restart(); } }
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
        function draw(spec: string): void { let v; try { v = JSON.parse(spec); } catch (e) { return; } root.takeBoard(v); }
        function board(what: string): void { if (what === "next") sketch.next(); else if (what === "back") sketch.back(); else if (what === "pause") sketch.toggle(); else if (what === "again") sketch.again(); else if (what === "close") sketch.close(); }
        function unpoint(): void { root.stopPointing(); }
        function mood(name: string): void { root.shown = true; if (name === "idle") root.cue = ""; else root.setCue(name, 60000); }
    }
}
