// The password window for what needs administrator rights (pkexec, installing software, disks, network settings): Oxide's own polkit
// agent. Without one every program that asks is refused at once. When another agent runs already (KDE, GNOME, hyprpolkit), that one
// stays in charge and this does nothing.
import Quickshell
import Quickshell.Wayland
import Quickshell.Services.Polkit
import QtQuick

Scope {
    id: root
    PolkitAgent { id: agent }
    readonly property var flow: agent.flow
    readonly property bool asking: agent.isActive && !!flow && !flow.isCompleted

    LazyLoader {
        active: root.asking
        PanelWindow {
            id: win
            anchors { top: true; bottom: true; left: true; right: true }
            exclusionMode: ExclusionMode.Ignore
            color: Theme.alpha("#000000", 0.45)
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "oxide-polkit"
            // nothing else gets what is typed here
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
            property bool checking: false
            function submit() { if (root.flow && root.flow.isResponseRequired) { checking = true; root.flow.submit(field.text); field.text = ""; } }
            Connections {
                target: root.flow
                function onIsResponseRequiredChanged() { if (root.flow && root.flow.isResponseRequired) { win.checking = false; field.text = ""; field.forceActiveFocus(); } }
                function onAuthenticationFailed() { win.checking = false; shake.restart(); }
            }
            Rectangle {
                id: box
                anchors.centerIn: parent
                width: Math.min(parent.width - 40, Theme.fit(440)); height: col.implicitHeight + 44
                radius: Theme.rBox
                color: Theme.bg
                border { width: 1; color: Theme.line }
                transform: Translate { id: slide }
                SequentialAnimation {
                    id: shake
                    NumberAnimation { target: slide; property: "x"; to: 10; duration: 50 * Theme.motionScale }
                    NumberAnimation { target: slide; property: "x"; to: -10; duration: 80 * Theme.motionScale }
                    NumberAnimation { target: slide; property: "x"; to: 0; duration: 60 * Theme.motionScale }
                }
                Column {
                    id: col
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 22 }
                    spacing: 14
                    Row {
                        spacing: 12
                        Icon { anchors.verticalCenter: parent.verticalCenter; name: "lock-outline"; size: 26; color: Theme.accent }
                        Txt { anchors.verticalCenter: parent.verticalCenter; text: "Administrator password"; font { pixelSize: Theme.textTitle; weight: Font.DemiBold } }
                    }
                    Txt { width: parent.width; wrapMode: Text.Wrap; text: root.flow ? root.flow.message : ""; font.pixelSize: Theme.textBody }
                    Txt { width: parent.width; wrapMode: Text.WrapAnywhere; text: root.flow ? root.flow.actionId : ""; color: Theme.muted; font { pixelSize: Theme.textSmall; family: Theme.mono } }
                    Rectangle {
                        width: parent.width; height: Theme.fit(42); radius: Theme.rControl
                        color: Theme.alpha(Theme.text, 0.07)
                        border { width: 1; color: field.activeFocus ? Theme.accent : Theme.line }
                        TextInput {
                            id: field
                            anchors { fill: parent; leftMargin: 14; rightMargin: 14 }
                            verticalAlignment: TextInput.AlignVCenter
                            clip: true
                            readOnly: win.checking
                            color: Theme.text
                            font { pixelSize: Theme.textBody; family: Theme.sans }
                            echoMode: root.flow && root.flow.responseVisible ? TextInput.Normal : TextInput.Password
                            onAccepted: win.submit()
                            Keys.onEscapePressed: if (root.flow) root.flow.cancelAuthenticationRequest()
                            Component.onCompleted: forceActiveFocus()
                        }
                        Txt { visible: field.text === ""; anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
                            text: win.checking ? "Checking…" : root.flow && root.flow.inputPrompt ? root.flow.inputPrompt.replace(/:\s*$/, "") : "Password"; color: Theme.muted; font.pixelSize: Theme.textBody }
                    }
                    Txt {
                        readonly property string said: root.flow ? root.flow.supplementaryMessage : ""
                        visible: text !== ""
                        width: parent.width; wrapMode: Text.Wrap
                        text: said !== "" ? said : root.flow && root.flow.failed ? "That was not right. Try again." : ""
                        color: root.flow && (root.flow.supplementaryIsError || root.flow.failed) ? Theme.bad : Theme.muted; font.pixelSize: Theme.textSmall
                    }
                    Row {
                        anchors.right: parent.right
                        spacing: 8
                        Chip { label: "Cancel"; onClicked: if (root.flow) root.flow.cancelAuthenticationRequest() }
                        Chip { label: "Allow"; icon: "check"; on: true; onClicked: win.submit() }
                    }
                }
            }
        }
    }
}
