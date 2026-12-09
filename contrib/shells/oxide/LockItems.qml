// What is on the lock screen, placed where the user put it (~/.config/oxide/lockscreen.json, arranged in LockEditor.qml).
// Used twice: by the real lock screen (`lock` is the password state, the elements react to it) and by the editor (`editing`: nothing
// works, every element can be dragged). Positions are the middle of an element as a fraction of the screen, so they hold on any screen.
import Quickshell
import Quickshell.Io
import QtQuick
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

    readonly property var defaults: [
        { wid: "clock", px: 0.5, py: 0.38, sc: 1, shown: true, txt: "" },
        { wid: "date", px: 0.5, py: 0.49, sc: 1, shown: true, txt: "" },
        { wid: "greeting", px: 0.5, py: 0.545, sc: 1, shown: true, txt: "" },
        { wid: "field", px: 0.5, py: 0.65, sc: 1, shown: true, txt: "" },
        { wid: "media", px: 0.5, py: 0.80, sc: 1, shown: true, txt: "" },
        { wid: "battery", px: 0.93, py: 0.06, sc: 1, shown: true, txt: "" },
        { wid: "note", px: 0.5, py: 0.27, sc: 1, shown: false, txt: "Back soon" },
        { wid: "glyph", px: 0.86, py: 0.80, sc: 1, shown: true, txt: "" }
    ]
    readonly property var names: ({ clock: "Clock", date: "Date", greeting: "Greeting", field: "Password", media: "Now playing", battery: "Battery", note: "Note", glyph: "Oxide mark" })

    ListModel { id: lm }
    property alias model: lm
    function load(saved) {
        lm.clear();
        const have = {};
        for (const s of (saved || [])) if (s && s.wid) have[s.wid] = s;
        for (const d of defaults) {
            const s = have[d.wid];
            if (d.wid === "note") noteTxt = s && s.txt !== undefined ? String(s.txt) : d.txt;
            lm.append(s ? { wid: d.wid, px: +s.px, py: +s.py, sc: +s.sc || 1, shown: d.wid === "field" ? true : !!s.shown, txt: s.txt !== undefined ? String(s.txt) : d.txt } : d);
        }
    }
    property string noteTxt: "Back soon"
    function reset() { load([]); }
    function dump() {
        const out = [];
        for (let i = 0; i < lm.count; i++) { const e = lm.get(i); out.push({ wid: e.wid, px: e.px, py: e.py, sc: e.sc, shown: e.shown, txt: e.txt }); }
        return out;
    }
    function indexOfId(id) { for (let i = 0; i < lm.count; i++) if (lm.get(i).wid === id) return i; return -1; }
    function set(id, prop, v) { const i = indexOfId(id); if (i >= 0) lm.setProperty(i, prop, v); if (id === "note" && prop === "txt") noteTxt = v; }
    function get(id, prop) { const i = indexOfId(id); return i >= 0 ? lm.get(i)[prop] : undefined; }
    // the element itself, e.g. the clock's text (for the flight)
    function itemOf(id) { const i = indexOfId(id); const s = i >= 0 ? rep.itemAt(i) : null; return s ? s.content : null; }

    Component.onCompleted: load([])
    // the saved arrangement (the lock screen follows it live; the editor loads it once)
    property bool follow: true
    FileView {
        path: Theme.configDir + "/lockscreen.json"
        watchChanges: root.follow
        onFileChanged: reload()
        onLoaded: { try { root.load(JSON.parse(text()).items); } catch (e) { root.reset(); } }
    }

    SystemClock { id: clock; precision: SystemClock.Minutes }
    readonly property real clockPx: Math.round(height * 0.13)

    function clamp01(v) { return Math.max(0.02, Math.min(0.98, v)); }
    function order(id) { return id === "clock" ? 0 : (id === "date" || id === "greeting" || id === "note") ? 1 : id === "field" ? 3 : 2; }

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

            Loader {
                id: ld
                // it settles in from a little lower
                y: (1 - slot.e) * 18
                sourceComponent: ({ clock: cClock, date: cDate, greeting: cGreeting, field: cField, media: cMedia, battery: cBattery, note: cNote, glyph: cGlyph })[slot.wid]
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
                onPressed: m => { root.selected = slot.wid; from = mapToItem(root, m.x, m.y); fx = slot.px; fy = slot.py; }
                onPositionChanged: m => {
                    if (!pressed) return;
                    const p = mapToItem(root, m.x, m.y);
                    lm.setProperty(slot.index, "px", root.clamp01(fx + (p.x - from.x) / root.width));
                    lm.setProperty(slot.index, "py", root.clamp01(fy + (p.y - from.y) / root.height));
                }
                onWheel: w => { root.selected = slot.wid; lm.setProperty(slot.index, "sc", Math.max(0.5, Math.min(2.5, slot.sc * (w.angleDelta.y > 0 ? 1.06 : 1 / 1.06)))); }
            }
        }
    }

    // ------------------------------------------------------------------ the elements
    Component {
        id: cClock
        Txt {
            text: Qt.formatDateTime(clock.date, "HH:mm")
            color: Theme.text
            font { family: Theme.mono; pixelSize: root.clockPx; weight: Font.Light }
        }
    }
    Component {
        id: cDate
        Txt { text: Qt.formatDateTime(clock.date, "dddd d MMMM"); color: Qt.lighter(Theme.text, 1.0); opacity: 0.75; font.pixelSize: 18 }
    }
    Component {
        id: cGreeting
        Txt {
            readonly property int h: clock.date.getHours()
            text: (h < 5 ? "Still up, " : h < 12 ? "Good morning, " : h < 18 ? "Good afternoon, " : "Good evening, ") + (Quickshell.env("USER") || "")
            opacity: 0.55
            font.pixelSize: 14
        }
    }
    Component {
        id: cNote
        Txt { text: root.noteTxt || "Note"; font.pixelSize: 15; opacity: 0.8 }
    }
    Component {
        id: cBattery
        Row {
            readonly property bool wanted: root.editing || Sys.hasBattery
            spacing: 6
            Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.hasBattery ? Sys.batteryIcon : "battery-charging"; size: 16; color: Theme.text }
            Txt { anchors.verticalCenter: parent.verticalCenter; text: (Sys.hasBattery ? Sys.batteryPct : 87) + "%"; font.pixelSize: 13 }
        }
    }
    Component {
        id: cMedia
        Row {
            id: mrow
            readonly property var p: Sys.player
            readonly property bool wanted: root.editing || (!!p && (p.trackTitle || "") !== "")
            spacing: 8
            Icon { anchors.verticalCenter: parent.verticalCenter; name: "music-note-outline"; size: 16; color: Theme.text }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, root.width * 0.4)
                elide: Text.ElideRight
                text: mrow.p && mrow.p.trackTitle ? ((mrow.p.trackArtist ? mrow.p.trackArtist + " - " : "") + mrow.p.trackTitle) : "Nothing playing"
                font.pixelSize: 13
            }
        }
    }
    Component {
        id: cGlyph
        Item {
            readonly property real u: Math.min(root.width, root.height) * 0.22
            width: u * 0.86; height: u * 0.86
            readonly property real r: Math.max(2, Theme.rBox * 0.9)
            Rectangle { x: 0; y: 0; width: parent.u * 0.43; height: parent.u * 0.86; radius: parent.r; color: "transparent"; border.color: Theme.alpha(Theme.text, 0.35); border.width: 2 }
            Rectangle { x: parent.u * 0.5; y: 0; width: parent.u * 0.36; height: parent.u * 0.41; radius: parent.r; color: Theme.alpha(Theme.accent, 0.18); border.color: Theme.alpha(Theme.accent, 0.7); border.width: 2 }
            Rectangle { x: parent.u * 0.5; y: parent.u * 0.45; width: parent.u * 0.36; height: parent.u * 0.41; radius: parent.r; color: "transparent"; border.color: Theme.alpha(Theme.text, 0.35); border.width: 2 }
        }
    }
    Component {
        id: cField
        Rectangle {
            id: field
            readonly property var lk: root.lock
            width: 320; height: 46
            radius: Math.min(height / 2, Theme.roundness * 2.2)
            color: Theme.alpha(Theme.surface, 0.72)
            border.width: 1.5
            border.color: lk.leaving ? Theme.good : lk.failure !== "" ? Theme.bad : (input.activeFocus ? Theme.alpha(Theme.accent, 0.8) : Theme.alpha(Theme.text, 0.2))
            Behavior on border.color { ColorAnimation { duration: Theme.fast } }
            opacity: lk.busy ? 0.7 : 1
            property real shakeX: 0
            transform: Translate { x: field.shakeX }
            // a wrong password: the field shakes
            SequentialAnimation {
                id: shakeAnim
                NumberAnimation { target: field; property: "shakeX"; to: -12; duration: 50 }
                NumberAnimation { target: field; property: "shakeX"; to: 11; duration: 70 }
                NumberAnimation { target: field; property: "shakeX"; to: -8; duration: 70 }
                NumberAnimation { target: field; property: "shakeX"; to: 5; duration: 60 }
                NumberAnimation { target: field; property: "shakeX"; to: 0; duration: 60 }
            }
            Connections { target: field.lk; function onFailureChanged() { if (field.lk.failure !== "") shakeAnim.restart(); } }

            Icon { x: 16; anchors.verticalCenter: parent.verticalCenter; name: field.lk.leaving ? "check" : "lock-outline"; size: 18; color: field.lk.leaving ? Theme.good : Theme.muted }
            // the dots sit in fixed places (a growing row that re-centers would shift all of them with each key)
            Item {
                anchors.fill: parent
                Repeater {
                    model: Math.min(field.lk.typed.length, 20)
                    Rectangle {
                        required property int index
                        readonly property int n: Math.min(field.lk.typed.length, 20)
                        width: 8; height: 8; radius: 4; color: Theme.text
                        x: field.width / 2 - n * 7 + index * 14 - 4 + 3
                        y: (field.height - height) / 2
                        scale: 0
                        Component.onCompleted: scale = 1
                        Behavior on scale { NumberAnimation { duration: 160; easing.type: Easing.OutBack; easing.overshoot: 2.4 } }
                    }
                }
            }
            Txt {
                visible: field.lk.typed.length === 0
                anchors.centerIn: parent
                text: field.lk.busy ? "Checking..." : "Password"
                color: Theme.muted
                font.pixelSize: 14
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
                onTextChanged: if (text !== field.lk.typed) { field.lk.typed = text; field.lk.failure = ""; }
                Keys.onReturnPressed: field.lk.submit()
                Keys.onEnterPressed: field.lk.submit()
            }
            Component.onCompleted: if (!root.editing) input.forceActiveFocus()
            Connections {
                target: field.lk
                function onTypedChanged() { if (field.lk.typed === "" && input.text !== "") input.text = ""; }
                function onLockedChanged() { if (field.lk.locked && !root.editing) input.forceActiveFocus(); }
            }
            Connections { target: root; function onEnterChanged() { if (root.enter >= 1 && !root.editing) input.forceActiveFocus(); } }
            // the message under the field
            Txt {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height + 8
                text: field.lk.failure
                color: Theme.bad
                font.pixelSize: 13
                opacity: field.lk.failure !== "" ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: 160 } }
            }
        }
    }
}
