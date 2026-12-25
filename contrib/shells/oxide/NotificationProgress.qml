// How far along something is (the "value" hint of a notification, 0 to 100): a thin bar with the number behind it.
import QtQuick

Item {
    id: root
    property int value: 0
    implicitHeight: Math.max(6, number.implicitHeight)
    Rectangle {
        id: track
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width - Theme.fit(44); height: 6; radius: 3
        color: Theme.expressive ? Theme.surfaceHighest : Theme.raised
        Rectangle {
            width: Math.max(root.value > 0 ? height : 0, track.width * root.value / 100); height: parent.height; radius: 3
            color: Theme.accent
            Behavior on width { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
        }
    }
    Txt { id: number; anchors { right: parent.right; verticalCenter: parent.verticalCenter } text: root.value + "%"; color: Theme.muted; font { family: Theme.mono; pixelSize: Theme.textSmall } }
}
