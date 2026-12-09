// Text on the lock screen: the shell's text, with an optional soft shadow so it reads on any picture.
import QtQuick

Text {
    id: t
    property bool shadow: false
    color: Theme.text
    font.family: Theme.sans
    renderType: Text.NativeRendering
    Text {
        visible: t.shadow
        z: -1
        x: 0; y: 2
        width: t.width
        text: t.text
        font: t.font
        color: "#000000"
        opacity: 0.5
        horizontalAlignment: t.horizontalAlignment
        wrapMode: t.wrapMode
        renderType: Text.NativeRendering
    }
}
