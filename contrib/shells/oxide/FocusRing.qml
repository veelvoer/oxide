// The keyboard focus ring of a control: 2 px in the accent, just outside the control, following its radius.
// Put it inside the control: `FocusRing {}` (shows while the parent has active focus) or set `shown` yourself.
import QtQuick

Rectangle {
    property Item target: parent
    property bool shown: target ? target.activeFocus : false
    property real baseRadius: target && target.radius !== undefined ? target.radius : 0
    anchors.fill: parent
    anchors.margins: -3
    radius: baseRadius >= 999 ? height / 2 : baseRadius + 3
    color: "transparent"
    border.width: 2
    border.color: Theme.accent
    visible: shown
    z: 100
}
