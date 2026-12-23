// Text with the shell's font and colors already set.
import QtQuick

Text {
    color: Theme.text
    font.family: Theme.sans
    font.pixelSize: Theme.textBody
    renderType: Text.NativeRendering
    // plain text unless a caller asks for more: titles, notifications and clipboard entries come from apps
    textFormat: Text.PlainText
}
