.pragma library
.import "PenFont.js" as PenFont
// The mascot's pen: turns the shapes of a lesson into the strokes a hand would make. A stroke is
//   {p: [x, y, x, y, ...], w: width, c: colour name, id, under: behind the ink, seed, type: "font" for text without pen letters}
// in board units: the page is 1000 wide; `ctx` = {w, h, sy, texts: [boxes], shapes: {id: box}, n}. sy scales places up and down:
// 1 on the board; on the bare screen y runs 0..1000 over the height, and sy brings that to the units of the width.

function newCtx(w, h, sy) { return { w: w, h: h, sy: sy || 1, texts: [], shapes: {}, n: 1 }; }

// ---------------------------------------------------------------- a hand is not a ruler
function hash(n) { const s = Math.sin(n * 127.1 + 311.7) * 43758.5453; return s - Math.floor(s); }
function noise(x, seed) {
    const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f);
    return (hash(i + seed * 57.3) * (1 - u) + hash(i + 1 + seed * 57.3) * u) * 2 - 1;
}
function lengthOf(p) { let l = 0; for (let i = 2; i < p.length; i += 2) l += Math.hypot(p[i] - p[i - 2], p[i + 1] - p[i - 1]); return l; }
// small steps, and a slow drift away from the exact line
function human(p, seed, amp) {
    const len = lengthOf(p), a = amp !== undefined ? amp : Math.min(2.6, 0.5 + len * 0.006), out = [], step = Math.max(10, len / 500);
    let s = 0;
    const put = (x, y) => out.push(x + a * noise(s / 62, seed), y + a * noise(s / 62 + 40, seed + 9));
    put(p[0], p[1]);
    for (let i = 2; i < p.length; i += 2) {
        const dx = p[i] - p[i - 2], dy = p[i + 1] - p[i - 1], d = Math.hypot(dx, dy), n = Math.max(1, Math.min(60, Math.ceil(d / step)));
        for (let k = 1; k <= n; k++) { s += d / n; put(p[i - 2] + dx * k / n, p[i - 1] + dy * k / n); }
    }
    return out;
}
function smooth(pts) {
    if (pts.length < 3) return [].concat(...pts);
    const closed = Math.hypot(pts[0][0] - pts[pts.length - 1][0], pts[0][1] - pts[pts.length - 1][1]) < 1, n = pts.length, out = [pts[0][0], pts[0][1]];
    for (let i = 0; i < n - 1; i++) {
        const a = i ? pts[i - 1] : closed ? pts[n - 2] : pts[0], b = pts[i], c = pts[i + 1], d = i + 2 < n ? pts[i + 2] : closed ? pts[1] : pts[n - 1];
        const steps = Math.max(2, Math.min(24, Math.ceil(Math.hypot(c[0] - b[0], c[1] - b[1]) / 8)));
        for (let k = 1; k <= steps; k++) {
            const t = k / steps, q = j => 0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t * t * t);
            out.push(q(0), q(1));
        }
    }
    return out;
}

// ---------------------------------------------------------------- SVG path data -> lines
// nothing a drawing needs is further away than this, and no path needs more points than this (a runaway number or a huge path must
// not hold up the whole desktop)
const LIMIT = 6000, MAXPTS = 5000;
function pathLines(d) {
    const t = String(d).match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) || [], out = [];
    let i = 0, c = "", x = 0, y = 0, sx = 0, sy = 0, px = 0, py = 0, last = "", cur = null;
    const num = () => { const v = parseFloat(t[i++]); return isFinite(v) ? Math.max(-LIMIT, Math.min(LIMIT, v)) : 0; };
    let made = 0;
    const to = (nx, ny) => {
        nx = Math.max(-LIMIT, Math.min(LIMIT, nx)); ny = Math.max(-LIMIT, Math.min(LIMIT, ny));
        if (!cur) { cur = [x, y]; out.push(cur); }
        if (made++ < MAXPTS) cur.push(nx, ny);
        x = nx; y = ny;
    };
    const cubic = (x1, y1, x2, y2, x3, y3) => {
        const x0 = x, y0 = y, n = Math.max(4, Math.min(40, Math.ceil((Math.hypot(x1 - x0, y1 - y0) + Math.hypot(x2 - x1, y2 - y1) + Math.hypot(x3 - x2, y3 - y2)) / 9)));
        for (let k = 1; k <= n; k++) { const u = k / n, v = 1 - u; to(v * v * v * x0 + 3 * v * v * u * x1 + 3 * v * u * u * x2 + u * u * u * x3, v * v * v * y0 + 3 * v * v * u * y1 + 3 * v * u * u * y2 + u * u * u * y3); }
        px = x2; py = y2;
    };
    const arc = (rx, ry, rot, large, sweep, ex, ey) => {
        rx = Math.min(LIMIT, Math.abs(rx)); ry = Math.min(LIMIT, Math.abs(ry)); if (!rx || !ry) { to(ex, ey); return; }
        const f = rot * Math.PI / 180, cf = Math.cos(f), sf = Math.sin(f), dx = (x - ex) / 2, dy = (y - ey) / 2;
        const a = cf * dx + sf * dy, b = -sf * dx + cf * dy, l = a * a / (rx * rx) + b * b / (ry * ry);
        if (l > 1) { rx *= Math.sqrt(l); ry *= Math.sqrt(l); }
        const q = Math.max(0, (rx * rx * ry * ry - rx * rx * b * b - ry * ry * a * a) / (rx * rx * b * b + ry * ry * a * a || 1)), k = (large === sweep ? -1 : 1) * Math.sqrt(q);
        const cx1 = k * rx * b / ry, cy1 = -k * ry * a / rx, cx = cf * cx1 - sf * cy1 + (x + ex) / 2, cy = sf * cx1 + cf * cy1 + (y + ey) / 2;
        const t0 = Math.atan2((b - cy1) / ry, (a - cx1) / rx); let dt = Math.atan2((-b - cy1) / ry, (-a - cx1) / rx) - t0;
        if (sweep && dt < 0) dt += 2 * Math.PI; if (!sweep && dt > 0) dt -= 2 * Math.PI;
        const n = Math.max(4, Math.min(60, Math.ceil(Math.abs(dt) * Math.max(rx, ry) / 9)));
        for (let j = 1; j <= n; j++) { const th = t0 + dt * j / n; to(cf * rx * Math.cos(th) - sf * ry * Math.sin(th) + cx, sf * rx * Math.cos(th) + cf * ry * Math.sin(th) + cy); }
    };
    while (i < t.length && made < MAXPTS + 50) {
        const from = i;
        if (/[a-zA-Z]/.test(t[i])) c = t[i++];
        const r = c === c.toLowerCase(), ox = r ? x : 0, oy = r ? y : 0, C = c.toUpperCase();
        if (C === "M") { x = ox + num(); y = oy + num(); sx = x; sy = y; cur = null; c = r ? "l" : "L"; }
        else if (C === "L") { to(ox + num(), oy + num()); }
        else if (C === "H") to(ox + num(), y);
        else if (C === "V") to(x, oy + num());
        else if (C === "C") { const v = [num(), num(), num(), num(), num(), num()]; cubic(ox + v[0], oy + v[1], ox + v[2], oy + v[3], ox + v[4], oy + v[5]); }
        else if (C === "S") { const h = "CS".indexOf(last) >= 0 && last ? [2 * x - px, 2 * y - py] : [x, y], v = [num(), num(), num(), num()]; cubic(h[0], h[1], ox + v[0], oy + v[1], ox + v[2], oy + v[3]); }
        else if (C === "Q" || C === "T") {
            let qx, qy;
            if (C === "Q") { qx = ox + num(); qy = oy + num(); } else if ("QT".indexOf(last) >= 0 && last) { qx = 2 * x - px; qy = 2 * y - py; } else { qx = x; qy = y; }
            const ex = ox + num(), ey = oy + num();
            cubic(x + (qx - x) * 2 / 3, y + (qy - y) * 2 / 3, ex + (qx - ex) * 2 / 3, ey + (qy - ey) * 2 / 3, ex, ey); px = qx; py = qy;
        }
        else if (C === "A") { const v = [num(), num(), num(), num(), num(), num(), num()]; arc(v[0], v[1], v[2], !!v[3], !!v[4], ox + v[5], oy + v[6]); }
        else if (C === "Z") { if (cur) to(sx, sy); x = sx; y = sy; cur = null; }
        else i++;
        last = C;
        if (i === from) i++;        // nothing taken: never stand still
    }
    return out.filter(p => p.length >= 4);
}

// ---------------------------------------------------------------- handwriting
function plain(ch) { const g = PenFont.GLYPHS; if (g[ch]) return ch; const b = ch.normalize("NFD")[0]; return g[b] ? b : ""; }
// letters the pen does not know (Cyrillic, Chinese, ...): that text is set in the shell's own font
function writable(s) { for (const ch of s) { const c = ch.codePointAt(0); if (((c >= 0x370 && c < 0x2000) || (c >= 0x2e80 && c < 0xe000) || (c >= 0x20000 && c < 0x40000)) && !plain(ch)) return false; } return true; }
function widthOf(s, size) {
    const k = size / 1000; let w = 0, pen = writable(s);
    for (const ch of s) { const g = pen ? PenFont.GLYPHS[plain(ch)] : null; w += pen ? (g ? g[0] * k : 0) : (ch.charCodeAt(0) > 0x2e80 ? size : size * 0.56); }
    return w;
}
function wrap(text, size, maxW) {
    const out = [];
    for (const line of String(text).split("\n")) {
        let cur = "";
        for (const word of line.split(" ")) { const next = cur === "" ? word : cur + " " + word; if (cur !== "" && widthOf(next, size) > maxW) { out.push(cur); cur = word; } else cur = next; }
        out.push(cur);
    }
    return out;
}
// lines of text around (x, y), the middle; align left / right: x is that edge
function write(ctx, lines, x, y, size, align, o, out) {
    const lh = size * 1.12, k = size / 1000, w = Math.max(1.8, Math.min(6, size * 0.075));
    let base = y - lines.length * lh / 2 + lh / 2 + size * 0.31;
    for (const line of lines) {
        const lw = widthOf(line, size); let gx = align === "left" ? x : align === "right" ? x - lw : x - lw / 2;
        if (!writable(line)) out.push(stroke([gx, base + 3, gx + lw, base + 3], w, o, ctx.n++, { type: "font", text: line, size: size }));
        else for (const ch of line) {
            const g = PenFont.GLYPHS[plain(ch)]; if (!g) continue;
            const seed = ctx.n++, turn = 0.035 * (hash(seed) - 0.5) * 2, grow = 1 + 0.05 * (hash(seed + 3) - 0.5), lift = size * 0.018 * (hash(seed + 7) * 2 - 1), cs = Math.cos(turn), sn = Math.sin(turn);
            for (let i = 1; i < g.length; i++) {
                const p = [];
                for (let j = 0; j < g[i].length; j += 2) { const a = g[i][j] * k * grow, b = -g[i][j + 1] * k * grow; p.push(gx + a * cs - b * sn, base + lift + a * sn + b * cs); }
                out.push(stroke(p, w, o, seed));
            }
            gx += g[0] * k;
        }
        base += lh;
    }
}
function hits(a, b) { return a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y; }
function textBox(lines, x, y, size, align) {
    const w = Math.max(...lines.map(l => widthOf(l, size))), h = lines.length * size * 1.12;
    return { x: align === "left" ? x : align === "right" ? x - w : x - w / 2, y: y - h / 2, w: w, h: h };
}
// text on its own: it stays on the page, and it moves up or down a little when it would land on other words
function freeText(ctx, text, x, y, size, align, o, out, maxW) {
    const m = 14, room = Math.min(maxW || 1e9, ctx.w - 2 * m); let lines = wrap(text, size, room);
    const widest = Math.max(...lines.map(l => widthOf(l, size))); if (widest > room) { size *= room / widest; lines = wrap(text, size, room); }
    let b = textBox(lines, x, y, size, align);
    const place = (dx, dy) => { const n = { x: b.x + dx, y: b.y + dy, w: b.w, h: b.h }; n.x = Math.max(m, Math.min(ctx.w - m - n.w, n.x)); n.y = Math.max(m / 2, Math.min(ctx.h - m / 2 - n.h, n.y)); return n; };
    let best = place(0, 0);
    if (ctx.texts.some(t => hits(best, t))) {
        search: for (let r = 1; r <= 10; r++) for (const dir of [1, -1]) { const n = place(0, dir * r * size * 0.3); if (!ctx.texts.some(t => hits(n, t))) { best = n; break search; } }
    }
    ctx.texts.push(Object.assign({ id: o.id }, best));
    if (o.id && !ctx.shapes[o.id]) ctx.shapes[o.id] = { x: best.x - 6, y: best.y - 2, w: best.w + 12, h: best.h + 4 };
    write(ctx, lines, align === "left" ? best.x : align === "right" ? best.x + best.w : best.x + best.w / 2, best.y + best.h / 2, size, align, o, out);
}
// words inside a shape: as big as fits
function labelIn(ctx, text, b, size, o, out, round) {
    const w = b.w * (round ? 0.8 : 0.9), h = b.h * (round ? 0.74 : 0.88); let s = size, lines = [];
    for (let i = 0; i < 14; i++) { lines = wrap(text, s, w); const t = textBox(lines, 0, 0, s, "center"); if ((t.w <= w && t.h <= h) || s <= 13) break; s *= 0.9; }
    const x = b.x + b.w / 2, y = b.y + b.h / 2;
    ctx.texts.push(Object.assign({ id: o.id }, textBox(lines, x, y, s, "center")));
    write(ctx, lines, x, y, s, "center", Object.assign({}, o, { color: o.labelColor || "ink" }), out);
}

// ---------------------------------------------------------------- shapes
// (nothing is drawn further than this from the page: a runaway number would make one line the size of a street, and the screen
// would have to paint it)
function keep(p) { for (let i = 0; i < p.length; i++) { const v = p[i]; p[i] = !isFinite(v) ? 0 : Math.max(-300, Math.min(1500, v)); } return p; }
function stroke(p, w, o, seed, more) { return Object.assign({ p: keep(p), w: w, c: o.color || "ink", id: o.id || "", seed: seed, under: false }, more || {}); }
function oval(x, y, rx, ry, seed) {
    const p = [], n = Math.max(20, Math.min(90, Math.ceil((rx + ry) * 0.6))), a0 = -1.9 + hash(seed) * 0.5, sq = 0.018;
    for (let i = 0; i <= n * 1.035; i++) { const t = a0 + 2 * Math.PI * i / n, f = 1 + sq * Math.sin(2 * t + seed) + 0.012 * i / n; p.push(x + rx * f * Math.cos(t), y + ry * f * Math.sin(t)); }
    return p;
}
// slanted lines inside an outline
function hatch(poly, gap) {
    const out = [], c = Math.SQRT1_2, pts = [];
    for (let i = 0; i < poly.length; i += 2) pts.push([(poly[i] + poly[i + 1]) * c, (poly[i + 1] - poly[i]) * c]);
    const v = pts.map(q => q[0]), lo = Math.min(...v), hi = Math.max(...v);
    gap = Math.max(gap, (hi - lo) / 45);        // never more than about 45 lines, however big the shape
    for (let u = lo + gap * 0.6; u < hi; u += gap) {
        const cut = [];
        for (let i = 0; i < pts.length; i++) { const a = pts[i], b = pts[(i + 1) % pts.length]; if ((a[0] <= u) !== (b[0] <= u)) cut.push(a[1] + (b[1] - a[1]) * (u - a[0]) / (b[0] - a[0])); }
        cut.sort((a, b) => a - b);
        for (let i = 0; i + 1 < cut.length; i += 2) if (cut[i + 1] - cut[i] > 5) { const s = cut[i] + 2, e = cut[i + 1] - 2; out.push([(u - s) * c, (u + s) * c, (u - e) * c, (u + e) * c]); }
    }
    return out;
}
// where the line from the middle of box b towards (x, y) leaves it
function edge(b, x, y) {
    const cx = b.x + b.w / 2, cy = b.y + b.h / 2, dx = x - cx, dy = y - cy, d = Math.hypot(dx, dy) || 1, g = 9;
    const t = b.round ? 1 / Math.hypot(dx / (b.w / 2), dy / (b.h / 2)) : Math.min(Math.abs(dx) > 0.01 ? b.w / 2 / Math.abs(dx) : 1e9, Math.abs(dy) > 0.01 ? b.h / 2 / Math.abs(dy) : 1e9);
    return [cx + dx * (t + g / d), cy + dy * (t + g / d)];
}
function middle(b) { return [b.x + b.w / 2, b.y + b.h / 2]; }

// one shape of the lesson -> strokes (added to `out`)
function shape(ctx, s, out) {
    const sy = ctx.sy, w = Math.max(1, Math.min(14, s.width || 3.4)), seed = ctx.n++, size = Math.max(12, Math.min(140, s.size || 34));
    const num = (v, d) => typeof v === "number" && isFinite(v) ? v : d, x = num(s.x, ctx.w / 2), y = num(s.y, ctx.h / sy / 2) * sy;
    const pts = (s.points || []).map(q => [q[0], q[1] * sy]);
    const fillOf = poly => { if (s.fill) hatch(poly, 9.5).forEach((l, i) => out.push(stroke(human(l, seed + i, 0.8), 2.2, { color: typeof s.fill === "string" ? s.fill : s.color, id: s.id }, seed + i, { soft: true, under: true }))); };
    const remember = b => { if (s.id) ctx.shapes[s.id] = b; };
    switch (s.kind) {
    case "text": freeText(ctx, s.text, x, y, size, s.align || "center", s, out, s.w); break;
    case "line": case "arrow": case "wave": {
        let a = [x, y], b = [num(s.x2, x), num(s.y2, y / sy) * sy];
        const A = ctx.shapes[s.from], B = ctx.shapes[s.to];
        if (s.points && s.points.length > 1) { a = pts[0]; b = pts[pts.length - 1]; }
        const ma = A ? middle(A) : a, mb = B ? middle(B) : b; if (A) a = edge(A, mb[0], mb[1]); if (B) b = edge(B, ma[0], ma[1]);
        const dx = b[0] - a[0], dy = b[1] - a[1], d = Math.hypot(dx, dy) || 1, nx = -dy / d, ny = dx / d, bend = num(s.bend, 0);
        let p;
        if (s.kind === "wave") {
            const amp = num(s.amp, 18), cyc = Math.max(0.5, Math.min(60, num(s.cycles, 4))), n = Math.ceil(Math.max(cyc * 18, 12)); p = [];
            for (let i = 0; i <= n; i++) { const t = i / n, o = amp * Math.sin(2 * Math.PI * cyc * t); p.push(a[0] + dx * t + nx * o, a[1] + dy * t + ny * o); }
        } else if (s.points && s.points.length > 2) p = s.kind === "arrow" ? smooth(pts) : [].concat(...pts);
        else if (bend) p = smooth([a, [(a[0] + b[0]) / 2 + nx * bend, (a[1] + b[1]) / 2 + ny * bend], b]);
        else p = [a[0], a[1], b[0], b[1]];
        if (s.dashed) {
            // dashes: pieces of the one line
            const q = human(p, seed); let on = [q[0], q[1]], run = 0, down = true;
            for (let i = 2; i < q.length; i += 2) { run += Math.hypot(q[i] - q[i - 2], q[i + 1] - q[i - 1]); if (down) on.push(q[i], q[i + 1]); if (run > (down ? 13 : 10)) { if (down && on.length > 2) out.push(stroke(on, w, s, seed)); run = 0; down = !down; on = [q[i], q[i + 1]]; } }
            if (down && on.length > 2) out.push(stroke(on, w, s, seed));
        } else out.push(stroke(human(p, seed, s.kind === "wave" ? 0.8 : undefined), w, s, seed));
        const head = (tx, ty, fx, fy) => { const r = Math.atan2(ty - fy, tx - fx), h = Math.min(24, 10 + w * 2.2, d * 0.4 + 6); out.push(stroke(human([tx - h * Math.cos(r - 0.5), ty - h * Math.sin(r - 0.5), tx, ty, tx - h * Math.cos(r + 0.45), ty - h * Math.sin(r + 0.45)], seed + 5, 0.6), w, s, seed + 5)); };
        if (s.kind === "arrow") {
            const n = p.length, back = Math.min(n - 2, 6);
            head(b[0], b[1], p[n - 2 - back + (back % 2)], p[n - 1 - back + (back % 2)]);
            if (s.both) head(a[0], a[1], p[Math.min(n - 2, 4)], p[Math.min(n - 1, 5)]);
        }
        if (s.label) {
            const mi = Math.floor(p.length / 4) * 2, mx = p.length > 4 ? p[mi] : (a[0] + b[0]) / 2, my = p.length > 4 ? p[mi + 1] : (a[1] + b[1]) / 2, ls = Math.min(size, s.size || 26);
            const side = bend ? Math.sign(bend) : (ny > 0 || (ny === 0 && nx > 0) ? -1 : 1), gap = ls * 0.72 + Math.abs(nx) * widthOf(String(s.label), ls) * 0.5 + (s.kind === "wave" ? num(s.amp, 18) : 0);
            freeText(ctx, s.label, mx + nx * side * gap, my + ny * side * gap, ls, "center", { id: s.id, color: s.labelColor || s.color }, out);
        }
        remember({ x: Math.min(a[0], b[0]), y: Math.min(a[1], b[1]), w: Math.max(8, Math.abs(dx)), h: Math.max(8, Math.abs(dy)) });
        break;
    }
    case "circle": case "ellipse": case "dot": {
        const el = s.kind === "ellipse", r = num(s.r, s.kind === "dot" ? 7 : 50), rx = el ? num(s.w, 120) / 2 : r, ry = el ? num(s.h, 80) * sy / 2 : r, cx = el ? x + rx : x, cy = el ? y + ry : y;
        remember({ x: cx - rx, y: cy - ry, w: 2 * rx, h: 2 * ry, round: true });
        if (s.kind === "dot") { out.push(stroke([cx - 0.6, cy, cx + 0.6, cy + 0.3], 2 * r, s, seed, { blob: true })); if (s.label) freeText(ctx, s.label, cx, cy + r + 18, s.size || 26, "center", { id: s.id, color: s.labelColor || s.color }, out); break; }
        const p = oval(cx, cy, rx, ry, seed); fillOf(p.slice(0, -4)); out.push(stroke(human(p, seed, 0.9), w, s, seed));
        if (s.label) labelIn(ctx, s.label, { x: cx - rx, y: cy - ry, w: 2 * rx, h: 2 * ry }, size, s, out, true);
        break;
    }
    case "box": {
        const W = num(s.w, 160), H = num(s.h, 90) * sy, q = 5, p = [x + q, y, x + W - q, y, x + W, y + q, x + W, y + H - q, x + W - q, y + H, x + q, y + H, x, y + H - q, x, y + q, x + q * 1.6, y - 1];
        remember({ x: x, y: y, w: W, h: H });
        fillOf([x, y, x + W, y, x + W, y + H, x, y + H]); out.push(stroke(human(p, seed, 1.5), w, s, seed));
        if (s.label) labelIn(ctx, s.label, { x: x, y: y, w: W, h: H }, size, s, out, false);
        break;
    }
    case "curve": case "path": {
        const k = num(s.scale, 1), ox = num(s.x, 0), oy = num(s.y, 0) * sy;
        const all = s.kind === "curve" ? (pts.length > 1 ? [smooth(pts)] : []) : pathLines(s.d).map(p => p.map((v, i) => v * k + (i % 2 ? oy : ox)));
        if (!all.length) break;
        const xs = [].concat(...all.map(p => p.filter((v, i) => i % 2 === 0))), ys = [].concat(...all.map(p => p.filter((v, i) => i % 2 === 1)));
        const b = { x: Math.min(...xs), y: Math.min(...ys) }; b.w = Math.max(...xs) - b.x; b.h = Math.max(...ys) - b.y; remember(b);
        all.forEach((p, i) => { fillOf(p); out.push(stroke(human(p, seed + i, Math.min(1.4, 0.3 + lengthOf(p) * 0.004)), w, s, seed + i)); });
        if (s.label) freeText(ctx, s.label, b.x + b.w / 2, b.y + b.h + 22, s.size || 26, "center", { id: s.id, color: s.labelColor || s.color }, out);
        break;
    }
    case "check": case "cross": {
        const r = (s.size || 40) / 2;
        if (s.kind === "check") out.push(stroke(human([x - r, y, x - r * 0.3, y + r * 0.7, x + r, y - r * 0.9], seed, 1), Math.max(w, 5), Object.assign({ color: "green" }, s), seed));
        else { const o = Object.assign({ color: "red" }, s); out.push(stroke(human([x - r, y - r, x + r, y + r], seed, 1.4), Math.max(w, 5), o, seed)); out.push(stroke(human([x + r, y - r, x - r, y + r], seed + 1, 1.4), Math.max(w, 5), o, seed + 1)); }
        break;
    }
    case "highlight": case "underline": case "ring": {
        // around, under or over something drawn before (`on`: its id) or a place
        const t = ctx.shapes[s.on], b = t || { x: x, y: y, w: num(s.w, 160), h: num(s.h, 40) * sy }, o = Object.assign({ color: s.kind === "highlight" ? "yellow" : "accent" }, s);
        if (s.kind === "underline") out.push(stroke(human([b.x, b.y + b.h + 3, b.x + b.w, b.y + b.h + 1, b.x + b.w * 0.12, b.y + b.h + 9], seed, 1.6), w, o, seed));
        else if (s.kind === "ring") out.push(stroke(human(oval(b.x + b.w / 2, b.y + b.h / 2, b.w * 0.5 * (b.round ? 1.16 : 1.3) + 6, b.h * 0.5 * (b.round ? 1.16 : 1.36) + 6, seed), seed, 1.6), w, o, seed));
        else { const n = Math.max(1, Math.round(b.h / 22)), h = b.h / n; for (let i = 0; i < n; i++) { const ly = b.y + h * (i + 0.5), l = [b.x - 4, ly + 1.5, b.x + b.w + 4, ly - 1.5]; out.push(stroke(human(i % 2 ? [l[2], l[3], l[0], l[1]] : l, seed + i, 1), h * 1.06, o, seed + i, { under: true, marker: true })); } }
        break;
    }
    }
}
function compile(ctx, shapes) { const out = []; for (const s of shapes || []) { if (out.length > 1500) break; try { shape(ctx, s, out); } catch (e) { console.warn("pen: " + e); } } return out; }
function forget(ctx, ids) { for (const id of ids) delete ctx.shapes[id]; ctx.texts = ctx.texts.filter(t => !t.id || ids.indexOf(t.id) < 0); }
