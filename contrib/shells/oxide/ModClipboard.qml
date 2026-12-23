// Opens the clipboard history.
import QtQuick

IconButton {
    property var opts: ({})
    property var shell
    icon: "clipboard-text-outline"
    tip: "Clipboard history"
    active: shell ? shell.clipboardShown : false
    onClicked: shell.toggleClipboard()
}
