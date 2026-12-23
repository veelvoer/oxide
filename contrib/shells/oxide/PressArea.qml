// Makes any box a button: put `PressArea { onActivated: ... }` inside it instead of a MouseArea. Tab reaches it, Space / Enter
// press it, it draws the focus ring around the box and can show a tooltip. Not enabled: skipped by Tab and the pointer
// (the box itself dims: `opacity: press.enabled ? 1 : 0.38`).
import QtQuick

MouseArea {
    id: press
    property string tip: ""
    signal activated()
    anchors.fill: parent
    hoverEnabled: true
    cursorShape: Qt.PointingHandCursor
    activeFocusOnTab: enabled
    onClicked: press.activated()
    Keys.onPressed: e => {
        if (e.key === Qt.Key_Space || e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { press.activated(); e.accepted = true; }
    }
    FocusRing { baseRadius: press.parent && press.parent.radius !== undefined ? press.parent.radius : Theme.rControl }
    Tip { text: press.tip; hovered: press.containsMouse }
}
