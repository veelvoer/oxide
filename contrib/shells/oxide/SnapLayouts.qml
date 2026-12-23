// Snap layouts (floating mode): a small picture of the screen with the places a window can snap to (halves, quarters, the
// whole screen). Click a place and the focused window goes there. Open with Super+Z; Escape or a click outside closes it.
import Quickshell
import Quickshell.Wayland
import QtQuick
import Oxide

Scope {
    id: root
    property bool shown: false
    function toggle() { shown = !shown; }
    function close() { shown = false; }
    // [name for the compositor, x, y, w, h] as fractions of the screen
    readonly property var layouts: [
        { name: "Halves", zones: [["left", 0, 0, 0.5, 1], ["right", 0.5, 0, 0.5, 1]] },
        { name: "Quarters", zones: [["tl", 0, 0, 0.5, 0.5], ["tr", 0.5, 0, 0.5, 0.5], ["bl", 0, 0.5, 0.5, 0.5], ["br", 0.5, 0.5, 0.5, 0.5]] },
        { name: "Whole", zones: [["max", 0, 0, 1, 1]] }
    ]

    Loader {
        active: root.shown
        sourceComponent: PanelWindow {
            id: win
            screen: OxideState.activeScreen || Quickshell.screens[0]
            color: Qt.rgba(0, 0, 0, 0.35 * t)
            anchors { top: true; bottom: true; left: true; right: true }
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "oxide-snap-layouts"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
            property real t: 0
            Component.onCompleted: t = 1
            Behavior on t { NumberAnimation { duration: 180 * Theme.motionScale; easing.type: Easing.OutCubic } }

            MouseArea { anchors.fill: parent; onClicked: root.close() }
            Item { focus: true; Keys.onEscapePressed: root.close() }

            Rectangle {
                anchors.centerIn: parent
                width: row.width + 40; height: row.height + 56
                radius: Theme.rPop
                color: Theme.alpha(Theme.surface, 0.96)
                border.color: Theme.line
                opacity: win.t
                scale: 0.94 + 0.06 * win.t
                Txt { x: 20; y: 14; text: "Snap the window to ..."; color: Theme.muted; font.pixelSize: Theme.textSmall }
                Row {
                    id: row
                    x: 20; y: 40
                    spacing: 18
                    Repeater {
                        model: root.layouts
                        Column {
                            required property var modelData
                            spacing: 8
                            Rectangle {
                                width: 150; height: 94; radius: Theme.rBox
                                color: Theme.alpha(Theme.text, 0.06)
                                border.color: Theme.line
                                Repeater {
                                    model: modelData.zones
                                    Rectangle {
                                        required property var modelData
                                        x: 4 + modelData[1] * (parent.width - 8) + 1.5; y: 4 + modelData[2] * (parent.height - 8) + 1.5
                                        width: modelData[3] * (parent.width - 8) - 3; height: modelData[4] * (parent.height - 8) - 3
                                        radius: Theme.rControl
                                        color: zone.containsMouse ? Theme.accent : Theme.alpha(Theme.text, 0.14)
                                        Behavior on color { ColorAnimation { duration: 120 * Theme.motionScale } }
                                        MouseArea {
                                            id: zone
                                            anchors.fill: parent
                                            hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: { OxideState.dispatch({ "type": "snap_window", "arg": modelData[0] }); root.close(); }
                                        }
                                    }
                                }
                            }
                            Txt { anchors.horizontalCenter: parent.horizontalCenter; text: modelData.name; color: Theme.muted; font.pixelSize: Theme.textSmall }
                        }
                    }
                }
            }
        }
    }
}
