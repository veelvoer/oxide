// The picture of a notification: what the app sent with it (a face, a cover, a screenshot), else the app's icon, else a bell.
import Quickshell
import Quickshell.Widgets
import QtQuick

Item {
    id: root
    // the entry of Notifications.qml
    property var entry: null
    property real size: Theme.fit(38)
    width: size; height: size

    ClippingRectangle {
        anchors.fill: parent
        visible: photo.status === Image.Ready
        radius: Math.min(Theme.rBox, 12)
        color: "transparent"
        Image {
            id: photo
            anchors.fill: parent
            source: root.entry ? root.entry.image : ""
            sourceSize: Qt.size(root.size * 2, root.size * 2)
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
        }
    }
    Image {
        id: icon
        anchors.centerIn: parent
        width: Theme.fit(28); height: width
        visible: photo.status !== Image.Ready && status === Image.Ready
        source: root.entry ? root.entry.icon : ""
        sourceSize: Qt.size(width * 2, height * 2)
        fillMode: Image.PreserveAspectFit
        asynchronous: true
    }
    Icon { anchors.centerIn: parent; visible: photo.status !== Image.Ready && icon.status !== Image.Ready; name: "bell-outline"; size: 20; color: Theme.muted }
}
