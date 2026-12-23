// A panel the companion draws on the desktop: dashboard, chart, tasks, menu, text, diagram or timer (see the `show` tool).
// It is a card you can drag by its title and close with the X. Everything in it is live or interactive where that makes sense.
import QtQuick

Rectangle {
    id: root
    required property var spec           // what the assistant asked for
    property var stats: ({})             // the live numbers (dashboard)
    property var history: ({})           // recent values per metric (sparklines)
    property var tasks: []
    signal closeRequested()
    signal ask(string text)
    signal toggleTask(int index)
    signal finished(string label)
    signal moved()

    readonly property string kind: spec.kind || "text"
    width: Theme.fit(kind === "dashboard" ? 340 : kind === "diagram" ? 460 : 320)
    height: head.height + body.height + 26
    radius: Theme.rPop
    color: Theme.surface
    border.color: Theme.line
    // it grows out of the character: a quick spring from small
    property real arrive: 0
    Component.onCompleted: arrive = 1
    Behavior on arrive { NumberAnimation { duration: Theme.spatial; easing.type: Theme.spatialType; easing.overshoot: 1.0 } }
    opacity: Math.min(1, arrive * 1.6)
    scale: 0.85 + 0.15 * arrive
    transformOrigin: Item.Bottom

    Item {
        id: head
        x: 14; y: 10; width: parent.width - 28; height: Theme.fit(30)
        Txt { text: root.spec.title || ({ dashboard: "This PC", chart: "Chart", tasks: "To do", menu: "Choose", text: "Note", diagram: "Diagram", timer: "Timer" })[root.kind]; font { pixelSize: Theme.textLabel; weight: Font.DemiBold } anchors.verticalCenter: parent.verticalCenter; elide: Text.ElideRight; width: parent.width - 34 }
        Rectangle {
            id: x; width: 26; height: 26; radius: 13; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
            color: xm.containsMouse ? Theme.raised : "transparent"
            Behavior on color { ColorAnimation { duration: Theme.fast } }
            Icon { anchors.centerIn: parent; name: "close"; size: 14; color: Theme.muted }
            MouseArea { id: xm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.closeRequested() }
        }
        // dragging by the title
        Item {
            anchors.fill: parent; anchors.rightMargin: 30
            HoverHandler { id: grabHover; cursorShape: dragger.active ? Qt.ClosedHandCursor : Qt.OpenHandCursor }
            DragHandler {
                id: dragger
                target: root
                // the card never leaves the screen
                xAxis.minimum: 0; xAxis.maximum: root.parent ? root.parent.width - root.width : 100000
                yAxis.minimum: 0; yAxis.maximum: root.parent ? root.parent.height - root.height : 100000
                onActiveChanged: if (!active) root.moved()
            }
        }
    }

    Item {
        id: body
        x: 14; y: head.y + head.height + 4; width: parent.width - 28
        height: loader.item ? loader.item.implicitHeight : 40
        Loader {
            id: loader
            width: parent.width
            sourceComponent: ({ dashboard: dash, chart: chart, tasks: tasksView, menu: menu, text: textView, diagram: diagram, timer: timer })[root.kind]
        }
    }

    function fmtBytes(b) {
        if (b === undefined || isNaN(b)) return "-";
        if (b > 1048576) return (b / 1048576).toFixed(1) + " MB/s";
        if (b > 1024) return (b / 1024).toFixed(0) + " kB/s";
        return Math.round(b) + " B/s";
    }

    // ---------------------------------------------------------------- dashboard
    Component { id: dash
        Column {
            id: col
            spacing: 9
            readonly property var want: root.spec.metrics && root.spec.metrics.length ? root.spec.metrics : ["cpu", "gpu", "mem", "temp", "disk", "net", "battery"]
            Repeater {
                model: col.want
                Item {
                    id: row
                    required property string modelData
                    readonly property var s: root.stats
                    readonly property bool has: modelData === "net" ? s.net_down !== undefined : (s[modelData] !== undefined)
                    visible: has
                    width: col.width; height: has ? Theme.fit(16) + 18 : 0
                    readonly property real frac: modelData === "temp" ? Math.min(1, (s.temp || 0) / 100) : modelData === "net" ? 0 : Math.min(1, (s[modelData] || 0) / 100)
                    readonly property color tone: frac > 0.9 ? Theme.bad : frac > 0.75 ? Theme.warn : Theme.accent
                    Txt { text: ({ cpu: "Processor", gpu: "Graphics", mem: "Memory", temp: "Temperature", disk: "Storage", net: "Network", battery: "Battery" })[row.modelData] || row.modelData; color: Theme.muted; font.pixelSize: Theme.textSmall }
                    Txt {
                        anchors.right: parent.right
                        font { pixelSize: Theme.textSmall; weight: Font.DemiBold; family: Theme.mono }
                        text: row.modelData === "net" ? "↓ " + root.fmtBytes(row.s.net_down) + "   ↑ " + root.fmtBytes(row.s.net_up)
                            : row.modelData === "temp" ? Math.round(row.s.temp || 0) + " °C"
                            : row.modelData === "mem" ? (row.s.mem_used_gb || 0).toFixed(1) + " / " + (row.s.mem_total_gb || 0).toFixed(0) + " GB"
                            : row.modelData === "disk" ? Math.round(row.s.disk || 0) + " %  ·  " + Math.round(row.s.disk_free_gb || 0) + " GB free"
                            : row.modelData === "battery" ? Math.round(row.s.battery || 0) + " %" + (row.s.charging ? "  charging" : "")
                            : Math.round(row.s[row.modelData] || 0) + " %"
                    }
                    // the bar; the processor also shows its last minute
                    Rectangle { y: Theme.fit(16) + 3; width: parent.width; height: 6; radius: 3; color: Theme.raised
                        visible: row.modelData !== "net"
                        Rectangle { width: parent.width * row.frac; height: parent.height; radius: 3; color: row.tone; Behavior on width { NumberAnimation { duration: 700 * Theme.motionScale; easing.type: Easing.OutCubic } } Behavior on color { ColorAnimation { duration: Theme.normal } } }
                    }
                    Canvas {
                        y: Theme.fit(16) + 1; width: parent.width; height: 14; visible: row.modelData === "net"
                        readonly property var d: root.history.net_down || []
                        onDChanged: requestPaint()
                        onPaint: {
                            const c = getContext("2d"); c.clearRect(0, 0, width, height);
                            const v = d; if (v.length < 2) return;
                            const mx = Math.max.apply(null, v.concat([1024]));
                            c.strokeStyle = Theme.accent; c.lineWidth = 1.6; c.beginPath();
                            for (let i = 0; i < v.length; i++) { const x = i / (v.length - 1) * width, y = height - 1 - v[i] / mx * (height - 2); if (i) c.lineTo(x, y); else c.moveTo(x, y); }
                            c.stroke();
                        }
                    }
                }
            }
            Rectangle { width: parent.width; height: 1; color: Theme.line; visible: root.stats.top !== undefined }
            Repeater {
                model: root.stats.top || []
                Item {
                    required property var modelData
                    width: col.width; height: Theme.fit(18)
                    Txt { text: modelData.name; font.pixelSize: Theme.textSmall; elide: Text.ElideRight; width: parent.width - topNums.width - 8 }
                    Txt { id: topNums; anchors.right: parent.right; text: modelData.cpu.toFixed(0) + " % cpu   " + modelData.mem.toFixed(1) + " % ram"; color: Theme.muted; font { pixelSize: Theme.textSmall; family: Theme.mono } }
                }
            }
        }
    }

    // ---------------------------------------------------------------- chart
    Component { id: chart
        Column {
            id: ch
            spacing: 8
            readonly property var series: root.spec.series || []
            readonly property var labels: root.spec.labels || []
            readonly property bool bars: (root.spec.type || "line") === "bar"
            readonly property var palette: [Theme.accent, Theme.blue, Theme.good, Theme.warn, Theme.accentSoft, Theme.bad]
            Canvas {
                id: cv
                width: parent.width; height: 150
                onPaint: {
                    const c = getContext("2d"); c.clearRect(0, 0, width, height);
                    let all = []; for (const s of ch.series) all = all.concat(s.values);
                    if (!all.length) return;
                    let mx = Math.max.apply(null, all), mn = Math.min.apply(null, all.concat([0]));
                    if (mx === mn) mx = mn + 1;
                    const L = Theme.fit(30), B = Theme.fit(18), W = width - L, H = height - B - 6;
                    c.strokeStyle = Theme.line; c.lineWidth = 1; c.fillStyle = Theme.muted; c.font = Math.round(10 * Theme.textScale) + "px " + Theme.sans;
                    for (let g = 0; g <= 3; g++) { const y = 6 + H - g / 3 * H; c.beginPath(); c.moveTo(L, y); c.lineTo(width, y); c.stroke(); c.fillText((mn + (mx - mn) * g / 3).toFixed(mx - mn < 10 ? 1 : 0), 0, y + 3); }
                    const n = Math.max.apply(null, ch.series.map(s => s.values.length));
                    for (let k = 0; k < n; k++) { const lab = ch.labels[k]; if (lab !== undefined && (n < 9 || k % Math.ceil(n / 8) === 0)) c.fillText(String(lab).slice(0, 7), L + (ch.bars ? (k + 0.5) / n * W - 8 : k / Math.max(1, n - 1) * W - 8), height - 4); }
                    ch.series.forEach((s, si) => {
                        const col = ch.palette[si % ch.palette.length];
                        if (ch.bars) {
                            const bw = W / n / (ch.series.length + 0.6);
                            c.fillStyle = col;
                            s.values.forEach((v, i) => { const h = (v - mn) / (mx - mn) * H; c.fillRect(L + i / n * W + si * bw + bw * 0.3, 6 + H - h, bw * 0.9, h); });
                        } else {
                            c.strokeStyle = col; c.lineWidth = 2; c.lineJoin = "round"; c.beginPath();
                            s.values.forEach((v, i) => { const x = L + i / Math.max(1, n - 1) * W, y = 6 + H - (v - mn) / (mx - mn) * H; if (i) c.lineTo(x, y); else c.moveTo(x, y); });
                            c.stroke();
                        }
                    });
                }
                Component.onCompleted: requestPaint()
            }
            Flow {
                width: parent.width; spacing: 12
                Repeater {
                    model: ch.series
                    Row {
                        required property var modelData
                        required property int index
                        spacing: 5
                        Rectangle { width: 8; height: 8; radius: 4; y: 3; color: ch.palette[index % ch.palette.length] }
                        Txt { text: modelData.name + (root.spec.unit ? " (" + root.spec.unit + ")" : ""); color: Theme.muted; font.pixelSize: Theme.textSmall }
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- tasks
    Component { id: tasksView
        Column {
            spacing: 4
            Repeater {
                model: root.tasks
                Rectangle {
                    required property var modelData
                    required property int index
                    width: parent.width; height: Theme.fit(32); radius: Theme.rControl
                    color: tm.containsMouse ? Theme.raised : "transparent"
                    Behavior on color { ColorAnimation { duration: Theme.fast } }
                    Rectangle {
                        x: 6; anchors.verticalCenter: parent.verticalCenter; width: 18; height: 18; radius: 9
                        color: modelData.done ? Theme.accent : "transparent"; border.color: modelData.done ? Theme.accent : Theme.muted; border.width: 1.5
                        Behavior on color { ColorAnimation { duration: Theme.fast } }
                        Icon { anchors.centerIn: parent; name: "check"; size: 12; color: Theme.ink; opacity: modelData.done ? 1 : 0; Behavior on opacity { NumberAnimation { duration: Theme.fast } } }
                    }
                    Txt { x: 34; width: parent.width - 40; anchors.verticalCenter: parent.verticalCenter; text: modelData.text; elide: Text.ElideRight; font.pixelSize: Theme.textLabel; color: modelData.done ? Theme.muted : Theme.text; font.strikeout: modelData.done }
                    MouseArea { id: tm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.toggleTask(index) }
                }
            }
            Txt { visible: root.tasks.length === 0; text: "Nothing to do. Tell me what to add."; color: Theme.muted; font.pixelSize: Theme.textSmall }
        }
    }

    // ---------------------------------------------------------------- menu
    Component { id: menu
        Column {
            spacing: 6
            Txt { visible: !!root.spec.text; text: root.spec.text || ""; width: parent.width; wrapMode: Text.Wrap; color: Theme.muted; font.pixelSize: Theme.textSmall }
            Repeater {
                model: root.spec.options || []
                Rectangle {
                    required property var modelData
                    width: parent.width; height: Theme.fit(34); radius: Theme.rControl
                    color: mm.pressed ? Theme.alpha(Theme.accent, 0.3) : mm.containsMouse ? Theme.alpha(Theme.accent, 0.18) : Theme.raised
                    Behavior on color { ColorAnimation { duration: Theme.fast } }
                    Txt { anchors.centerIn: parent; text: modelData.label; font { pixelSize: Theme.textLabel; weight: Font.Medium } }
                    MouseArea { id: mm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: { root.ask(modelData.say || modelData.label); root.closeRequested(); } }
                }
            }
        }
    }

    // ---------------------------------------------------------------- text
    Component { id: textView
        Column {
            spacing: 5
            Repeater {
                model: root.spec.lines || (root.spec.text ? [root.spec.text] : [])
                Txt { required property string modelData; width: parent.width; wrapMode: Text.Wrap; text: modelData; font.pixelSize: Theme.textLabel; lineHeight: 1.15 }
            }
        }
    }

    // ---------------------------------------------------------------- diagram
    Component { id: diagram
        Item {
            id: dg
            readonly property var nodes: root.spec.nodes || []
            readonly property var edges: root.spec.edges || []
            // layers: the longest way from a node with nothing before it
            readonly property var layout: {
                const depth = {}; const ids = nodes.map(n => n.id);
                ids.forEach(i => depth[i] = 0);
                for (let pass = 0; pass < ids.length; pass++) for (const e of edges) if (depth[e.to] !== undefined && depth[e.from] !== undefined && depth[e.to] < depth[e.from] + 1 && depth[e.from] < ids.length) depth[e.to] = depth[e.from] + 1;
                const cols = []; ids.forEach(i => { (cols[depth[i]] = cols[depth[i]] || []).push(i); });
                const pos = {}; const nc = cols.filter(c => c).length; let ci = 0;
                const maxRows = Math.max.apply(null, cols.filter(c => c).map(c => c.length));
                const cw = (width - 110) / Math.max(1, nc - 1 || 1);
                cols.forEach(c => { if (!c) return; c.forEach((id, r) => { pos[id] = { x: nc > 1 ? ci * cw : (width - 110) / 2, y: (r + (maxRows - c.length) / 2) * 52 }; }); ci++; });
                return { pos: pos, rows: maxRows };
            }
            implicitHeight: Math.max(60, layout.rows * 52)
            width: parent.width
            Canvas {
                anchors.fill: parent
                onPaint: {
                    const c = getContext("2d"); c.clearRect(0, 0, width, height);
                    c.strokeStyle = Theme.muted; c.fillStyle = Theme.muted; c.lineWidth = 1.5; c.font = Math.round(10 * Theme.textScale) + "px " + Theme.sans;
                    for (const e of dg.edges) {
                        const a = dg.layout.pos[e.from], b = dg.layout.pos[e.to]; if (!a || !b) continue;
                        const x1 = a.x + 110, y1 = a.y + 19, x2 = b.x, y2 = b.y + 19;
                        c.beginPath(); c.moveTo(x1, y1); c.bezierCurveTo(x1 + 24, y1, x2 - 24, y2, x2 - 4, y2); c.stroke();
                        c.beginPath(); c.moveTo(x2, y2); c.lineTo(x2 - 7, y2 - 4); c.lineTo(x2 - 7, y2 + 4); c.closePath(); c.fill();
                        if (e.label) c.fillText(e.label, (x1 + x2) / 2 - 10, (y1 + y2) / 2 - 4);
                    }
                }
                Component.onCompleted: requestPaint()
            }
            Repeater {
                model: dg.nodes
                Rectangle {
                    required property var modelData
                    x: dg.layout.pos[modelData.id] ? dg.layout.pos[modelData.id].x : 0; y: dg.layout.pos[modelData.id] ? dg.layout.pos[modelData.id].y : 0
                    width: 110; height: 38; radius: Theme.rControl
                    color: Theme.raised; border.color: Theme.line
                    Txt { anchors.fill: parent; anchors.margins: 4; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: modelData.label || modelData.id; wrapMode: Text.Wrap; elide: Text.ElideRight; font.pixelSize: Theme.textSmall }
                }
            }
        }
    }

    // ---------------------------------------------------------------- timer
    Component { id: timer
        Item {
            id: tm
            implicitHeight: 130
            width: parent.width
            property real total: Math.max(1, root.spec.seconds || 1)
            property real remaining: total
            property bool done: false
            onTotalChanged: { remaining = total; done = false; }
            Timer { interval: 250; running: !tm.done; repeat: true; onTriggered: { tm.remaining = Math.max(0, tm.remaining - 0.25); if (tm.remaining <= 0) { tm.done = true; root.finished(root.spec.label || root.spec.title || "Timer"); } } }
            Canvas {
                id: ring; width: 110; height: 110; anchors.horizontalCenter: parent.horizontalCenter
                readonly property real f: tm.remaining / tm.total
                onFChanged: requestPaint()
                onPaint: {
                    const c = getContext("2d"); c.clearRect(0, 0, width, height);
                    c.lineWidth = 8; c.lineCap = "round";
                    c.strokeStyle = Theme.raised; c.beginPath(); c.arc(55, 55, 46, 0, 2 * Math.PI); c.stroke();
                    c.strokeStyle = tm.done ? Theme.good : Theme.accent; c.beginPath(); c.arc(55, 55, 46, -Math.PI / 2, -Math.PI / 2 + 2 * Math.PI * f); c.stroke();
                }
            }
            Txt { anchors.centerIn: ring; font { pixelSize: Theme.textDisplay; weight: Font.DemiBold; family: Theme.mono }
                text: tm.done ? "Done" : (Math.floor(Math.ceil(tm.remaining) / 60) + ":" + ("0" + (Math.ceil(tm.remaining) % 60)).slice(-2)) }
        }
    }
}
