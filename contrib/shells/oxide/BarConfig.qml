// The bar's layout and options, from ~/.config/oxide/bar.json (edited in Settings > Bar, applied live).
// Format:
//   { "position": "top"|"bottom", "style": "flat"|"island"|"floating", "height": 36, "margin": 6, "radius": 8, "opacity": 0.96,
//     "left": [ {"id": "launcher"}, {"id": "workspaces", "style": "numbers"} ],
//     "center": [ {"id": "clock", "seconds": false} ], "right": [ {"id": "tray"}, {"id": "status"} ] }
// Every module is a file named Mod<Id>.qml in this folder; to add your own, drop a new file in, add its id to
// `known` in Lane.qml and put the id into the lists. Module "scale" is a percentage, 70-160.
pragma Singleton
import Quickshell
import Quickshell.Io
import QtQuick

Singleton {
    id: root

    property string position: "top"
    property string style: "flat"
    property int height: 36
    property int margin: 6
    property int radius: -1          // -1 follows the theme's roundness
    property int spacing: 6
    property string lanes: "plain"
    // zero bar: no permanent bar, hold Super for the ambient HUD instead
    property bool hidden: false
    // hold Super to see the HUD (time, workspaces, status and key hints)
    property bool hud: true   // "plain" or "pill": give each group its own rounded background
    readonly property real cornerRadius: radius >= 0 ? radius : Theme.rBox
    property real opacity: 0.96
    property var left: [{ "id": "launcher" }, { "id": "workspaces" }, { "id": "window" }]
    property var center: [{ "id": "clock" }]
    property var right: [{ "id": "tray" }, { "id": "status" }, { "id": "bell" }, { "id": "assistant" }]

    // space the bar takes at the screen edge, popups sit just beyond it
    // Expressive: always floating islands, a little away from the edge
    readonly property string look: Theme.expressive ? "floating" : style
    readonly property real inset: look === "flat" ? 0 : (Theme.expressive ? Math.max(margin, 8) : margin)
    readonly property real barSpace: hidden ? 0 : height + inset * 2

    // what every key is when bar.json does not have it (keep in step with the properties above)
    readonly property var defaults: ({
        "position": "top", "style": "flat", "height": 36, "margin": 6, "radius": -1, "spacing": 6, "lanes": "plain",
        "opacity": 0.96, "hidden": false, "hud": true,
        "left": [{ "id": "launcher" }, { "id": "workspaces" }, { "id": "window" }],
        "center": [{ "id": "clock" }],
        "right": [{ "id": "tray" }, { "id": "status" }, { "id": "bell" }, { "id": "assistant" }]
    })

    function apply(c) {
        // every key that is absent (or of the wrong type) goes back to its default, so removing one in the editor
        // takes effect live
        if (!c || typeof c !== "object" || Array.isArray(c)) c = {};
        for (const k of Object.keys(root.defaults)) {
            const d = root.defaults[k];
            const v = c[k];
            const ok = v !== undefined && v !== null && (Array.isArray(d) ? Array.isArray(v) : typeof v === typeof d);
            root[k] = ok ? v : (Array.isArray(d) ? d.slice() : d);
        }
    }

    FileView {
        path: Theme.configDir + "/bar.json"
        watchChanges: true
        onFileChanged: reload()
        onLoaded: { try { root.apply(JSON.parse(text())); } catch (e) { console.log("bar.json:", e); } }
    }
}
