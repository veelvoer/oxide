// The looks of the on-screen keyboard (see PadKeyState.qml): `keys` is the state it shows. Works with the mouse too.
import QtQuick

Column {
    id: root
    required property var keys
    property real u: 1                    // size of everything
    property real ts: u                   // size of the text
    property color fg: Theme.text
    property color key: Theme.alpha(Theme.text, 0.1)
    property color accent: Theme.accent
    property color ink: Theme.ink
    property bool active: true
    readonly property real one: 96 * u
    readonly property real full: one * 10 + 90 * u
    spacing: 10 * u
    Repeater {
        model: root.keys.rows
        Row {
            id: line
            required property var modelData
            required property int index
            spacing: 10 * root.u
            Repeater {
                model: line.modelData
                Rectangle {
                    required property string modelData
                    required property int index
                    readonly property bool sel: root.active && root.keys.y === line.index && root.keys.col === index
                    width: (root.full - (line.modelData.length - 1) * line.spacing) / line.modelData.length
                    height: 74 * root.u; radius: 20 * root.u
                    color: sel ? root.accent : root.key
                    Txt { anchors.centerIn: parent; text: modelData; color: parent.sel ? root.ink : root.fg; font.pixelSize: 28 * root.ts; font.weight: Font.Medium }
                    MouseArea { anchors.fill: parent; onClicked: { root.keys.y = line.index; root.keys.x = index; root.keys.press(); } }
                }
            }
        }
    }
}
