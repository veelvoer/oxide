// Loads the mods (Settings > Mods): small QML files, made by you or by the assistant, that add to the shell. They are created
// and removed while the shell runs, so adding, changing or switching a mod on or off never reloads anything.
// `oxide-ctl mods json` lists them; ~/.config/oxide/mods.json changes whenever one is switched or its code changes.
import Quickshell
import Quickshell.Io
import QtQuick

Scope {
    id: root
    // id -> { rev, object }
    property var live: ({})

    function sync(list) {
        const want = {};
        for (const m of list) if (m.enabled) want[m.id] = m;
        // gone, switched off or changed: take it down
        for (const id of Object.keys(live)) {
            if (!want[id] || want[id].rev !== live[id].rev) {
                if (live[id].object) live[id].object.destroy();
                delete live[id];
            }
        }
        // new or changed: bring it up
        for (const id of Object.keys(want)) {
            if (live[id]) continue;
            const m = want[id];
            const c = Qt.createComponent("file://" + m.dir + "/mod.qml");
            const make = () => {
                if (c.status === Component.Error) { console.warn("mod " + id + ": " + c.errorString()); return; }
                if (c.status !== Component.Ready) return;
                const o = c.createObject(root, {});
                if (o === null) { console.warn("mod " + id + ": could not start it"); return; }
                const l = Object.assign({}, live);
                l[id] = { rev: m.rev, object: o };
                live = l;
            };
            if (c.status === Component.Loading) c.statusChanged.connect(make); else make();
        }
    }

    Process {
        id: lister
        command: ["oxide-ctl", "mods", "json"]
        stdout: StdioCollector { onStreamFinished: { try { root.sync(JSON.parse(text)); } catch (e) { console.warn("mods:", e); } } }
    }
    // mods.json does not exist until the first mod is made, and a file that is not there cannot be watched: look now and then
    Timer { interval: 3000; running: !modsFile.loaded; repeat: true; onTriggered: { modsFile.reload(); lister.running = true; } }
    FileView {
        id: modsFile
        path: Theme.configDir + "/mods.json"
        watchChanges: true
        onFileChanged: lister.running = true
        onLoadFailed: lister.running = true
        onLoaded: lister.running = true
    }
}
