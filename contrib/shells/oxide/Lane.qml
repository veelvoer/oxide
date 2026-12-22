// One third of the bar: builds the modules listed in bar.json, in order.
import QtQuick

Row {
    id: lane
    property var modules: []
    property var shell
    property var window: null
    spacing: BarConfig.spacing

    // where each module is (window coordinates): the mascot walks to them and presses them
    function rects() {
        const out = [];
        for (let i = 0; i < lane.children.length; i++) {
            const c = lane.children[i];
            if (c.modelData === undefined || !c.visible || c.width < 2) continue;
            const p = c.mapToItem(null, 0, 0);
            const r = { id: c.modelData.id, x: Math.round(p.x), y: Math.round(p.y), w: Math.round(c.width), h: Math.round(c.height) };
            // the clock tells where its time is (the lock screen's clock lands there)
            const m = c.children[0] ? c.children[0].item : null;
            if (m && m.timeCenter) { const t = m.timeCenter(); r.tx = Math.round(t.x); r.ty = Math.round(t.y); }
            out.push(r);
        }
        return out;
    }

    Repeater {
        model: lane.modules
        Item {
            id: cell
            required property var modelData
            // per-module size: 70-160 % of normal, and the layout follows it
            readonly property real k: (modelData.scale || 100) / 100
            anchors.verticalCenter: parent ? parent.verticalCenter : undefined
            // a module with nothing to show (no player, no window title) takes no room, not even spacing
            readonly property bool wanted: slot.item && slot.item.wanted !== undefined ? slot.item.wanted : true
            visible: wanted || width > 0.5
            width: wanted ? slot.implicitWidth * k : 0
            height: slot.implicitHeight
            Behavior on width { NumberAnimation { duration: 200 * Theme.motionScale; easing.type: Easing.OutCubic } }

            Loader {
                id: slot
                scale: cell.k
                transformOrigin: Item.Left
                anchors.verticalCenter: parent.verticalCenter
                // "workspaces" -> ModWorkspaces.qml; an unknown id simply shows nothing
                source: "Mod" + cell.modelData.id.charAt(0).toUpperCase() + cell.modelData.id.slice(1) + ".qml"
                onLoaded: {
                    item.opts = cell.modelData;
                    item.shell = lane.shell;
                    if (item.window !== undefined) item.window = lane.window;
                }
            }
        }
    }
}
