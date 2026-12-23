// Sticky keys: a pill with the modifiers that are on for the next key (outlined) or locked (filled), e.g. "Shift Ctrl".
// Takes no room while none is on. Lane.qml puts it before the status button by itself.
import QtQuick
import Oxide

Row {
    id: root
    property var opts: ({})
    property var shell
    readonly property bool wanted: OxideState.sticky.length > 0
    readonly property var names: ({ "shift": "Shift", "ctrl": "Ctrl", "alt": "Alt", "super": "Super" })
    spacing: 4
    Repeater {
        model: OxideState.sticky
        Rectangle {
            required property string modelData
            readonly property bool locked: OxideState.stickyLocked.indexOf(modelData) >= 0
            anchors.verticalCenter: parent ? parent.verticalCenter : undefined
            implicitHeight: 22
            implicitWidth: label.implicitWidth + 16
            width: implicitWidth
            height: implicitHeight
            radius: height / 2
            color: locked ? Theme.accent : "transparent"
            border { width: locked ? 0 : 2; color: Theme.accent }
            Txt {
                id: label
                anchors.centerIn: parent
                text: root.names[parent.modelData] || parent.modelData
                color: parent.locked ? Theme.ink : Theme.text
                font { pixelSize: Theme.textSmall; weight: Font.DemiBold }
            }
        }
    }
}
