// The Music page of the console: YouTube Music made for a controller. Tabs on top (Up from the first row), a grid of covers, the
// song that plays at the bottom. A opens or plays, B goes back, X plays / pauses, Y is the next song.
import QtQuick
import Oxide

Item {
    id: page
    required property var con        // the console: its units, colours and sounds
    property bool active: false
    readonly property real u: con.u
    readonly property real ts: con.ts
    component Label: Txt { color: page.con.fg }

    readonly property var tabs: [{ key: "home", name: "For you" }, { key: "library", name: "Playlists" }, { key: "liked", name: "Liked songs" }, { key: "search", name: "Search" }]
    property int tab: 0
    property bool opened: false      // inside a playlist, album or artist
    property int openedFrom: 0       // where the selection was before
    property string zone: "grid"     // tabs, keys, grid
    property string query: ""
    readonly property string key: opened ? "open" : tabs[tab].key
    readonly property var list: Music.lists[key] || null
    readonly property var items: list ? list.items : []
    readonly property var current: items[grid.currentIndex] || null
    readonly property bool typing: !opened && tabs[tab].key === "search" && zone !== "grid"

    onActiveChanged: if (active) Music.need("home")
    // after the grid took the new list (before that it still has the old one, maybe an empty one, and would drop the index)
    property int wantIndex: 0
    onItemsChanged: Qt.callLater(settle)
    function settle() { grid.forceLayout(); grid.currentIndex = items.length > 0 ? Math.min(wantIndex, items.length - 1) : -1; wantIndex = 0; if (grid.currentIndex >= 0) grid.positionViewAtIndex(grid.currentIndex, GridView.Contain); }

    function chooseTab(n) {
        if (n < 0 || n >= tabs.length) return;
        tab = n; opened = false;
        if (tabs[n].key !== "search") Music.need(tabs[n].key);
    }
    function move(dx, dy) {
        if (zone === "tabs") {
            if (dx !== 0) chooseTab(tab + dx);
            else if (dy > 0) zone = tabs[tab].key === "search" && !opened ? "keys" : items.length > 0 ? "grid" : "tabs";
            return;
        }
        if (zone === "keys") {
            const row = keyRows[keyY];
            if (dx !== 0) keyX = Math.max(0, Math.min(row.length - 1, Math.min(keyX, row.length - 1) + dx));
            else if (dy < 0) { if (keyY > 0) keyY--; else zone = "tabs"; }
            else if (keyY < keyRows.length - 1) keyY++;
            else if (items.length > 0) zone = "grid";
            return;
        }
        if (dx < 0) grid.moveCurrentIndexLeft();
        else if (dx > 0) grid.moveCurrentIndexRight();
        else if (dy > 0) grid.moveCurrentIndexDown();
        else if (grid.currentIndex < grid.columns) zone = !opened && tabs[tab].key === "search" ? "keys" : "tabs";
        else grid.moveCurrentIndexUp();
    }
    function activate() {
        if (zone === "tabs") { move(0, 1); return; }
        if (zone === "keys") { press(keyRows[keyY][Math.min(keyX, keyRows[keyY].length - 1)]); return; }
        if (!current) { if (Music.errors[key] && key !== "open" && key !== "search") Music.load(key); return; }
        con.play("complete");
        if (current.kind === "song") { Music.play(items, grid.currentIndex); return; }
        // a list inside a list (an artist's album): B goes to the page it started from
        const item = current;   // it changes as soon as the page shows the opened list
        if (!opened) openedFrom = grid.currentIndex;
        opened = true;
        Music.open(item);
    }
    // false: nothing to go back to here
    function back() {
        if (opened) { wantIndex = openedFrom; opened = false; zone = "grid"; return true; }
        if (zone === "grid" && tabs[tab].key === "search") { zone = "keys"; return true; }
        return false;
    }

    // ---- the on-screen keyboard (a real one types too)
    readonly property var keyRows: [["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"], ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
        ["a", "s", "d", "f", "g", "h", "j", "k", "l", "'"], ["z", "x", "c", "v", "b", "n", "m", "-", "&", "."], ["Space", "Delete", "Search"]]
    property int keyX: 0
    property int keyY: 1
    function press(k) {
        if (k === "Search") { if (query.trim() !== "") { Music.search(query.trim()); con.play("complete"); } }
        else if (k === "Delete") query = query.slice(0, -1);
        else if (query.length < 80) query += k === "Space" ? " " : k;
    }

    // ---- title and tabs
    Label { id: title; x: 120 * page.u; text: page.opened && page.list ? page.list.title : "Music"; width: parent.width * 0.42; elide: Text.ElideRight; font.pixelSize: 56 * page.ts; font.weight: Font.Bold }
    Row {
        anchors { right: parent.right; rightMargin: 120 * page.u; verticalCenter: title.verticalCenter }
        spacing: 12 * page.u
        Repeater {
            model: page.tabs
            Rectangle {
                required property var modelData
                required property int index
                readonly property bool on: index === page.tab
                readonly property bool sel: on && page.zone === "tabs"
                height: 62 * page.ts; width: tl.implicitWidth + 52 * page.u; radius: height / 2
                color: sel ? page.con.accent : on ? page.con.layer(0.18) : page.con.layer(0.07)
                Behavior on color { ColorAnimation { duration: 160 * Theme.motionScale } }
                Label { id: tl; anchors.centerIn: parent; text: modelData.name; color: parent.sel ? page.con.ink : page.con.fg; font.pixelSize: 24 * page.ts; font.weight: Font.DemiBold }
            }
        }
    }

    // ---- search: what was typed and the keys
    Column {
        id: board
        visible: page.typing
        anchors { horizontalCenter: parent.horizontalCenter; top: title.bottom; topMargin: 26 * page.u }
        spacing: 12 * page.u
        Rectangle {
            width: keysCol.width; height: 74 * page.ts; radius: height / 2; color: page.con.layer(0.1)
            Label { anchors { verticalCenter: parent.verticalCenter; left: parent.left; leftMargin: 34 * page.u; right: parent.right; rightMargin: 34 * page.u }
                text: page.query || "Song, artist or album"; color: page.query ? page.con.fg : page.con.fgSoft; elide: Text.ElideLeft; font.pixelSize: 28 * page.ts }
        }
        Column {
            id: keysCol
            spacing: 10 * page.u
            Repeater {
                model: page.keyRows
                Row {
                    id: keyRow
                    required property var modelData
                    required property int index
                    spacing: 10 * page.u
                    Repeater {
                        model: keyRow.modelData
                        Rectangle {
                            required property string modelData
                            required property int index
                            readonly property bool sel: page.zone === "keys" && page.keyY === keyRow.index && Math.min(page.keyX, keyRow.modelData.length - 1) === index
                            readonly property real one: 96 * page.u
                            width: modelData.length > 1 ? (one * 10 + 90 * page.u - 20 * page.u) / 3 : one
                            height: 74 * page.u; radius: 20 * page.u
                            color: sel ? page.con.accent : page.con.layer(0.08)
                            Label { anchors.centerIn: parent; text: modelData; color: parent.sel ? page.con.ink : page.con.fg; font.pixelSize: 28 * page.ts; font.weight: Font.Medium }
                        }
                    }
                }
            }
        }
    }

    // ---- the covers
    GridView {
        id: grid
        readonly property int columns: Math.max(1, Math.floor(width / cellWidth))
        visible: !page.typing
        anchors { left: parent.left; right: parent.right; top: title.bottom; bottom: bar.top; topMargin: 26 * page.u; bottomMargin: 14 * page.u; leftMargin: 105 * page.u; rightMargin: 105 * page.u }
        cellWidth: Math.floor(width / Math.max(1, Math.round(width / (250 * page.u))))
        cellHeight: cellWidth + 74 * page.ts
        model: page.items
        clip: true
        highlightMoveDuration: 200 * Theme.motionScale
        delegate: Item {
            id: cell
            required property var modelData
            required property int index
            readonly property bool sel: GridView.isCurrentItem && page.zone === "grid" && page.active
            readonly property bool now: !!Music.song && modelData.kind === "song" && Music.song.id === modelData.id
            width: grid.cellWidth; height: grid.cellHeight
            Rectangle {
                id: art
                x: 14 * page.u; y: 10 * page.u
                width: parent.width - 28 * page.u; height: width
                radius: cell.modelData.kind === "artist" ? width / 2 : 20 * page.u
                color: page.con.layer(0.08)
                scale: cell.sel ? 1.05 : 1
                Behavior on scale { NumberAnimation { duration: 200 * Theme.motionScale; easing.type: Easing.OutCubic } }
                Icon { anchors.centerIn: parent; name: "music"; size: 64 * page.u; color: page.con.fgSoft; visible: pic.status !== Image.Ready }
                Image {
                    id: pic
                    anchors { fill: parent; margins: 5 * page.u }
                    source: cell.modelData.art || ""
                    fillMode: Image.PreserveAspectCrop; asynchronous: true
                    sourceSize: Qt.size(320, 320)
                }
                Rectangle { anchors.fill: parent; radius: parent.radius; color: "transparent"; border { width: cell.sel ? 6 * page.u : 0; color: page.con.accent } }
                Rectangle {
                    visible: cell.now
                    anchors { right: parent.right; bottom: parent.bottom; margins: 14 * page.u }
                    width: 52 * page.u; height: width; radius: width / 2; color: page.con.accent
                    Icon { anchors.centerIn: parent; name: Music.playing ? "play" : "pause"; size: 28 * page.u; color: page.con.ink }
                }
            }
            Label { id: name; anchors { left: art.left; right: art.right; top: art.bottom; topMargin: 12 * page.u } text: cell.modelData.title; elide: Text.ElideRight; font.pixelSize: 21 * page.ts; font.weight: Font.DemiBold; color: cell.now ? page.con.accent : page.con.fg }
            Label { anchors { left: art.left; right: art.right; top: name.bottom } text: cell.modelData.sub; elide: Text.ElideRight; font.pixelSize: 17 * page.ts; color: page.con.fgSoft }
        }
    }
    Label {
        visible: !page.typing && page.items.length === 0
        anchors.centerIn: grid
        width: grid.width * 0.7; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap
        text: Music.pending[page.key] ? "Loading…" : Music.errors[page.key] ? Music.errors[page.key] : page.list ? "Nothing here" : ""
        color: page.con.fgSoft; font.pixelSize: 30 * page.ts
    }
    Label {
        visible: page.typing && (!!Music.pending.search || !!Music.errors.search || page.items.length > 0)
        anchors { horizontalCenter: parent.horizontalCenter; top: board.bottom; topMargin: 20 * page.u }
        text: Music.pending.search ? "Searching…" : Music.errors.search ? Music.errors.search : page.items.length + " songs found, go down to see them"
        color: page.con.fgSoft; font.pixelSize: 24 * page.ts
    }
    // the results take the focus when they arrive
    Connections {
        target: Music
        function onListsChanged() { if (page.zone === "keys" && page.typing && page.items.length > 0 && !Music.pending.search && page.shownQuery !== page.query) { page.shownQuery = page.query; page.zone = "grid"; } }
    }
    property string shownQuery: ""

    // ---- what plays now
    Rectangle {
        id: bar
        readonly property bool on: Music.player.active || !!Music.errors.player
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 120 * page.u; rightMargin: 120 * page.u }
        height: on ? 112 * page.u : 0
        visible: on
        radius: 30 * page.u
        color: page.con.layer(0.09)
        clip: true
        Label { visible: !Music.player.active; anchors.centerIn: parent; text: Music.errors.player || ""; color: page.con.fgSoft; font.pixelSize: 24 * page.ts }
        Item {
            visible: Music.player.active
            anchors { fill: parent; margins: 14 * page.u }
            Image { id: cover; width: height; height: parent.height; source: Music.song ? Music.song.art : ""; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize: Qt.size(200, 200) }
            Column {
                anchors { left: cover.right; leftMargin: 22 * page.u; verticalCenter: parent.verticalCenter }
                width: parent.width * 0.4
                Label { width: parent.width; elide: Text.ElideRight; text: Music.song ? Music.song.title : ""; font.pixelSize: 26 * page.ts; font.weight: Font.Bold }
                Label { width: parent.width; elide: Text.ElideRight; text: Music.errors.player ? Music.errors.player : Music.song ? Music.song.sub : ""; font.pixelSize: 19 * page.ts; color: page.con.fgSoft }
            }
            Icon { id: state; anchors { right: track.left; rightMargin: 24 * page.u; verticalCenter: parent.verticalCenter } name: Music.playing ? "pause" : "play"; size: 40 * page.u; color: page.con.fg; opacity: Music.player.loading ? 0.4 : 1 }
            Item {
                id: track
                anchors { right: parent.right; rightMargin: 14 * page.u; verticalCenter: parent.verticalCenter }
                width: parent.width * 0.36; height: 50 * page.u
                function clock(s) { s = Math.max(0, Math.floor(s || 0)); return Math.floor(s / 60) + ":" + ("0" + s % 60).slice(-2); }
                Rectangle { y: 10 * page.u; width: parent.width; height: 8 * page.u; radius: height / 2; color: page.con.layer(0.16)
                    Rectangle { width: parent.width * Math.max(0, Math.min(1, Music.player.dur > 0 ? Music.player.pos / Music.player.dur : 0)); height: parent.height; radius: height / 2; color: page.con.accent } }
                Label { y: 24 * page.u; text: Music.player.loading ? "Loading…" : track.clock(Music.player.pos); font.pixelSize: 17 * page.ts; color: page.con.fgSoft }
                Label { y: 24 * page.u; anchors.right: parent.right; text: track.clock(Music.player.dur); font.pixelSize: 17 * page.ts; color: page.con.fgSoft }
            }
        }
    }
}
