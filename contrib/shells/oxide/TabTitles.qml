// Titles on the tabs of window groups. The compositor draws the tab strip (it has no text rendering) and sends the
// rectangle of every tab in the state (groups[].tabs, logical, in global coordinates); this click-through overlay
// writes the window's title on each one. One overlay per screen.
import Quickshell
import Quickshell.Wayland
import QtQuick
import Oxide

Variants {
    model: Quickshell.screens
    PanelWindow {
        id: win
        required property var modelData
        screen: modelData
        visible: OxideState.groups.length > 0
        color: "transparent"
        anchors { top: true; bottom: true; left: true; right: true }
        exclusionMode: ExclusionMode.Ignore
        mask: Region {}                       // never takes clicks
        WlrLayershell.layer: WlrLayer.Top     // over the windows (their tab strips), under the popups (Overlay)
        WlrLayershell.namespace: "oxide-tabs"

        // the title of a window by its uid
        function title(uid) {
            const w = OxideState.windows.find(x => x.uid === uid);
            return w ? (w.title || w.app_id || "") : "";
        }

        Repeater {
            model: OxideState.groups
            delegate: Repeater {
                id: tabsOf
                required property var modelData
                readonly property var group: modelData
                model: group.tabs || []
                delegate: Item {
                    required property var modelData
                    required property int index
                    readonly property bool shown: tabsOf.group.members[index] === tabsOf.group.active
                    x: modelData[0] - win.modelData.x
                    y: modelData[1] - win.modelData.y
                    width: modelData[2]
                    height: modelData[3]
                    visible: x + width > 0 && x < win.width
                    Txt {
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        verticalAlignment: Text.AlignVCenter
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                        text: win.title(tabsOf.group.members[index])
                        color: parent.shown ? Theme.ink : Theme.text
                        font.pixelSize: Theme.textSmall
                        font.weight: parent.shown ? Font.DemiBold : Font.Normal
                    }
                }
            }
        }
    }
}
