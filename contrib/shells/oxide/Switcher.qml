// Alt+Tab (floating mode): the windows (all, this workspace or this app: general.switcher_scope) as cards with the app's icon, the most recently used first; Tab (and
// Shift+Tab) moves the choice while Alt is held, letting go of Alt brings that window forward. It takes no input itself.
import Quickshell
import Quickshell.Wayland
import QtQuick
import Oxide

Scope {
    id: root
    readonly property var sw: OxideState.switcher
    property var last: null
    onSwChanged: if (sw) last = sw
    readonly property var data: sw || last
    property real shownT: sw ? 1 : 0
    Behavior on shownT { NumberAnimation { duration: (sw ? 200 : 140) * Theme.motionScale; easing.type: sw && Theme.expressive ? Easing.OutBack : Easing.OutCubic; easing.overshoot: 0.8 } }

    function info(uid) { return OxideState.windows.find(w => w.uid === uid) || null; }
    function iconOf(appId) {
        if (!appId) return "";
        const e = DesktopEntries.heuristicLookup(appId);
        return Quickshell.iconPath(e && e.icon ? e.icon : appId.toLowerCase(), true);
    }

    PanelWindow {
        screen: OxideState.activeScreen
        visible: root.shownT > 0.01
        color: "transparent"
        anchors { top: true; bottom: true; left: true; right: true }
        exclusionMode: ExclusionMode.Ignore
        mask: Region {}
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "oxide-switcher"

        Rectangle {
            id: panel
            readonly property int cardW: 118
            readonly property int count: root.data ? root.data.uids.length : 0
            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 56 }
            width: Math.min(parent.width - 80, count * (cardW + 8) + 24)
            height: 150
            radius: Theme.rPop
            color: Theme.alpha(Theme.surface, 0.94)
            border.color: Theme.line
            opacity: Math.min(1, root.shownT)
            scale: 0.94 + 0.06 * root.shownT

            // the cards scroll sideways when there are more than fit; the choice is one block that slides
            ListView {
                id: cards
                x: 12; y: 12
                width: panel.width - 24; height: panel.height - 24
                orientation: ListView.Horizontal
                spacing: 8
                clip: true
                interactive: false
                model: root.data ? root.data.uids : []
                // the choice comes from the compositor; set after the model has updated (a new model resets the index)
                function sync() {
                    const i = root.data ? root.data.index : -1;
                    if (i < 0 || i >= count) return;
                    if (currentIndex !== i) currentIndex = i;
                    positionViewAtIndex(i, ListView.Contain);
                }
                onCountChanged: Qt.callLater(sync)
                Connections { target: OxideState; function onSwitcherChanged() { Qt.callLater(cards.sync); } }
                highlightFollowsCurrentItem: true
                highlightMoveDuration: 160 * Theme.motionScale
                highlightMoveVelocity: -1
                highlight: Rectangle {
                    width: panel.cardW; height: cards.height
                    radius: Theme.rBox
                    color: Theme.alpha(Theme.accent, 0.18)
                    border.width: 2; border.color: Theme.accent
                }
                delegate: Item {
                        id: card
                        required property int index
                        required property var modelData
                        readonly property var w: root.info(modelData)
                        width: panel.cardW; height: cards.height
                        Image {
                            id: ic
                            anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 16 }
                            width: 56; height: 56
                            sourceSize: Qt.size(56, 56)
                            source: root.iconOf(card.w ? card.w.app_id : "")
                            visible: status === Image.Ready
                        }
                        // no icon found: the first letter
                        Rectangle {
                            visible: !ic.visible
                            anchors.fill: ic
                            radius: Theme.rControl >= 999 ? width / 2 : Theme.rControl
                            color: Theme.raised
                            Txt { anchors.centerIn: parent; text: card.w && card.w.app_id ? card.w.app_id.charAt(0).toUpperCase() : "?"; font { pixelSize: Theme.textDisplay; weight: Font.DemiBold } }
                        }
                        Txt {
                            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 10; bottomMargin: 14 }
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.Wrap
                            maximumLineCount: 2
                            elide: Text.ElideRight
                            text: card.w ? (card.w.title || card.w.app_id) : ""
                            font.pixelSize: Theme.textSmall
                            color: card.index === (root.data ? root.data.index : -1) ? Theme.text : Theme.muted
                        }
                }
            }
        }
    }
}
