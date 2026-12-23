// A small tooltip: shows `text` after 500 ms while `hovered` is true, in the theme's colours, below the bar (above
// it when the bar is at the bottom). It is a click-through popup that exists only while shown, so it never takes a
// click or the pointer. Use inside a bar control: `Tip { text: "Notifications"; hovered: mouse.containsMouse }`.
// It needs the bar window: pass `window`, or it finds the nearest parent that has one (Lane and bar modules do).
import Quickshell
import QtQuick

Item {
    id: tip
    property string text: ""
    property bool hovered: false
    property Item target: parent
    property var window: null
    property int delay: 500

    property bool open: false
    property var host: null
    function findWindow() {
        if (tip.window) return tip.window;
        for (let p = tip.parent; p; p = p.parent)
            if (p.window !== undefined && p.window) return p.window;
        return null;
    }

    Timer {
        interval: tip.delay
        running: tip.hovered && tip.text !== "" && !tip.open
        onTriggered: { tip.host = tip.findWindow(); tip.open = tip.host !== null && tip.target !== null; }
    }
    onHoveredChanged: if (!hovered) open = false
    onTextChanged: if (text === "") open = false

    LazyLoader {
        active: tip.open
        PopupWindow {
            id: pw
            readonly property point at: tip.target ? tip.target.mapToItem(null, 0, 0) : Qt.point(0, 0)
            anchor.window: tip.host
            anchor.rect.x: Math.round(pw.at.x + (tip.target ? tip.target.width : 0) / 2 - implicitWidth / 2)
            anchor.rect.y: BarConfig.position === "bottom" ? Math.round(pw.at.y - implicitHeight - 6)
                                                           : Math.round(pw.at.y + (tip.target ? tip.target.height : 0) + 6)
            implicitWidth: label.implicitWidth + 16
            implicitHeight: label.implicitHeight + 10
            color: "transparent"
            visible: true
            // empty input region: the pointer and clicks go through to whatever is under it
            mask: Region {}
            Rectangle {
                anchors.fill: parent
                radius: Theme.rControl === 999 ? height / 2 : Theme.rControl
                color: Theme.surfaceHigh
                border.color: Theme.line
                Txt {
                    id: label
                    anchors.centerIn: parent
                    text: tip.text
                    textFormat: Text.PlainText
                    color: Theme.text
                    font.pixelSize: Theme.textSmall
                }
            }
        }
    }
}
