// Month calendar popup.
import QtQuick

Pop {
    id: root
    closeOnLeave: true
    // keyboard: Escape closes, Left / Right (Page Up / Page Down) change the month, Home goes back to this month
    wantsKeyboard: true
    place: "top-center"
    contentWidth: Theme.fit(330)
    contentHeight: 58 + Theme.fit(28) + 6 * Theme.fit(40) + 52

    property date shownMonth: new Date()
    onShownChanged: if (shown) { shownMonth = new Date(); keys.forceActiveFocus(); }
    Component.onCompleted: if (shown) keys.forceActiveFocus()
    function step(n) { shownMonth = new Date(shownMonth.getFullYear(), shownMonth.getMonth() + n, 1); }
    Item {
        id: keys
        focus: true
        Keys.onPressed: e => {
            if (e.key === Qt.Key_Left || e.key === Qt.Key_PageUp) { root.step(-1); e.accepted = true; }
            else if (e.key === Qt.Key_Right || e.key === Qt.Key_PageDown) { root.step(1); e.accepted = true; }
            else if (e.key === Qt.Key_Home) { root.shownMonth = new Date(); e.accepted = true; }
        }
    }

    readonly property var monthStart: new Date(shownMonth.getFullYear(), shownMonth.getMonth(), 1)
    // Monday-first offset of the 1st
    readonly property int offset: (monthStart.getDay() + 6) % 7
    readonly property int days: new Date(shownMonth.getFullYear(), shownMonth.getMonth() + 1, 0).getDate()

    Rectangle {
        anchors.fill: parent
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.expressive ? "transparent" : Theme.line

        Item {
            id: head
            x: 18; y: 14; width: parent.width - 36; height: 40
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                text: Qt.formatDate(root.shownMonth, "MMMM yyyy")
                color: Theme.text
                font { pixelSize: Theme.textTitle; weight: Font.DemiBold }
            }
            Row {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                IconButton { icon: "chevron-left"; tip: "Previous month"; onClicked: root.shownMonth = new Date(root.shownMonth.getFullYear(), root.shownMonth.getMonth() - 1, 1) }
                IconButton { icon: "chevron-right"; tip: "Next month"; onClicked: root.shownMonth = new Date(root.shownMonth.getFullYear(), root.shownMonth.getMonth() + 1, 1) }
            }
        }
        Row {
            x: 18; y: 62; width: parent.width - 36
            Repeater {
                model: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                Txt {
                    required property string modelData
                    width: parent.width / 7
                    horizontalAlignment: Text.AlignHCenter
                    text: modelData
                    color: Theme.muted
                    font { pixelSize: Theme.textSmall; weight: Font.Medium }
                }
            }
        }
        Arrive { when: root.shown; order: 1 }
        Grid {
            x: 18; y: 62 + Theme.fit(28); width: parent.width - 36
            columns: 7
            Repeater {
                model: 42
                Item {
                    required property int index
                    readonly property int day: index - root.offset + 1
                    readonly property bool inMonth: day >= 1 && day <= root.days
                    readonly property bool today: inMonth && new Date().getDate() === day && new Date().getMonth() === root.shownMonth.getMonth() && new Date().getFullYear() === root.shownMonth.getFullYear()
                    width: parent.width / 7
                    height: Theme.fit(40)
                    Rectangle {
                        anchors.centerIn: parent
                        width: Theme.fit(34); height: width; radius: Theme.expressive ? width / 2 : Theme.rBox
                        color: parent.today ? Theme.accent : Theme.clear(Theme.accent)
                        // today pops in with a spring (Expressive)
                        scale: parent.today ? 1 : 0.6
                        Behavior on scale { enabled: Theme.expressive; NumberAnimation { duration: Theme.fastMs; easing.type: Theme.spatialType; easing.overshoot: 2 } }
                    }
                    Elastic { radius: 17; visible: parent.inMonth }
                    Txt {
                        anchors.centerIn: parent
                        visible: parent.inMonth
                        text: parent.day
                        color: parent.today ? Theme.ink : Theme.text
                        font { pixelSize: Theme.textBody; weight: parent.today ? Font.Bold : Font.Normal }
                    }
                }
            }
        }
    }
}
