// Arrange the lock screen: it is shown full screen, as it will look, and you drag the elements around like on a phone's home screen
// (scroll over one to make it bigger or smaller). The chips at the bottom switch elements on and off; Save keeps the arrangement
// (~/.config/oxide/lockscreen.json), Cancel (or Escape) throws it away, Reset goes back to the first arrangement.
// Open it from Settings > Lock screen, or `oxide-ctl ipc shell editLock`.
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import Oxide

Scope {
    id: root
    property bool shown: false
    function open() { shown = true; }
    function close() { shown = false; }

    Loader {
        active: root.shown
        sourceComponent: PanelWindow {
            id: win
            screen: OxideState.activeScreen || Quickshell.screens[0]
            color: "black"
            anchors { top: true; bottom: true; left: true; right: true }
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "oxide-lock-editor"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

            property real shownT: 0
            Component.onCompleted: shownT = 1
            Behavior on shownT { NumberAnimation { duration: 240; easing.type: Easing.OutCubic } }

            FileView { id: out; path: Theme.configDir + "/lockscreen.json" }

            Item {
            id: wrap
            anchors.fill: parent
            opacity: win.shownT
            LockBackdrop { anchors.fill: parent }
            LockItems {
                id: items
                anchors.fill: parent
                editing: true
                follow: false
                enter: 1
                // a click on the empty screen chooses nothing
                MouseArea { anchors.fill: parent; z: -1; onClicked: items.selected = "" }
            }

            Item {
                anchors.fill: parent
                focus: true
                Keys.onEscapePressed: root.close()
            }

            Txt {
                anchors { top: parent.top; horizontalCenter: parent.horizontalCenter; topMargin: 28 }
                text: "Drag to move. Scroll over an element to size it."
                opacity: 0.8
                font.pixelSize: 14
            }

            // the toolbar
            Rectangle {
                id: bar
                anchors { bottom: parent.bottom; horizontalCenter: parent.horizontalCenter; bottomMargin: 28 + (1 - win.shownT) * 40 }
                width: Math.min(parent.width - 48, 880)
                height: tools.childrenRect.height + 28
                radius: 16
                color: Theme.alpha(Theme.surface, 0.92)
                border.color: Theme.line
                Flow {
                    id: tools
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 16 }
                    spacing: 8
                    Repeater {
                        model: ["clock", "date", "greeting", "field", "media", "battery", "note", "glyph"]
                        Chip {
                            required property string modelData
                            label: items.names[modelData]
                            readonly property bool placed: !!items.get(modelData, "shown")
                            on: placed
                            enabled: modelData !== "field"
                            opacity: enabled ? 1 : 0.6
                            onClicked: { items.set(modelData, "shown", !placed); if (!placed) items.selected = modelData; }
                        }
                    }
                    // the note's words
                    Rectangle {
                        visible: items.selected === "note"
                        width: 180; height: 30; radius: 15
                        color: Theme.raised
                        border.color: noteIn.activeFocus ? Theme.accent : Theme.line
                        TextInput {
                            id: noteIn
                            anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                            verticalAlignment: TextInput.AlignVCenter
                            color: Theme.text
                            font.family: Theme.sans; font.pixelSize: 13
                            text: items.noteTxt
                            onTextEdited: items.set("note", "txt", text)
                            selectByMouse: true
                        }
                    }
                    Chip { label: "Reset"; onClicked: items.reset() }
                    Chip { label: "Cancel"; onClicked: root.close() }
                    Chip {
                        icon: "check"; label: "Save"; on: true
                        onClicked: { out.setText(JSON.stringify({ items: items.dump() }, null, 2)); root.close(); }
                    }
                }
            }
            }
        }
    }
}
