// A panel that exists only while it is open (and for a moment after, so it can finish closing): a window that stays mapped but empty
// costs tens of megabytes (its own scene, buffers and graphics context), and most panels are used for seconds a day.
// Use: PopLoader { want: root.xShown; component: Component { Panel { shown: root.xShown } } }
import Quickshell
import QtQuick

Scope {
    id: root
    property bool want: false
    property int holdMs: 700
    property alias component: ll.component
    readonly property alias item: ll.item

    LazyLoader { id: ll; active: root.want || hold.running }
    Timer { id: hold; interval: root.holdMs }
    onWantChanged: if (!want) hold.restart()
}
