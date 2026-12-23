// Binding mode: a pill with the name of the mode in force (a [[mode]] of oxide.toml, e.g. "resize", entered with its
// key and left with Escape). Takes no room while no mode is active. Lane.qml puts it after the workspaces by itself.
import QtQuick
import Oxide

Rectangle {
    id: pill
    property var opts: ({})
    property var shell
    readonly property bool wanted: OxideState.mode !== ""
    implicitHeight: 22
    implicitWidth: label.implicitWidth + 20
    radius: height / 2
    color: Theme.accent
    Txt {
        id: label
        anchors.centerIn: parent
        text: OxideState.mode
        color: Theme.ink
        font { pixelSize: Theme.textSmall; weight: Font.DemiBold }
    }
}
