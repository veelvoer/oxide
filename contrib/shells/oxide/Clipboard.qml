// Clipboard history. A background watcher (oxide-ctl clip watch, started in shell.qml) stores what you copy;
// this panel searches it, pastes an entry back into the clipboard, pins or deletes entries.
import Quickshell
import Quickshell.Io
import QtQuick

Pop {
    id: root
    place: "center"
    contentWidth: Theme.fit(520)
    contentHeight: 28 + Theme.fit(44) + Math.min(8, Math.max(items.length, 1)) * Theme.fit(56) + Theme.fit(52)
    wantsKeyboard: true

    property var items: []
    property string query: ""
    readonly property var shownItems: {
        const q = query.trim().toLowerCase();
        return q === "" ? items : items.filter(e => e.kind === "text" && e.preview.toLowerCase().includes(q));
    }

    onShownChanged: if (shown) { query = ""; input.text = ""; input.forceActiveFocus(); list.currentIndex = 0; refresh(); }

    function refresh() { lister.running = true; }
    function act(args) { runner.command = ["oxide-ctl", "clip"].concat(args); runner.running = true; }
    function pick(e) { act(["copy", e.id]); root.dismissed(); }

    Process {
        id: lister
        command: ["oxide-ctl", "clip", "list"]
        stdout: StdioCollector {
            onStreamFinished: { try { root.items = JSON.parse(text); } catch (e) { root.items = []; } }
        }
    }
    Process { id: runner; onExited: root.refresh() }

    Rectangle {
        anchors.fill: parent
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.expressive ? "transparent" : Theme.line

        Rectangle {
            x: 12; y: 12
            width: parent.width - 24; height: Theme.fit(44)
            radius: Math.min(Theme.rField, height / 2)
            color: Theme.field
            Arrive { when: root.shown; order: 0 }
            Icon { x: 14; anchors.verticalCenter: parent.verticalCenter; name: "magnify"; size: 18; color: Theme.muted }
            TextInput {
                id: input
                x: 42
                width: parent.width - 56
                anchors.verticalCenter: parent.verticalCenter
                color: Theme.text
                selectionColor: Theme.accent
                font.pixelSize: Theme.textBody
                clip: true
                onTextChanged: { root.query = text; list.currentIndex = 0; }
                Keys.onDownPressed: list.currentIndex = Math.min(list.count - 1, list.currentIndex + 1)
                Keys.onUpPressed: list.currentIndex = Math.max(0, list.currentIndex - 1)
                Keys.onReturnPressed: { const e = root.shownItems[list.currentIndex]; if (e) root.pick(e); }
                Keys.onDeletePressed: { const e = root.shownItems[list.currentIndex]; if (e) root.act(["delete", e.id]); }
            }
            Txt { visible: input.text === ""; x: 42; anchors.verticalCenter: parent.verticalCenter; text: "Search what you copied"; color: Theme.muted; font.pixelSize: Theme.textBody }
        }

        ListView {
            id: list
            x: 12; y: 20 + Theme.fit(44)
            width: parent.width - 24
            height: Math.min(8, Math.max(root.shownItems.length, 1)) * Theme.fit(56)
            model: root.shownItems
            clip: true
            currentIndex: 0
            // one highlight that glides to the selected row
            highlightFollowsCurrentItem: !Theme.expressive
            highlight: Rectangle {
                width: list.width
                y: Theme.expressive && list.currentItem ? list.currentItem.y : y
                height: Theme.expressive && list.currentItem ? list.currentItem.height : height
                radius: Theme.expressive ? 28 : Theme.rBox
                color: Theme.expressive ? Theme.secondaryContainer : Theme.alpha(Theme.accent, 0.2)
                Behavior on y { enabled: Theme.expressive; NumberAnimation { duration: Theme.fastMs; easing.type: Theme.spatialType; easing.overshoot: 1.0 } }
            }
            highlightMoveDuration: 150 * Theme.motionScale
            highlightMoveVelocity: -1
            highlightResizeDuration: 150 * Theme.motionScale
            onCurrentIndexChanged: positionViewAtIndex(currentIndex, ListView.Contain)
            delegate: Rectangle {
                id: row
                required property var modelData
                required property int index
                width: list.width
                height: Theme.fit(56)
                radius: Theme.rBox
                color: "transparent"
                Behavior on color { ColorAnimation { duration: Theme.fast } }

                Image {
                    visible: row.modelData.kind === "image"
                    x: 10; anchors.verticalCenter: parent.verticalCenter
                    width: 60; height: 40
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    source: row.modelData.kind === "image" ? "file://" + row.modelData.path : ""
                    sourceSize.height: 80
                }
                Txt {
                    x: row.modelData.kind === "image" ? 80 : 14
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - x - 76
                    text: row.modelData.kind === "image" ? "Image, " + Math.round(row.modelData.size / 1024) + " KB" : row.modelData.preview.trim().replace(/\s+/g, " ")
                    elide: Text.ElideRight
                    maximumLineCount: 2
                    wrapMode: Text.Wrap
                    color: Theme.text
                    font.pixelSize: Theme.textLabel
                }
                Row {
                    anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    spacing: 2
                    opacity: hover.hovered || row.modelData.pinned || ListView.isCurrentItem ? 1 : 0
                    IconButton {
                        icon: row.modelData.pinned ? "pin" : "pin-outline"
                        active: row.modelData.pinned
                        tip: row.modelData.pinned ? "Unpin" : "Pin"
                        onClicked: root.act(["pin", row.modelData.id])
                    }
                    IconButton { icon: "delete-outline"; tip: "Remove"; onClicked: root.act(["delete", row.modelData.id]) }
                }
                HoverHandler { id: hover; onPointChanged: if (hovered) list.currentIndex = row.index }
                TapHandler { onTapped: { list.currentIndex = row.index; root.pick(row.modelData); } }
                Arrive { when: root.shown; order: row.index + 1 }
                Elastic { radius: 28 }
            }
        }

        Txt {
            visible: root.shownItems.length === 0
            x: 24; y: 32 + Theme.fit(44)
            text: root.query === "" ? "Nothing copied yet." : "No matches."
            color: Theme.muted
            font.pixelSize: Theme.textLabel
        }

        Rectangle { x: 12; y: parent.height - Theme.fit(48); width: parent.width - 24; height: 1; color: Theme.line }
        Txt {
            x: 16; y: parent.height - Theme.fit(34)
            text: "Enter to paste back, Delete to remove"
            color: Theme.muted
            font.pixelSize: Theme.textSmall
        }
        Txt {
            anchors { right: parent.right; rightMargin: 16 }
            y: parent.height - Theme.fit(34)
            text: "Clear all"
            color: clearAll.containsMouse ? Theme.text : Theme.muted
            font.pixelSize: Theme.textSmall
            PressArea { id: clearAll; anchors.margins: -6; tip: "Remove everything that is not pinned"; onActivated: root.act(["clear"]) }
        }
    }
}
