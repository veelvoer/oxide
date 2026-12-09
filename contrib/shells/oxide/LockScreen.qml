// Lock screen: the themed background, a clock and a password field (checked by PAM, like a login).
// Lock with `oxide-ctl lock` (Super+N). If the shell restarts while locked it takes the lock back over
// (a marker file in $XDG_RUNTIME_DIR remembers it). Emergency from another TTY: `oxide-ctl unlock`.
//
// It moves: everything comes in when you lock (the clock settles, the date and the field follow), the dots of the password pop
// in, a wrong password shakes the field, and when it opens the field gives way and the big clock flies to the clock in the bar
// (see ClockFlight.qml, which draws that flight after the lock is gone).
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import Quickshell.Services.Pam
import QtQuick

Scope {
    id: root
    property bool locked: false
    property string typed: ""
    property bool busy: false
    property string failure: ""
    // the password was right: the lock plays its goodbye (a quarter of a second), then it opens
    property bool leaving: false
    // where the big clock is on each screen (name -> { x, y, w, h, px, date }), for the flight to the bar
    property var clockRects: ({})
    signal flight(var rects)
    // one marker per compositor (a nested test window must not lock the real session)
    readonly property string marker: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/oxide-locked-" + (Quickshell.env("WAYLAND_DISPLAY") || "x")

    function lock() { if (!locked) { markerSet.running = true; leaving = false; locked = true; typed = ""; failure = ""; } }
    function unlocked() {
        const rects = JSON.parse(JSON.stringify(clockRects));
        locked = false; leaving = false; typed = ""; failure = ""; busy = false; markerClear.running = true;
        // the clock flies on from where it was, over the desktop that is back
        flight(rects);
    }

    Process { id: markerSet; command: ["touch", root.marker] }
    Process { id: markerClear; command: ["rm", "-f", root.marker] }
    // the shell was restarted while the screen was locked: lock again at once
    FileView {
        path: root.marker
        onLoaded: if (!root.locked) { root.locked = true; }
    }
    Timer { id: leaveTimer; interval: 260; onTriggered: root.unlocked() }

    PamContext {
        id: pam
        configDirectory: Qt.resolvedUrl("pam").toString().replace("file://", "")
        config: "password.conf"
        onPamMessage: { if (responseRequired) respond(root.typed); }
        onCompleted: result => {
            if (result === PamResult.Success) { root.leaving = true; leaveTimer.restart(); }
            else { root.typed = ""; root.failure = "Wrong password"; root.busy = false; }
        }
        onError: { root.failure = "Could not check the password"; root.busy = false; }
    }

    function submit() {
        if (busy || typed.length === 0) return;
        busy = true; failure = "";
        pam.start();
    }

    WlSessionLock {
        id: sessionLock
        locked: root.locked

        WlSessionLockSurface {
            id: surf
            color: Theme.bg

            // 0 -> 1 when the lock appears: everything arrives one after the other
            property real enter: 0
            Component.onCompleted: { enter = 1; place.start(); }
            Behavior on enter { NumberAnimation { duration: 900; easing.type: Easing.OutCubic } }
            readonly property real e1: Math.max(0, Math.min(1, enter * 1.6))                 // the clock
            readonly property real e2: Math.max(0, Math.min(1, enter * 1.6 - 0.25))          // the date and the greeting
            readonly property real e3: Math.max(0, Math.min(1, enter * 1.7 - 0.5))           // the field

            // the quiet background: the same as the desktop's, with a soft glow behind the clock that breathes
            Item {
                anchors.fill: parent
                Rectangle {
                    anchors.fill: parent
                    gradient: Gradient {
                        GradientStop { position: 0; color: Theme.bg }
                        GradientStop { position: 1; color: Qt.darker(Theme.bg, Theme.light ? 1.06 : 1.25) }
                    }
                }
                Item {
                    id: glow
                    anchors.centerIn: parent
                    anchors.verticalCenterOffset: -parent.height * 0.08
                    width: parent.height * 0.9; height: width
                    property real breath: 0
                    SequentialAnimation on breath { running: root.locked; loops: Animation.Infinite
                        NumberAnimation { to: 1; duration: 5200; easing.type: Easing.InOutSine }
                        NumberAnimation { to: 0; duration: 5200; easing.type: Easing.InOutSine } }
                    Repeater {
                        model: 4
                        Rectangle {
                            required property int index
                            anchors.centerIn: parent
                            width: glow.width * (1 - index * 0.2) * (1 + 0.03 * glow.breath); height: width; radius: width / 2
                            color: Theme.accent; opacity: (0.018 + 0.006 * glow.breath) * surf.e1
                        }
                    }
                }
                Item {
                    id: glyph
                    readonly property real u: Math.min(parent.width, parent.height) * 0.30
                    width: u * 0.86; height: u * 0.86
                    x: parent.width - width - parent.width * 0.05
                    y: parent.height - height - parent.height * 0.08 + 14 * Math.sin(drift * Math.PI * 2)
                    opacity: surf.e1 * (root.leaving ? 0 : 1)
                    Behavior on opacity { NumberAnimation { duration: 220 } }
                    property real drift: 0
                    NumberAnimation on drift { running: root.locked; from: 0; to: 1; duration: 16000; loops: Animation.Infinite }
                    readonly property real r: Math.max(2, Theme.rBox * 0.9)
                    Rectangle { x: 0; y: 0; width: glyph.u * 0.43; height: glyph.u * 0.86; radius: glyph.r; color: "transparent"; border.color: Theme.line; border.width: 2 }
                    Rectangle { x: glyph.u * 0.5; y: 0; width: glyph.u * 0.36; height: glyph.u * 0.41; radius: glyph.r; color: Theme.alpha(Theme.accent, 0.14); border.color: Theme.alpha(Theme.accent, 0.5); border.width: 2 }
                    Rectangle { x: glyph.u * 0.5; y: glyph.u * 0.45; width: glyph.u * 0.36; height: glyph.u * 0.41; radius: glyph.r; color: "transparent"; border.color: Theme.line; border.width: 2 }
                }
            }

            SystemClock { id: clock; precision: SystemClock.Minutes }

            Column {
                id: col
                anchors.centerIn: parent
                anchors.verticalCenterOffset: -parent.height * 0.06
                spacing: 6
                Txt {
                    id: bigTime
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: Qt.formatDateTime(clock.date, "HH:mm")
                    color: Theme.text
                    // it settles in from a little bigger and a little lower, and flies off to the bar when the lock opens
                    opacity: surf.e1 * (root.leaving ? 0 : 1)
                    scale: 1.06 - 0.06 * surf.e1
                    transform: Translate { y: (1 - surf.e1) * 18 }
                    font { family: Theme.mono; pixelSize: Math.round(surf.height * 0.13); weight: Font.Light }
                }
                Txt {
                    id: bigDate
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: Qt.formatDateTime(clock.date, "dddd d MMMM")
                    color: Theme.muted
                    font.pixelSize: 18
                    opacity: surf.e2 * (root.leaving ? 0 : 1)
                    transform: Translate { y: (1 - surf.e2) * 14 }
                }
                Txt {
                    id: hello
                    anchors.horizontalCenter: parent.horizontalCenter
                    readonly property int h: clock.date.getHours()
                    text: (h < 5 ? "Still up, " : h < 12 ? "Good morning, " : h < 18 ? "Good afternoon, " : "Good evening, ") + (Quickshell.env("USER") || "")
                    color: Theme.alpha(Theme.text, 0.55)
                    font.pixelSize: 14
                    opacity: surf.e2 * (root.leaving ? 0 : 1)
                    transform: Translate { y: (1 - surf.e2) * 14 }
                }
                Item { width: 1; height: 20 }

                Rectangle {
                    id: field
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 320; height: 46
                    radius: Math.min(height / 2, Theme.roundness * 2.2)
                    color: Theme.surface
                    border.width: 1.5
                    border.color: root.leaving ? Theme.good : root.failure !== "" ? Theme.bad : (input.activeFocus ? Theme.alpha(Theme.accent, 0.8) : Theme.line)
                    Behavior on border.color { ColorAnimation { duration: Theme.fast } }
                    opacity: surf.e3 * (root.busy ? 0.7 : 1) * (root.leaving ? 0 : 1)
                    Behavior on opacity { NumberAnimation { duration: 200 } }
                    scale: root.leaving ? 0.94 : 1
                    Behavior on scale { NumberAnimation { duration: 240; easing.type: Easing.OutCubic } }
                    transform: [
                        Translate { y: (1 - surf.e3) * 24 },
                        Translate { id: shake; x: 0 }
                    ]
                    // a wrong password: the field shakes
                    SequentialAnimation {
                        id: shakeAnim
                        NumberAnimation { target: shake; property: "x"; to: -12; duration: 50 }
                        NumberAnimation { target: shake; property: "x"; to: 11; duration: 70 }
                        NumberAnimation { target: shake; property: "x"; to: -8; duration: 70 }
                        NumberAnimation { target: shake; property: "x"; to: 5; duration: 60 }
                        NumberAnimation { target: shake; property: "x"; to: 0; duration: 60 }
                    }
                    Connections { target: root; function onFailureChanged() { if (root.failure !== "") shakeAnim.restart(); } }

                    Icon { x: 16; anchors.verticalCenter: parent.verticalCenter; name: root.leaving ? "check" : "lock-outline"; size: 18; color: root.leaving ? Theme.good : Theme.muted }
                    Row {
                        anchors.centerIn: parent
                        spacing: 6
                        Repeater {
                            model: root.typed.length
                            Rectangle {
                                width: 8; height: 8; radius: 4; color: Theme.text
                                // each dot pops in
                                scale: 0
                                Component.onCompleted: scale = 1
                                Behavior on scale { NumberAnimation { duration: 220; easing.type: Easing.OutBack; easing.overshoot: 2.4 } }
                            }
                        }
                    }
                    Txt {
                        visible: root.typed.length === 0
                        anchors.centerIn: parent
                        text: root.busy ? "Checking..." : "Password"
                        color: Theme.muted
                        font.pixelSize: 14
                    }
                    TextInput {
                        id: input
                        anchors.fill: parent
                        // invisible but still an item that can hold keyboard focus (opacity 0 would not)
                        opacity: 0.01
                        color: "transparent"
                        selectionColor: "transparent"
                        echoMode: TextInput.Password
                        focus: true
                        text: root.typed
                        onTextChanged: if (text !== root.typed) { root.typed = text; root.failure = ""; }
                        Keys.onReturnPressed: root.submit()
                        Keys.onEnterPressed: root.submit()
                    }
                    Component.onCompleted: input.forceActiveFocus()
                    Connections {
                        target: root
                        function onTypedChanged() { if (root.typed === "" && input.text !== "") input.text = ""; }
                        function onLockedChanged() { if (root.locked) input.forceActiveFocus(); }
                    }
                }
                Txt {
                    anchors.horizontalCenter: parent.horizontalCenter
                    height: 20
                    text: root.failure
                    color: Theme.bad
                    font.pixelSize: 13
                    opacity: root.failure !== "" ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: 160 } }
                }
            }

            // where the big clock is (for the flight to the bar), written down once the layout has settled
            Timer { id: place; interval: 1000
                onTriggered: {
                    const nm = surf.screen ? surf.screen.name : "";
                    const p = bigTime.mapToItem(null, 0, 0), d = bigDate.mapToItem(null, 0, 0);
                    const r = Object.assign({}, root.clockRects);
                    r[nm] = { x: p.x, y: p.y, w: bigTime.implicitWidth, h: bigTime.implicitHeight, px: bigTime.font.pixelSize, dx: d.x, dy: d.y, dw: bigDate.implicitWidth, date: bigDate.text, time: bigTime.text };
                    root.clockRects = r;
                } }
            MouseArea { anchors.fill: parent; onClicked: input.forceActiveFocus() }
        }
    }
}
