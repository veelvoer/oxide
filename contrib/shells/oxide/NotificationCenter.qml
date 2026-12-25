// Notification history: everything that came in, newest first, with do-not-disturb and clear all.
import Quickshell
import QtQuick

Pop {
    id: root
    required property var shell
    closeOnLeave: true
    // keyboard: Escape closes, Up / Down move through the list, Enter opens the chosen one (its buttons are then a Tab away),
    // Delete dismisses it
    wantsKeyboard: true
    onShownChanged: if (shown) { root.openUid = null; list.currentIndex = -1; list.forceActiveFocus(); }
    // made already open (PopLoader): onShownChanged does not run for the first value
    Component.onCompleted: if (shown) list.forceActiveFocus()
    function toggleOpen(uid) { root.openUid = root.openUid === uid ? null : uid; }
    place: "top-right"
    contentWidth: Theme.fit(380)
    contentHeight: 56 + list.height + 12
    // the row that is open to show its whole text (click it, or Enter on the chosen one); one at a time
    property var openUid: null

    Rectangle {
        anchors.fill: parent
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.expressive ? "transparent" : Theme.line

        Txt { x: 16; y: 16; text: "Notifications"; color: Theme.expressive ? Theme.accent : Theme.text; font { pixelSize: Theme.expressive ? Theme.textTitle : Theme.textBody; weight: Font.DemiBold } }
        Row {
            anchors { right: parent.right; rightMargin: 12; top: parent.top; topMargin: 10 }
            spacing: 2
            IconButton {
                icon: root.shell.dnd ? "bell-off-outline" : "bell-outline"
                active: root.shell.dnd
                tip: root.shell.dnd ? "Do not disturb is on" : "Do not disturb"
                onClicked: root.shell.dnd = !root.shell.dnd
            }
            IconButton { icon: "delete-outline"; tip: "Remove all"; onClicked: root.shell.clearNotifications() }
        }
        Rectangle { x: 12; y: 48; width: parent.width - 24; height: 1; color: Theme.line }

        ListView {
            id: list
            x: 12; y: 56
            width: parent.width - 24
            // up to about seven rows; an open row makes it taller (then it scrolls)
            height: Math.min(7 * Theme.fit(70), Math.max(contentHeight, Theme.fit(70)))
            clip: true
            focus: true
            keyNavigationEnabled: true
            currentIndex: -1
            highlightMoveDuration: Theme.fast
            model: ScriptModel { values: root.shell.allNotifications }
            Keys.onDeletePressed: if (currentIndex >= 0 && currentItem) root.shell.dismissNotification(currentItem.modelData.uid)
            Keys.onReturnPressed: if (currentIndex >= 0 && currentItem) root.toggleOpen(currentItem.modelData.uid)
            // Tab goes into the buttons of the open row first, then on to the rest of the panel
            Keys.onTabPressed: e => {
                const row = currentItem;
                e.accepted = !!row && row.open && [list, row].includes(list.Window.activeFocusItem) && row.focusButtons();
            }
            Keys.onEnterPressed: if (currentIndex >= 0 && currentItem) root.toggleOpen(currentItem.modelData.uid)
            delegate: Item {
                id: nrow
                required property var modelData
                required property int index
                readonly property bool canOpen: modelData.canOpen || modelData.file !== ""
                readonly property bool open: root.openUid !== null && root.openUid === modelData.uid
                function focusButtons() {
                    for (const c of buttons.children) if (c.visible && c.activeFocusOnTab) { c.forceActiveFocus(Qt.TabFocusReason); return true; }
                    return false;
                }
                width: list.width
                height: open ? Math.max(Theme.fit(70), texts.implicitHeight + 16) : Theme.fit(70)
                Behavior on height { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
                clip: true
                Arrive { when: root.shown; order: nrow.index + 1 }
                // the row chosen with the keyboard
                Rectangle {
                    anchors.fill: parent
                    radius: Theme.rBox
                    color: nrow.ListView.isCurrentItem && list.activeFocus ? Theme.raised : Theme.clear(Theme.raised)
                    Behavior on color { ColorAnimation { duration: Theme.fast } }
                }
                // a click opens the row to show the whole text, another click closes it
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: { list.currentIndex = nrow.index; root.toggleOpen(nrow.modelData.uid); }
                }
                NotificationPicture { id: picture; x: 6; y: Theme.fit(16); entry: nrow.modelData }
                // app-provided text is shown as plain text: no markup, no images, no links
                Column {
                    id: texts
                    x: picture.x + picture.width + 10; y: 8
                    width: parent.width - x - 38
                    spacing: 2
                    Txt { text: modelData.appName; textFormat: Text.PlainText; color: Theme.muted; font.pixelSize: Theme.textSmall }
                    Txt {
                        width: parent.width; text: modelData.summary; textFormat: Text.PlainText
                        elide: Text.ElideRight; wrapMode: nrow.open ? Text.Wrap : Text.NoWrap
                        color: Theme.text; font { pixelSize: Theme.textBody; weight: Font.DemiBold }
                    }
                    Txt {
                        visible: modelData.body !== ""; width: parent.width; textFormat: Text.PlainText
                        text: nrow.open ? modelData.body : modelData.body.replace(/\s+/g, " ")
                        elide: nrow.open ? Text.ElideNone : Text.ElideRight; wrapMode: nrow.open ? Text.Wrap : Text.NoWrap
                        color: Theme.muted; font.pixelSize: Theme.textSmall
                    }
                    NotificationProgress { visible: modelData.progress >= 0 && (nrow.open || modelData.body === ""); width: parent.width; value: modelData.progress }
                    // what the app offers, as long as it still listens
                    Flow {
                        id: buttons
                        visible: nrow.open && (nrow.canOpen || modelData.actions.length > 0)
                        width: parent.width
                        spacing: 6
                        topPadding: 4
                        Chip { visible: nrow.canOpen; label: "Open"; onClicked: { root.dismissed(); root.shell.notifications.activate(nrow.modelData); } }
                        Repeater {
                            model: nrow.open ? nrow.modelData.actions : []
                            Chip {
                                required property var modelData
                                label: modelData.text
                                onClicked: root.shell.notifications.invoke(nrow.modelData, modelData.id)
                            }
                        }
                    }
                }
                IconButton {
                    anchors { right: parent.right; top: parent.top; topMargin: (Theme.fit(70) - height) / 2 }
                    icon: "close"
                    tip: "Remove"
                    onClicked: root.shell.dismissNotification(modelData.uid)
                }
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.alpha(Theme.line, 0.6) }
            }
        }
        Txt { visible: list.count === 0; x: 16; y: 68; text: root.shell.dnd ? "Do not disturb is on." : "Nothing new."; color: Theme.muted; font.pixelSize: Theme.textBody }
    }
}
