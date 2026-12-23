// Lock screen: the desktop's picture blurred and a bit darker, and the elements you arranged (LockItems.qml, edited in LockEditor.qml,
// default: clock, date, greeting, password field). The password is checked by PAM, like a login.
// Lock with `oxide-ctl lock` (Super+N). If the shell restarts while locked it takes the lock back over (a marker file in
// $XDG_RUNTIME_DIR remembers it). Emergency from another TTY: `oxide-ctl unlock`.
//
// It moves: everything comes in when you lock, the dots of the password pop in, a wrong password shakes the field, and when it opens
// everything but the clock fades while the clock itself flies to the clock in the bar and lands exactly on it (the lock is taken
// away at that moment, and the bar's clock is right there).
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
    // the password was right: the lock plays its goodbye, then it opens
    property bool leaving: false
    readonly property int flightMs: 720 * Theme.motionScale
    // one marker per compositor (a nested test window must not lock the real session)
    readonly property string marker: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/oxide-locked-" + (Quickshell.env("WAYLAND_DISPLAY") || "x")

    function lock() { if (!locked) { markerSet.running = true; leaving = false; locked = true; typed = ""; failure = ""; } }
    function unlocked() { locked = false; leaving = false; typed = ""; failure = ""; busy = false; markerClear.running = true; }

    Process { id: markerSet; command: ["touch", root.marker] }
    Process { id: markerClear; command: ["rm", "-f", root.marker] }
    // the shell was restarted while the screen was locked: lock again at once
    FileView {
        path: root.marker
        onLoaded: if (!root.locked) { root.locked = true; }
    }
    Timer { id: leaveTimer; interval: root.flightMs + 40; onTriggered: root.unlocked() }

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
            Component.onCompleted: enter = 1
            Behavior on enter { NumberAnimation { duration: 900 * Theme.motionScale; easing.type: Easing.OutCubic } }

            // 0 -> 1 while the lock opens: the clock flies to the bar
            property real flightT: 0
            NumberAnimation { id: flightAnim; target: surf; property: "flightT"; from: 0; to: 1; duration: root.flightMs; easing.type: Easing.InOutCubic }

            LockBackdrop { anchors.fill: parent }

            LockItems {
                id: items
                anchors.fill: parent
                lock: root
                enter: surf.enter
                flight: surf.flightT
                flightTo: surf.barSpot
                flightScale: surf.barScale
            }

            // where the bar's clock is on this screen (the bar writes it down, see Bar.qml and Lane.qml)
            FileView {
                id: uiFile
                path: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/oxide-ui-" + (surf.screen ? surf.screen.name : "") + ".json"
                printErrors: false
                onLoaded: surf.readBar(text())
            }
            property point barSpot: Qt.point(width / 2, 18)
            property real barScale: 0.12
            function readBar(t) {
                try {
                    const m = JSON.parse(t);
                    const c = (m.items || []).find(i => i.id === "clock");
                    const b = m.bar || { x: 0, y: 0, w: width, h: 36 };
                    if (c) barSpot = Qt.point(c.tx !== undefined ? c.tx : c.x + c.w / 2, c.ty !== undefined ? c.ty : c.y + c.h / 2);
                    else barSpot = Qt.point(b.x + b.w / 2, b.y + b.h / 2);
                } catch (e) {}
                // the clock is drawn at 14 px in the bar
                barScale = 14 / Math.max(1, items.clockPx * (items.get("clock", "sc") || 1));
            }
            Connections {
                target: root
                function onLeavingChanged() { if (root.leaving) { uiFile.reload(); flightAnim.restart(); } }
            }

            MouseArea { anchors.fill: parent; z: -1 }
        }
    }
}
