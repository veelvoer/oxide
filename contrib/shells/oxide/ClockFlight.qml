// When the lock opens the big clock of the lock screen flies to the clock in the bar: it shrinks as it goes, the date drifts up and
// fades, and the bar's own clock fades in where it lands. The lock screen is gone by then (a lock cannot be drawn over the desktop),
// so this is drawn by a click-through overlay at the same place and size the lock's clock had (LockScreen writes them down).
// Where the bar's clock is comes from the small file the bar writes (see Bar.qml).
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick

Scope {
    id: root
    property var rects: ({})
    property bool flying: false
    readonly property int duration: 780

    function start(r) {
        if (!r || Object.keys(r).length === 0) return;
        rects = r;
        flying = true;
        endTimer.restart();
    }
    Timer { id: endTimer; interval: root.duration + 120; onTriggered: root.flying = false }

    Variants {
        model: Quickshell.screens
        PanelWindow {
            id: w
            required property var modelData
            screen: modelData
            readonly property var from: root.rects[modelData.name]
            property var barClock: null
            visible: root.flying && !!from && !!barClock
            color: "transparent"
            anchors { top: true; bottom: true; left: true; right: true }
            exclusionMode: ExclusionMode.Ignore
            // the overlay takes no clicks at all
            mask: Region {}
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "oxide-clock-flight"

            FileView {
                id: uiFile
                path: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/oxide-ui-" + w.modelData.name + ".json"
                printErrors: false
                onLoaded: { try { w.barClock = (JSON.parse(text()).items || []).find(i => i.id === "clock") || null; } catch (e) { w.barClock = null; } }
            }

            // read again each time a flight starts (the bar may have been rearranged)
            Connections { target: root; function onFlyingChanged() { if (root.flying) uiFile.reload(); } }

            // where the small clock's text sits in the bar: its row (the time, then the date) is centered in the module
            TextMetrics { id: tmTime; font.family: Theme.mono; font.pixelSize: 14; font.weight: Font.Medium; text: w.from ? w.from.time : "00:00" }
            TextMetrics { id: tmDate; font.pixelSize: 14; text: Qt.formatDateTime(new Date(), "ddd d MMM") }
            readonly property real rowW: tmTime.width + 10 + tmDate.width
            readonly property real toX: barClock ? barClock.x + (barClock.w - rowW) / 2 + tmTime.width / 2 : 0
            readonly property real toY: barClock ? barClock.y + barClock.h / 2 : 0

            property real t: 0
            onVisibleChanged: if (visible) { t = 0; fly.restart(); }
            NumberAnimation { id: fly; target: w; property: "t"; from: 0; to: 1; duration: root.duration; easing.type: Easing.InOutCubic }

            // the time: from the lock's place and size to the bar's
            Txt {
                id: tt
                text: w.from ? w.from.time : ""
                color: Theme.text
                font { family: Theme.mono; pixelSize: w.from ? Math.round(w.from.px + (14 - w.from.px) * w.t) : 14; weight: w.t > 0.5 ? Font.Medium : Font.Light }
                readonly property real fromCx: w.from ? w.from.x + w.from.w / 2 : 0
                readonly property real fromCy: w.from ? w.from.y + w.from.h / 2 : 0
                x: fromCx + (w.toX - fromCx) * w.t - width / 2
                y: fromCy + (w.toY - fromCy) * w.t - height / 2
                // it hands over to the bar's clock at the very end
                opacity: w.t < 0.9 ? 1 : Math.max(0, 1 - (w.t - 0.9) / 0.1)
            }
            // the date drifts up toward the bar and is gone halfway
            Txt {
                text: w.from ? w.from.date : ""
                color: Theme.muted
                font.pixelSize: 18
                x: (w.from ? w.from.dx : 0) + (w.toX + tmTime.width / 2 + 10 - (w.from ? w.from.dx : 0)) * w.t * 0.6
                y: (w.from ? w.from.dy : 0) + (w.toY - (w.from ? w.from.dy : 0)) * w.t
                opacity: Math.max(0, 1 - w.t * 2.2)
            }
        }
    }
}
