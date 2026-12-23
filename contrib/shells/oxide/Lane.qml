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

    // the modules that exist: one file Mod<Id>.qml in this folder per id (ModHost is the mods loader, not a module).
    // Add an id here when you add a module file. Anything else in bar.json (unknown ids, ids that are not lower-case
    // words, entries that are not objects) shows nothing and is reported in the shell's log.
    readonly property var known: ["assistant", "bell", "clipboard", "clock", "cpu", "launcher", "media", "memory", "mode", "power",
                                  "separator", "spacer", "status", "sticky", "tray", "window", "workspaces"]
    function valid(m) {
        return m !== null && typeof m === "object" && !Array.isArray(m) && typeof m.id === "string"
            && /^[a-z][a-z0-9-]*$/.test(m.id) && known.indexOf(m.id) >= 0;
    }
    readonly property var entries: {
        const out = [];
        const list = Array.isArray(lane.modules) ? lane.modules : [];
        for (const m of list) {
            if (lane.valid(m)) out.push(m);
            else console.warn("bar.json: skipped a module that is not known or not valid:", JSON.stringify(m));
        }
        // the binding-mode pill (only seen while a mode is active) follows the workspaces unless the layout places it
        // itself, or the workspaces say "mode": false
        const ws = out.findIndex(m => m.id === "workspaces");
        if (ws >= 0 && out[ws].mode !== false && !out.some(m => m.id === "mode")) out.splice(ws + 1, 0, { "id": "mode" });
        // the sticky-keys pill (only seen while a modifier is latched or locked) goes just before the status button,
        // unless the layout places it itself or the status says "sticky": false
        const st = out.findIndex(m => m.id === "status");
        if (st >= 0 && out[st].sticky !== false && !out.some(m => m.id === "sticky")) out.splice(st, 0, { "id": "sticky" });
        return out;
    }
    function fileFor(id) {
        return "Mod" + id.split("-").map(w => w.charAt(0).toUpperCase() + w.slice(1)).join("") + ".qml";
    }

    Repeater {
        model: lane.entries
        Item {
            id: cell
            required property var modelData
            // per-module size: 70-160 % of normal (anything else is clamped; not a number means 100 %), and the
            // layout follows it in both directions
            readonly property real k: {
                const raw = cell.modelData.scale;
                const n = raw === undefined || raw === null || raw === "" ? 100 : Number(raw);
                return isNaN(n) ? 1 : Math.max(0.7, Math.min(1.6, n / 100));
            }
            anchors.verticalCenter: parent ? parent.verticalCenter : undefined
            // a module with nothing to show (no player, no window title) takes no room, not even spacing
            readonly property bool wanted: slot.item && slot.item.wanted !== undefined ? slot.item.wanted : true
            // only appearing and disappearing animate; a module whose text changes (window title, media) resizes at once
            property real shownT: wanted ? 1 : 0
            Behavior on shownT { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
            visible: wanted || shownT > 0.005
            clip: shownT > 0 && shownT < 1
            width: slot.implicitWidth * k * shownT
            height: slot.implicitHeight * k

            Loader {
                id: slot
                scale: cell.k
                transformOrigin: Item.Left
                anchors.verticalCenter: parent.verticalCenter
                // "workspaces" -> ModWorkspaces.qml
                source: lane.fileFor(cell.modelData.id)
                onLoaded: {
                    item.opts = cell.modelData;
                    item.shell = lane.shell;
                    if (item.window !== undefined) item.window = lane.window;
                }
            }
        }
    }
}
