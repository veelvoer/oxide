// Opens the AI assistant panel.
import Quickshell
import QtQuick

IconButton {
    property var opts: ({})
    property var shell
    icon: "robot-outline"
    active: false
    tip: "Assistant"
    // the assistant is a program of its own (assistant.qml): the shell only asks it to open
    onClicked: Quickshell.execDetached(["oxide-ctl", "ipc", "ai", "toggle"])
}
