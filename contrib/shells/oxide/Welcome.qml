// First run: a one-time welcome card at the first login with three short hints. It is shown once: "Got it" (or "Show me
// the shortcuts") writes $XDG_STATE_HOME/oxide/welcome-seen, and the card never shows while that file exists. The
// shell does not load it in the console session, and it hides while the screen is locked (`blocked`).
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import Oxide

PanelWindow {
    id: win
    // the lock screen is up: never show over (or under) it
    property bool blocked: false
    readonly property string stateDir: (Quickshell.env("XDG_STATE_HOME") || (Quickshell.env("HOME") + "/.local/state")) + "/oxide"
    // only once the check is done: "seen" is unknown until the file was looked for
    property bool checked: false
    property bool seen: true
    property bool closed: false
    readonly property bool on: checked && !seen && !closed && !blocked
    property real t: on ? 1 : 0
    Behavior on t { NumberAnimation { duration: Theme.slow; easing.type: Theme.spatialType; easing.overshoot: Theme.overshoot } }

    FileView {
        path: win.stateDir + "/welcome-seen"
        printErrors: false
        onLoaded: { win.seen = true; win.checked = true; }
        onLoadFailed: { win.seen = false; win.checked = true; }
    }

    function done() {
        closed = true;
        Quickshell.execDetached(["sh", "-c", "mkdir -p \"$1\" && : > \"$1/welcome-seen\"", "sh", win.stateDir]);
    }
    function showShortcuts() {
        done();
        // the same HUD that holding Super shows, held open for a few seconds (Hud.qml)
        OxideState.hudShown = true;
    }

    screen: OxideState.activeScreen
    visible: on || t > 0.01
    color: "transparent"
    // under the bar (the update notes, WhatsNew, sit at the bottom)
    anchors { top: true }
    margins.top: BarConfig.barSpace + 24
    implicitWidth: 520
    implicitHeight: card.height + 8
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "oxide-welcome"

    Rectangle {
        id: card
        width: parent.width
        height: col.implicitHeight + 32
        y: -(1 - win.t) * 30
        opacity: Math.min(1, win.t)
        scale: 0.96 + 0.04 * win.t
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.alpha(Theme.accent, 0.55)
        Column {
            id: col
            x: 18; y: 16
            width: parent.width - 36
            spacing: 10
            Row {
                spacing: 10
                Rectangle {
                    width: 32; height: 32; radius: 16
                    color: Theme.alpha(Theme.accent, 0.18)
                    Icon { anchors.centerIn: parent; name: "oxide"; size: 18; color: Theme.accent }
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    Txt { text: "Welcome to Oxide"; font { pixelSize: Theme.textBody + 1; weight: Font.DemiBold } }
                    Txt { text: "Three things to know"; color: Theme.muted; font.pixelSize: Theme.textSmall }
                }
            }
            Repeater {
                model: [
                    "Hold Super for all shortcuts",
                    "Super+R apps · Super+, settings · Super+Z quick settings",
                    "Change the look in Settings > Theme"
                ]
                Row {
                    id: step
                    required property string modelData
                    required property int index
                    width: col.width
                    spacing: 10
                    Rectangle {
                        width: 22; height: 22; radius: 11
                        color: Theme.raised
                        Txt { anchors.centerIn: parent; text: step.index + 1; color: Theme.muted; font { pixelSize: Theme.textSmall; family: Theme.mono } }
                    }
                    Txt {
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - 32
                        wrapMode: Text.Wrap
                        text: step.modelData
                        font.pixelSize: Theme.textBody
                    }
                }
            }
            Row {
                spacing: 8
                topPadding: 4
                Chip { icon: "check"; label: "Got it"; on: true; onClicked: win.done() }
                Chip { label: "Show me the shortcuts"; onClicked: win.showShortcuts() }
            }
        }
    }
}
