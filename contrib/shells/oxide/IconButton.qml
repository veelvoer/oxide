// Square-ish icon button: hover fill, optional highlighted state. No bounce.
import QtQuick

Rectangle {
    id: root
    property string icon: ""
    property bool active: false
    property color tint: Theme.muted
    property real iconSize: 17
    // a tooltip after a short hover (icon-only buttons in the bar should say what they do)
    property string tip: ""
    signal clicked()
    signal rightClicked()

    implicitWidth: Theme.expressive ? 34 : 30
    implicitHeight: Theme.expressive ? 32 : 28
    // Expressive: round; pressing squashes it into a rounded square and back (a shape morph)
    radius: Theme.expressive ? (mouse.pressed ? 10 : height / 2) : Theme.rControl
    color: active ? (Theme.expressive ? Theme.container : Theme.alpha(Theme.accent, 0.2))
         : (mouse.containsMouse ? (Theme.expressive ? Theme.surfaceHighest : Theme.raised) : Theme.clear(Theme.raised))
    Behavior on color { ColorAnimation { duration: Theme.fast } }
    // keyboard: Tab reaches it, Space / Enter press it; disabled: dimmed and inert
    activeFocusOnTab: true
    Keys.onPressed: e => {
        if (e.key === Qt.Key_Space || e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { root.clicked(); e.accepted = true; }
    }
    opacity: enabled ? 1 : 0.38
    Behavior on radius { NumberAnimation { duration: Theme.normal; easing.type: Theme.spatialType; easing.overshoot: 1.6 } }

    Icon {
        anchors.centerIn: parent
        name: root.icon
        size: root.iconSize
        color: root.active ? (Theme.expressive ? Theme.onContainer : Theme.accent) : (mouse.containsMouse ? Theme.text : root.tint)
    }
    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onClicked: m => m.button === Qt.RightButton ? root.rightClicked() : root.clicked()
    }
    Elastic { radius: root.radius }
    FocusRing {}
    Tip { text: root.tip; hovered: mouse.containsMouse }
}
