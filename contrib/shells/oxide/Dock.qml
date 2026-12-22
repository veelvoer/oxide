// A panel docked to the right edge of the screen, like an app sidebar: windows make room for it (it is not an
// overlay), everything inside takes clicks, and it slides in and out. Used by the assistant.
import Quickshell
import Quickshell.Wayland
import QtQuick
import Oxide

PanelWindow {
    id: win
    property bool shown: false
    property real contentWidth: 440
    // Escape closes it (a panel with a text field turns this off while there is text to throw away first)
    property bool escapeDismisses: true
    property bool wantsKeyboard: false
    default property alias content: box.data
    signal dismissed()

    // 0 = hidden, 1 = fully in; drives the slide and the fade
    property real t: shown ? 1 : 0
    Behavior on t { NumberAnimation { duration: (Theme.expressive && win.shown ? Theme.moveMs : 280 * Theme.motionScale); easing.type: win.shown ? (Theme.expressive ? Easing.OutBack : Easing.OutCubic) : Easing.InCubic; easing.overshoot: Theme.moveOvershoot } }

    screen: Quickshell.screens[0]
    Connections {
        target: OxideState
        function onActiveScreenChanged() { if (!win.shown && win.t < 0.01) win.screen = OxideState.activeScreen; }
    }
    visible: shown || t > 0.01
    color: "transparent"
    anchors { top: true; bottom: true; right: true }
    implicitWidth: contentWidth + 16
    // windows move aside while it is open (the space is given back when it closes)
    exclusiveZone: shown ? contentWidth + 10 : 0
    WlrLayershell.layer: WlrLayer.Top
    WlrLayershell.namespace: "oxide-dock"
    WlrLayershell.keyboardFocus: shown && wantsKeyboard ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None

    Item {
        id: box
        width: win.contentWidth
        height: parent.height - 12
        y: 6
        x: 8 + (1 - win.t) * (win.contentWidth + 24)
        opacity: Math.min(1, win.t * 1.4)
        // every click inside lands here, never on the window below
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: w => w.accepted = false }
    }

    Shortcut { sequence: "Escape"; enabled: win.shown && win.escapeDismisses; onActivated: win.dismissed() }
}
