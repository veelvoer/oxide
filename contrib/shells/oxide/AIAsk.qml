// A question of the assistant in the middle of its work: buttons for the choices, a field for anything else.
import QtQuick

Column {
    id: root
    property string options: ""          // one per line
    property bool secret: false
    property bool typing: true           // false: only the buttons (no keyboard where this is shown)
    signal answered(string text)
    signal skipped()
    signal wantsKeyboard()
    readonly property var list: options === "" ? [] : options.split("\n")
    spacing: 8
    Flow {
        width: parent.width
        spacing: 8
        Repeater {
            model: root.list
            Chip { required property string modelData; label: modelData; onClicked: root.answered(modelData) }
        }
        Chip { visible: !root.typing; label: root.list.length > 0 ? "Something else…" : "Answer…"; onClicked: root.wantsKeyboard() }
        Chip { visible: !root.typing; label: "Skip"; danger: true; onClicked: root.skipped() }
    }
    Row {
        visible: root.typing
        width: parent.width
        spacing: 8
        Rectangle {
            width: parent.width - ok.width - no.width - 16; height: Theme.fit(34); radius: Theme.rControl
            color: Theme.alpha(Theme.text, 0.07)
            border { width: 1; color: field.activeFocus ? Theme.accent : Theme.line }
            TextInput {
                id: field
                anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                verticalAlignment: TextInput.AlignVCenter
                clip: true
                color: Theme.text
                selectionColor: Theme.accent
                font { pixelSize: Theme.textLabel; family: Theme.sans }
                echoMode: root.secret ? TextInput.Password : TextInput.Normal
                onAccepted: if (text.trim() !== "") { const t = text; text = ""; root.answered(t); }
                Component.onCompleted: if (root.visible) forceActiveFocus()
            }
            Txt { visible: field.text === ""; anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter } text: root.secret ? "Not shown, not remembered" : root.list.length > 0 ? "Or type an answer" : "Your answer"; color: Theme.muted; font.pixelSize: Theme.textLabel }
        }
        Chip { id: ok; anchors.verticalCenter: parent.verticalCenter; label: "Answer"; on: true; onClicked: field.accepted() }
        Chip { id: no; anchors.verticalCenter: parent.verticalCenter; label: "Skip"; onClicked: root.skipped() }
    }
}
