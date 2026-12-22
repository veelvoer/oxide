// The Oxide console: a full-screen, controller-first environment (think PlayStation / Xbox home screen). Opened with the Guide button.
// Pages: Home (your games, newest first, with their artwork as the background), Library, Apps, Running, Settings, Power.
// The Guide button inside it opens the quick menu (volume, brightness, do not disturb ...).
// The compositor turns the controller into keys while this is open (see pad.rs): arrows (D-pad / left stick), Return (A),
// Escape (B), Page Up / Page Down (LB / RB: pages), F9 (Select: Home), F10 (Start: Settings), F12 (Guide: quick menu).
// It also works over a game: the game keeps running behind it.
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import QtQuick.Effects
import Oxide

PanelWindow {
    id: win
    property bool shown: false
    property var shell: null
    signal dismissed()

    screen: OxideState.activeScreen || Quickshell.screens[0]
    color: "transparent"
    anchors { top: true; bottom: true; left: true; right: true }
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "oxide-console"
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

    // everything scales with the screen: u is "one pixel on a 1920 x 1080 screen"
    readonly property real u: Math.max(0.5, Math.min(width / 1920, height / 1080))
    // 0 -> 1 while it opens (everything slides in a little), back while it closes
    property real t: shown ? 1 : 0
    Behavior on t { NumberAnimation { duration: win.shown ? 420 * Theme.motionScale : 160 * Theme.motionScale; easing.type: Easing.OutCubic } }
    visible: shown || t > 0.01

    // ------------------------------------------------------------------ settings of the console itself
    property bool soundsOn: true
    readonly property bool session: !!shell && shell.consoleSession
    FileView {
        id: prefs
        path: Theme.configDir + "/console.json"
        watchChanges: true
        onFileChanged: reload()
        onLoaded: { try { win.soundsOn = JSON.parse(text()).sounds !== false; } catch (e) {} }
    }
    function savePrefs() { prefs.setText(JSON.stringify({ sounds: soundsOn })); }
    function play(name) {
        if (soundsOn) Quickshell.execDetached(["pw-play", "/usr/share/sounds/freedesktop/stereo/" + name + ".oga"]);
    }

    // ------------------------------------------------------------------ data
    property var games: []        // newest played first
    property var libraryGames: [] // by name
    Process {
        id: scan
        command: ["sh", Quickshell.shellPath("steam-games.sh")]
        running: win.shown
        stdout: StdioCollector {
            onStreamFinished: {
                const out = [];
                for (const l of text.split("\n")) {
                    const p = l.split("|");
                    if (p.length >= 5 && p[0]) out.push({ kind: "game", id: p[0], title: p[1], cover: p[2], hero: p[3], logo: p[4], last: parseInt(p[5]) || 0, size: parseFloat(p[6]) || 0 });
                }
                win.libraryGames = out.slice().sort((a, b) => a.title.localeCompare(b.title));
                win.games = out.slice().sort((a, b) => b.last - a.last || a.title.localeCompare(b.title));
            }
        }
    }

    readonly property var apps: DesktopEntries.applications.values.filter(a => !a.noDisplay)
        .map(a => ({ kind: "app", title: a.name, sub: a.genericName || "", icon: a.icon, entry: a }))
        .sort((a, b) => a.title.localeCompare(b.title))

    // what the Home row shows: the games, then the doors to the other pages
    readonly property var homeItems: games.slice(0, 14).concat([
        { kind: "page", title: "Library", sub: libraryGames.length + " games", icon: "library", page: 1 },
        { kind: "page", title: "Apps", sub: apps.length + " apps", icon: "apps", page: 2 },
        { kind: "page", title: "Settings", sub: "Sound, screen, network", icon: "cog-outline", page: 4 }
    ])

    // windows that are open: games by their Steam id, everything else by workspace
    function playing(id) { return OxideState.windows.find(w => w.app_id === "steam_app_" + id) || null; }
    property var running: []
    function refreshRunning() {
        const r = OxideState.windows.filter(w => w.workspace < 100 && w.app_id !== "" && w.app_id !== "oxide-console")
            .map(w => ({ kind: "window", title: w.title || w.app_id, sub: w.app_id, ws: w.workspace, focused: w.focused, app: w.app_id }));
        if (JSON.stringify(r) !== JSON.stringify(running)) { const i = runView.currentIndex; running = r; runView.currentIndex = Math.min(i, Math.max(0, r.length - 1)); }
    }
    Connections { target: OxideState; function onWindowsChanged() { win.refreshRunning(); } }

    function ago(ts) {
        if (!ts) return "Not played yet";
        const d = Math.floor((Date.now() / 1000 - ts) / 86400);
        return d <= 0 ? "Played today" : d === 1 ? "Played yesterday" : d < 30 ? "Played " + d + " days ago" : d < 365 ? "Played " + Math.round(d / 30) + " months ago" : "Played over a year ago";
    }
    function gb(b) { return b > 0 ? (b / 1e9).toFixed(1) + " GB" : ""; }
    function hue(s) { let h = 7; for (let i = 0; i < (s || "").length; i++) h = (h * 31 + s.charCodeAt(i)) % 360; return h / 360; }

    // ------------------------------------------------------------------ the pages
    property int page: 0
    readonly property var pages: [
        { name: "Home", icon: "home" }, { name: "Library", icon: "library" }, { name: "Apps", icon: "apps" },
        { name: "Running", icon: "view-grid-outline" }, { name: "Settings", icon: "cog-outline" }, { name: "Power", icon: "power" }
    ]
    readonly property var views: [homeList, libGrid, appGrid, runView, setList, powerList]
    readonly property var view: views[page]
    // the thing the selection is on (drives the background and the details)
    readonly property var current: {
        const m = [homeItems, libraryGames, apps, running, null, null][page];
        if (!m) return null;
        return m[Math.max(0, Math.min(view.currentIndex, m.length - 1))] || null;
    }
    readonly property var currentGame: current && current.kind === "game" ? current : null
    property bool quick: false
    property real introT: 1
    NumberAnimation { id: intro; target: win; property: "introT"; from: 0; to: 1; duration: 800 * Theme.motionScale + 1; easing.type: Easing.OutCubic }
    property var launching: null     // { title, cover, id }
    property real launchedAt: 0

    function goPage(n) { const k = (n + pages.length) % pages.length; if (k === page) return; page = k; pageSwap.restart(); play("message-new-instant"); }
    function launchGame(g) {
        const w = playing(g.id);
        if (w) { OxideState.workspace(w.workspace); play("complete"); win.dismissed(); return; }
        launching = g; launchedAt = Date.now();
        Quickshell.execDetached(["steam", "steam://rungameid/" + g.id]);
        play("complete");
    }
    function activate() {
        if (quick) { quickAct(); return; }
        if (launching) return;
        const c = current;
        if (page === 4) { setAct(setList.currentIndex); return; }
        if (page === 5) { powerAct(powerList.currentIndex); return; }
        if (!c) return;
        if (c.kind === "game") launchGame(c);
        else if (c.kind === "page") goPage(c.page);
        else if (c.kind === "app") { c.entry.execute(); play("complete"); win.dismissed(); }
        else if (c.kind === "window") { OxideState.workspace(c.ws); win.dismissed(); }
    }
    function back() {
        if (launching) { launching = null; return; }
        if (quick) { quick = false; return; }
        if (page !== 0) { goPage(0); return; }
        win.dismissed();
    }
    function move(dx, dy) {
        if (quick) { quickMove(dx, dy); return; }
        if (launching) return;
        const v = view;
        if (page === 4) { if (dy !== 0) { dy > 0 ? v.incrementCurrentIndex() : v.decrementCurrentIndex(); } else adjust(setList.currentIndex, dx); return; }
        if (v.moveCurrentIndexLeft) {            // a grid
            if (dx < 0) v.moveCurrentIndexLeft(); else if (dx > 0) v.moveCurrentIndexRight();
            else if (dy < 0) v.moveCurrentIndexUp(); else if (dy > 0) v.moveCurrentIndexDown();
        } else if (dx !== 0) { dx > 0 ? v.incrementCurrentIndex() : v.decrementCurrentIndex(); }
    }

    onShownChanged: if (shown) {
        page = 0; homeList.currentIndex = 0; quick = false; launching = null; refreshRunning(); keys.forceActiveFocus(); play("service-login"); intro.restart();
    }
    // a launched game's window showed up: get out of its way
    Connections {
        target: OxideState
        function onWindowsChanged() {
            if (win.launching && win.playing(win.launching.id)) { done.restart(); }
        }
    }
    Timer { id: done; interval: 900; onTriggered: { if (win.launching) { win.launching = null; win.dismissed(); } } }
    Timer { running: !!win.launching; interval: 60000; onTriggered: win.launching = null }

    // ------------------------------------------------------------------ rows of the Settings page and the quick menu
    readonly property var settingRows: [
        { key: "volume", title: "Volume", icon: "volume-high" },
        { key: "mute", title: "Mute", icon: "volume-off" },
        { key: "bright", title: "Screen brightness", icon: "brightness-6" },
        { key: "dnd", title: "Do not disturb", icon: "bell-off-outline" },
        { key: "sounds", title: "Console sounds", icon: "play" },
        { key: "wifi", title: "Wi-Fi", icon: "wifi" },
        { key: "bt", title: "Bluetooth and controllers", icon: "bluetooth" },
        { key: "all", title: "All settings", icon: "cog-outline" },
        { key: "session", title: "Console session", icon: "controller" }
    ]
    readonly property var quickRows: settingRows.slice(0, 5).concat([{ key: "close", title: "Close the console", icon: "close" }])
    property int brightness: -1
    Process {
        command: ["brightnessctl", "-m"]
        running: win.shown
        stdout: StdioCollector { onStreamFinished: { const p = text.trim().split(","); if (p.length >= 4) win.brightness = parseInt(p[3]); } }
    }
    function rowValue(key) {
        switch (key) {
        case "volume": return Math.round(Sys.volume * 100) + "%";
        case "mute": return Sys.muted ? "On" : "Off";
        case "bright": return brightness < 0 ? "not available" : brightness + "%";
        case "dnd": return win.shell && win.shell.dnd ? "On" : "Off";
        case "sounds": return soundsOn ? "On" : "Off";
        case "session": return armed === "session" ? "Press A again: this closes your programs" : session ? "Switch to the desktop" : "Restart as a console";
        case "wifi": return Sys.wifiNet ? Sys.wifiNet.name : "Not connected";
        default: return "";
        }
    }
    function rowSlider(key) { return key === "volume" ? Sys.volume : key === "bright" && brightness >= 0 ? brightness / 100 : -1; }
    function rowAct(key) {
        switch (key) {
        case "mute": Sys.toggleMute(); break;
        case "dnd": if (win.shell) win.shell.dnd = !win.shell.dnd; break;
        case "sounds": soundsOn = !soundsOn; savePrefs(); break;
        case "wifi": Quickshell.execDetached(["oxide-settings", "wifi"]); win.dismissed(); break;
        case "bt": Quickshell.execDetached(["oxide-settings", "bluetooth"]); win.dismissed(); break;
        case "all": Quickshell.execDetached(["oxide-settings"]); win.dismissed(); break;
        case "close": win.dismissed(); break;
        case "session":
            if (armed !== "session") { armed = "session"; disarm.restart(); play("dialog-warning"); return; }
            armed = "";
            Quickshell.execDetached(["oxide-ctl", "session", session ? "desktop" : "console"]);
            break;
        }
    }
    function rowAdjust(key, dx) {
        if (key === "volume") Sys.setVolume(Sys.volume + dx * 0.05);
        else if (key === "bright" && brightness >= 0) { brightness = Math.max(1, Math.min(100, brightness + dx * 5)); Quickshell.execDetached(["brightnessctl", "set", brightness + "%"]); }
        else if (dx !== 0 && (key === "mute" || key === "dnd" || key === "sounds")) rowAct(key);
    }
    function setAct(i) { rowAct(settingRows[i].key); }
    function adjust(i, dx) { rowAdjust(settingRows[i].key, dx); }
    function quickAct() { rowAct(quickRows[quickList.currentIndex].key); }
    function quickMove(dx, dy) { if (dy !== 0) { dy > 0 ? quickList.incrementCurrentIndex() : quickList.decrementCurrentIndex(); } else rowAdjust(quickRows[quickList.currentIndex].key, dx); }

    property string armed: ""      // a power action waiting for a second A
    Timer { id: disarm; interval: 3500; onTriggered: win.armed = "" }
    readonly property var powerRows: [
        { key: "lock", title: "Lock", icon: "lock-outline", cmd: ["oxide-ctl", "lock"], safe: true },
        { key: "sleep", title: "Sleep", icon: "power-sleep", cmd: ["systemctl", "suspend"], safe: true },
        { key: "restart", title: "Restart", icon: "restart", cmd: ["systemctl", "reboot"] },
        { key: "off", title: "Shut down", icon: "power", cmd: ["systemctl", "poweroff"] },
        { key: "out", title: "Log out", icon: "logout", cmd: ["oxide-ctl", "quit"] }
    ]
    readonly property var powerRowsAll: session ? powerRows.concat([{ key: "desk", title: "Desktop", icon: "monitor-screenshot", cmd: ["oxide-ctl", "session", "desktop"] }]) : powerRows
    function powerAct(i) {
        const p = powerRowsAll[i];
        if (!p.safe && armed !== p.key) { armed = p.key; disarm.restart(); play("dialog-warning"); return; }
        armed = "";
        Quickshell.execDetached(p.cmd);
        if (p.safe) win.dismissed();
    }

    // ------------------------------------------------------------------ the background: the selected game's artwork over soft moving colour
    property color tint: Qt.hsla(currentGame ? hue(currentGame.title) : (page === 0 ? 0.04 : 0.06), 0.62, 0.42, 1)
    Behavior on tint { ColorAnimation { duration: 600 * Theme.motionScale } }

    Rectangle { anchors.fill: parent; color: "#08090d"; opacity: win.t }

    // soft drifting colour blobs (they carry the look when a game has no artwork)
    Item {
        id: orbs
        anchors.fill: parent
        opacity: win.t * 0.9
        layer.enabled: win.visible
        layer.effect: MultiEffect { blurEnabled: true; blur: 1.0; blurMax: 96 }
        component Orb: Rectangle {
            property real sx: 0.2
            property real sy: 0.3
            property real dx: 0.1
            property real dy: 0.1
            property int ms: 14000
            width: win.height * 0.7; height: width; radius: width / 2
            x: win.width * sx - width / 2; y: win.height * sy - height / 2
            property color c: win.tint
            color: c
            opacity: 0.34
            SequentialAnimation on x { running: win.visible && Theme.motionScale > 0; loops: Animation.Infinite
                NumberAnimation { to: win.width * (sx + dx) - width / 2; duration: ms; easing.type: Easing.InOutSine }
                NumberAnimation { to: win.width * (sx - dx) - width / 2; duration: ms; easing.type: Easing.InOutSine } }
            SequentialAnimation on y { running: win.visible && Theme.motionScale > 0; loops: Animation.Infinite
                NumberAnimation { to: win.height * (sy + dy) - height / 2; duration: ms * 1.3; easing.type: Easing.InOutSine }
                NumberAnimation { to: win.height * (sy - dy) - height / 2; duration: ms * 1.3; easing.type: Easing.InOutSine } }
        }
        Orb { sx: 0.15; sy: 0.25; dx: 0.08; dy: 0.12 }
        Orb { sx: 0.85; sy: 0.75; dx: 0.1; dy: 0.08; ms: 17000; opacity: 0.30; c: Qt.hsla((win.tint.hslHue + 0.55) % 1, 0.6, 0.4, 1) }
        Orb { sx: 0.55; sy: 0.1; dx: 0.12; dy: 0.1; ms: 21000; width: win.height * 0.5; opacity: 0.22; c: Qt.hsla((win.tint.hslHue + 0.12) % 1, 0.7, 0.45, 1) }
    }

    // artwork: two layers that cross-fade, with a slow zoom
    Item {
        id: hero
        anchors.fill: parent
        opacity: win.t
        property string src: win.page <= 1 && win.currentGame ? win.currentGame.hero : ""
        property string a: ""
        property string b: ""
        property bool showA: true
        onSrcChanged: { if (showA) b = src; else a = src; showA = !showA; }
        Repeater {
            model: 2
            delegate: Image {
                required property int index
                readonly property bool mine: (index === 0) === hero.showA
                anchors.fill: parent
                source: { const s = index === 0 ? hero.a : hero.b; return s ? "file://" + s : ""; }
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                sourceSize.width: 1920
                opacity: mine && status === Image.Ready ? 1 : 0
                scale: mine ? 1.0 : 1.07
                Behavior on opacity { NumberAnimation { duration: 600 * Theme.motionScale } }
                Behavior on scale { NumberAnimation { duration: 1800 * Theme.motionScale; easing.type: Easing.OutCubic } }
            }
        }
    }
    // keeps the text readable: dark on the left and at the bottom
    Rectangle {
        anchors.fill: parent
        opacity: win.t
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: Qt.rgba(0.03, 0.035, 0.05, 0.86) }
            GradientStop { position: 0.55; color: Qt.rgba(0.03, 0.035, 0.05, 0.35) }
            GradientStop { position: 1.0; color: Qt.rgba(0.03, 0.035, 0.05, 0.15) }
        }
    }
    Rectangle {
        anchors.fill: parent
        opacity: win.t
        gradient: Gradient {
            GradientStop { position: 0.0; color: Qt.rgba(0.03, 0.035, 0.05, 0.55) }
            GradientStop { position: 0.35; color: "transparent" }
            GradientStop { position: 0.6; color: Qt.rgba(0.03, 0.035, 0.05, 0.2) }
            GradientStop { position: 1.0; color: Qt.rgba(0.03, 0.035, 0.05, 0.92) }
        }
    }

    // ------------------------------------------------------------------ keys
    Item {
        id: keys
        anchors.fill: parent
        focus: true
        opacity: win.t
        transform: Translate { y: (1 - win.t) * 30 * win.u }

        Keys.onPressed: event => {
            event.accepted = true;
            switch (event.key) {
            case Qt.Key_Left: win.move(-1, 0); break;
            case Qt.Key_Right: win.move(1, 0); break;
            case Qt.Key_Up: win.move(0, -1); break;
            case Qt.Key_Down: win.move(0, 1); break;
            case Qt.Key_PageUp: win.quick = false; win.goPage(win.page - 1); break;
            case Qt.Key_PageDown: win.quick = false; win.goPage(win.page + 1); break;
            case Qt.Key_Return: case Qt.Key_Enter: win.activate(); break;
            case Qt.Key_F9: win.quick = false; win.goPage(0); break;
            case Qt.Key_F10: win.quick = false; win.goPage(4); break;
            case Qt.Key_F12: win.quick = !win.quick; if (win.quick) { quickList.currentIndex = 0; win.play("device-added"); } break;
            case Qt.Key_Escape: win.back(); break;
            default: event.accepted = false;
            }
        }

        // ---- top bar: profile, pages, status
        Row {
            x: 80 * win.u; y: 44 * win.u
            spacing: 16 * win.u
            Rectangle {
                width: 56 * win.u; height: width; radius: width / 2
                color: win.tint
                Behavior on color { ColorAnimation { duration: 600 * Theme.motionScale } }
                Txt { anchors.centerIn: parent; text: (Quickshell.env("USER") || "?").charAt(0).toUpperCase(); font.pixelSize: 28 * win.u; font.weight: Font.Bold; color: "white" }
            }
            Txt { anchors.verticalCenter: parent.verticalCenter; text: Quickshell.env("USER") || ""; font.pixelSize: 24 * win.u; font.weight: Font.Medium }
        }
        Row {
            id: pageBar
            anchors.horizontalCenter: parent.horizontalCenter
            y: 40 * win.u
            spacing: 14 * win.u
            Repeater {
                model: win.pages
                delegate: Item {
                    required property var modelData
                    required property int index
                    readonly property bool on: index === win.page
                    width: on ? 64 * win.u + lbl.implicitWidth + 24 * win.u : 64 * win.u
                    height: 64 * win.u
                    Behavior on width { NumberAnimation { duration: 260 * Theme.motionScale; easing.type: Easing.OutCubic } }
                    Rectangle {
                        anchors.fill: parent
                        radius: height / 2
                        color: on ? "white" : Qt.rgba(1, 1, 1, 0.08)
                        Behavior on color { ColorAnimation { duration: 200 * Theme.motionScale } }
                    }
                    Icon { x: 16 * win.u; anchors.verticalCenter: parent.verticalCenter; name: modelData.icon; size: 32 * win.u; color: on ? "#101218" : "#cfd3dc" }
                    Txt {
                        id: lbl
                        x: 64 * win.u; anchors.verticalCenter: parent.verticalCenter
                        text: modelData.name
                        opacity: on ? 1 : 0
                        Behavior on opacity { NumberAnimation { duration: 200 * Theme.motionScale } }
                        color: "#101218"; font.pixelSize: 24 * win.u; font.weight: Font.DemiBold
                    }
                }
            }
        }
        Row {
            anchors { right: parent.right; rightMargin: 80 * win.u }
            y: 44 * win.u; height: 56 * win.u
            spacing: 20 * win.u
            Icon { anchors.verticalCenter: parent.verticalCenter; name: "controller"; size: 30 * win.u; color: "#cfd3dc" }
            Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.wifiIcon; size: 28 * win.u; color: "#cfd3dc" }
            Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.volumeIcon; size: 28 * win.u; color: "#cfd3dc" }
            Row {
                visible: Sys.hasBattery
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6 * win.u
                Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.batteryIcon; size: 28 * win.u; color: "#cfd3dc" }
                Txt { anchors.verticalCenter: parent.verticalCenter; text: Sys.batteryPct + "%"; font.pixelSize: 22 * win.u; color: "#cfd3dc" }
            }
            Txt {
                id: clock
                anchors.verticalCenter: parent.verticalCenter
                font.pixelSize: 36 * win.u; font.weight: Font.Medium
                text: Qt.formatTime(new Date(), "HH:mm")
                Timer { running: win.shown; repeat: true; interval: 10000; triggeredOnStart: true; onTriggered: clock.text = Qt.formatTime(new Date(), "HH:mm") }
            }
        }

        // ---- the pages
        Item {
            id: pagesBox
            anchors { fill: parent; topMargin: 130 * win.u; bottomMargin: 130 * win.u }
            opacity: 1
            NumberAnimation on opacity { id: pageSwap; from: 0; to: 1; duration: 320 * Theme.motionScale; easing.type: Easing.OutCubic }

            // ===== Home
            Item {
                anchors.fill: parent
                visible: win.page === 0
                // what the selection is
                Column {
                    opacity: win.introT
                    transform: Translate { y: (1 - win.introT) * 40 * win.u }
                    x: 120 * win.u; y: parent.height * 0.10
                    width: parent.width * 0.55
                    spacing: 14 * win.u
                    Item {
                        width: parent.width; height: 150 * win.u
                        Image {
                            id: logoImg
                            visible: status === Image.Ready
                            anchors { left: parent.left; bottom: parent.bottom }
                            height: parent.height; width: Math.min(implicitWidth * height / Math.max(1, implicitHeight), 640 * win.u)
                            source: win.currentGame && win.currentGame.logo ? "file://" + win.currentGame.logo : ""
                            fillMode: Image.PreserveAspectFit
                            horizontalAlignment: Image.AlignLeft
                            asynchronous: true
                            sourceSize.height: 300
                            layer.enabled: visible
                            layer.effect: MultiEffect { shadowEnabled: true; shadowColor: "white"; shadowOpacity: 0.85; shadowBlur: 1.0; shadowScale: 1.04 }
                        }
                        Txt {
                            visible: logoImg.status !== Image.Ready
                            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                            text: win.current ? win.current.title : ""
                            font.pixelSize: 64 * win.u; font.weight: Font.Bold
                            wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight
                        }
                    }
                    Txt {
                        width: parent.width
                        text: win.currentGame ? (win.playing(win.currentGame.id) ? "Playing now" : win.ago(win.currentGame.last)) + (win.gb(win.currentGame.size) ? "  ·  " + win.gb(win.currentGame.size) : "")
                              : win.current ? (win.current.sub || "") : ""
                        color: win.currentGame && win.playing(win.currentGame.id) ? Theme.good : "#b9bfcc"
                        font.pixelSize: 26 * win.u
                    }
                    Item { width: 1; height: 8 * win.u }
                    Rectangle {
                        visible: !!win.current
                        width: playLbl.implicitWidth + 120 * win.u; height: 68 * win.u; radius: height / 2
                        color: "white"
                        Row {
                            anchors.centerIn: parent
                            spacing: 14 * win.u
                            Rectangle { width: 36 * win.u; height: width; radius: width / 2; color: "#101218"; anchors.verticalCenter: parent.verticalCenter
                                Txt { anchors.centerIn: parent; text: "A"; color: "white"; font.pixelSize: 20 * win.u; font.weight: Font.Bold } }
                            Txt { id: playLbl; anchors.verticalCenter: parent.verticalCenter; color: "#101218"; font.pixelSize: 28 * win.u; font.weight: Font.DemiBold
                                text: win.currentGame ? (win.playing(win.currentGame.id) ? "Resume" : "Play") : win.current && win.current.kind === "app" ? "Open" : "Go" }
                        }
                    }
                }

                ListView {
                    id: homeList
                    opacity: win.introT
                    transform: Translate { x: (1 - win.introT) * 160 * win.u }
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                    height: parent.height * 0.44
                    orientation: ListView.Horizontal
                    model: win.homeItems
                    spacing: 22 * win.u
                    leftMargin: 120 * win.u
                    rightMargin: width
                    highlightRangeMode: ListView.StrictlyEnforceRange
                    preferredHighlightBegin: 120 * win.u
                    preferredHighlightEnd: 120 * win.u + 280 * win.u
                    highlightMoveDuration: 320 * Theme.motionScale
                    delegate: Tile { tw: 230 * win.u; th: 330 * win.u; sel: ListView.isCurrentItem && win.page === 0 }
                }
            }

            // ===== Library
            Item {
                anchors.fill: parent
                visible: win.page === 1
                Txt { x: 120 * win.u; y: 0; text: "Library"; font.pixelSize: 56 * win.u; font.weight: Font.Bold }
                Txt { x: 120 * win.u; y: 70 * win.u; text: win.libraryGames.length + " games"; color: "#b9bfcc"; font.pixelSize: 24 * win.u }
                GridView {
                    id: libGrid
                    anchors { fill: parent; topMargin: 130 * win.u; leftMargin: 100 * win.u; rightMargin: 100 * win.u }
                    cellWidth: 250 * win.u; cellHeight: 370 * win.u
                    model: win.libraryGames
                    clip: true
                    highlightMoveDuration: 200 * Theme.motionScale
                    delegate: Item {
                        required property var modelData
                        required property int index
                        readonly property bool cur: GridView.isCurrentItem
                        width: libGrid.cellWidth; height: libGrid.cellHeight
                        Tile { anchors.centerIn: parent; tw: 220 * win.u; th: 330 * win.u; sel: parent.cur && win.page === 1; modelData: parent.modelData; index: parent.index }
                    }
                }
            }

            // ===== Apps
            Item {
                anchors.fill: parent
                visible: win.page === 2
                Txt { x: 120 * win.u; y: 0; text: "Apps"; font.pixelSize: 56 * win.u; font.weight: Font.Bold }
                GridView {
                    id: appGrid
                    anchors { fill: parent; topMargin: 110 * win.u; leftMargin: 100 * win.u; rightMargin: 100 * win.u }
                    cellWidth: 230 * win.u; cellHeight: 250 * win.u
                    model: win.apps
                    clip: true
                    highlightMoveDuration: 200 * Theme.motionScale
                    delegate: Item {
                        required property var modelData
                        required property int index
                        readonly property bool cur: GridView.isCurrentItem
                        width: appGrid.cellWidth; height: appGrid.cellHeight
                        Tile { anchors.centerIn: parent; tw: 200 * win.u; th: 220 * win.u; sel: parent.cur && win.page === 2; modelData: parent.modelData; index: parent.index }
                    }
                }
            }

            // ===== Running
            Item {
                anchors.fill: parent
                visible: win.page === 3
                Txt { x: 120 * win.u; y: 0; text: "Running"; font.pixelSize: 56 * win.u; font.weight: Font.Bold }
                Txt { visible: win.running.length === 0; anchors.centerIn: parent; text: "Nothing is open"; color: "#b9bfcc"; font.pixelSize: 32 * win.u }
                ListView {
                    id: runView
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
                    height: 300 * win.u
                    orientation: ListView.Horizontal
                    model: win.running
                    spacing: 22 * win.u
                    leftMargin: 120 * win.u
                    highlightMoveDuration: 220 * Theme.motionScale
                    delegate: Tile { tw: 360 * win.u; th: 230 * win.u; sel: ListView.isCurrentItem && win.page === 3 }
                }
            }

            // ===== Settings
            Item {
                anchors.fill: parent
                visible: win.page === 4
                Txt { x: 120 * win.u; y: 0; text: "Settings"; font.pixelSize: 56 * win.u; font.weight: Font.Bold }
                ListView {
                    id: setList
                    anchors { fill: parent; topMargin: 110 * win.u; leftMargin: 120 * win.u; rightMargin: 120 * win.u }
                    model: win.settingRows
                    spacing: 10 * win.u
                    clip: true
                    highlightMoveDuration: 160 * Theme.motionScale
                    delegate: SettingRow { sel: ListView.isCurrentItem && win.page === 4 && !win.quick }
                }
            }

            // ===== Power
            Item {
                anchors.fill: parent
                visible: win.page === 5
                Txt { x: 120 * win.u; y: 0; text: "Power"; font.pixelSize: 56 * win.u; font.weight: Font.Bold }
                ListView {
                    id: powerList
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
                    height: 300 * win.u
                    orientation: ListView.Horizontal
                    model: win.powerRowsAll
                    spacing: 28 * win.u
                    leftMargin: (width - (win.powerRowsAll.length * 258 * win.u - 28 * win.u)) / 2
                    highlightMoveDuration: 200 * Theme.motionScale
                    delegate: Item {
                        required property var modelData
                        required property int index
                        readonly property bool sel: ListView.isCurrentItem && win.page === 5
                        readonly property bool arm: win.armed === modelData.key
                        width: 230 * win.u; height: powerList.height
                        Rectangle {
                            width: 230 * win.u; height: 230 * win.u; radius: width / 2
                            anchors.verticalCenter: parent.verticalCenter
                            color: arm ? Theme.bad : sel ? "white" : Qt.rgba(1, 1, 1, 0.09)
                            scale: sel ? 1.12 : 0.94
                            Behavior on color { ColorAnimation { duration: 180 * Theme.motionScale } }
                            Behavior on scale { NumberAnimation { duration: 240 * Theme.motionScale; easing.type: Theme.spatialType; easing.overshoot: 1.4 } }
                            Icon { anchors.centerIn: parent; anchors.verticalCenterOffset: -14 * win.u; name: modelData.icon; size: 84 * win.u; color: arm ? "white" : sel ? "#101218" : "#e4e7ee" }
                            Txt { anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 34 * win.u }
                                text: arm ? "Press A again" : modelData.title; font.pixelSize: 22 * win.u; font.weight: Font.Medium; color: arm ? "white" : sel ? "#101218" : "#e4e7ee" }
                        }
                    }
                }
            }
        }

        // ---- bottom: what the buttons do
        Row {
            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 30 * win.u }
            spacing: 54 * win.u
            component Hint: Row {
                property string pad: ""
                property string what: ""
                spacing: 10 * win.u
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.max(52 * win.u, g.implicitWidth + 26 * win.u); height: 52 * win.u; radius: height / 2
                    color: Qt.rgba(1, 1, 1, 0.14)
                    Txt { id: g; anchors.centerIn: parent; text: parent.parent.pad; font { pixelSize: 24 * win.u; weight: Font.Bold } }
                }
                Txt { anchors.verticalCenter: parent.verticalCenter; text: parent.what; color: "#d3d8e2"; font.pixelSize: 30 * win.u; font.weight: Font.Medium }
            }
            Hint { pad: "A"; what: win.page === 4 || win.page === 5 ? "Choose" : "Select" }
            Hint { pad: "B"; what: win.page === 0 && !win.quick ? "Back to the desktop" : "Back" }
            Hint { pad: "LB RB"; what: "Pages" }
            Hint { pad: "Xbox"; what: win.quick ? "Close quick menu" : "Quick menu" }
        }
    }

    // ------------------------------------------------------------------ the quick menu
    Rectangle {
        id: quickPanel
        width: 560 * win.u
        height: parent.height - 130 * win.u - 70 * win.u
        y: 130 * win.u
        x: win.quick ? parent.width - width - 50 * win.u : parent.width + 20 * win.u
        Behavior on x { NumberAnimation { duration: 320 * Theme.motionScale; easing.type: Easing.OutCubic } }
        // not shown until asked for (at the first open the window has no width yet, which put the panel at the left edge for a moment)
        opacity: win.quick ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 160 * Theme.motionScale } }
        visible: opacity > 0.01 && x < parent.width
        radius: 36 * win.u
        color: Qt.rgba(0.08, 0.09, 0.12, 0.94)
        border { width: 1; color: Qt.rgba(1, 1, 1, 0.1) }
        Txt { x: 36 * win.u; y: 30 * win.u; text: "Quick menu"; font.pixelSize: 34 * win.u; font.weight: Font.Bold }
        ListView {
            id: quickList
            anchors { fill: parent; topMargin: 100 * win.u; leftMargin: 24 * win.u; rightMargin: 24 * win.u; bottomMargin: 24 * win.u }
            model: win.quickRows
            spacing: 8 * win.u
            clip: true
            delegate: SettingRow { sel: ListView.isCurrentItem && win.quick; compact: true }
        }
    }

    // ------------------------------------------------------------------ the first thing a console session shows
    readonly property bool splashed: !shell || !shell.consoleSession || shell.consoleSplashed
    Rectangle {
        anchors.fill: parent
        color: "#08090d"
        visible: !win.splashed || opacity > 0.01
        opacity: win.splashed ? 0 : 1
        Behavior on opacity { NumberAnimation { duration: 700 * Theme.motionScale } }
        Column {
            anchors.centerIn: parent
            spacing: 18 * win.u
            scale: win.splashed ? 1.15 : 1.0
            Behavior on scale { NumberAnimation { duration: 900 * Theme.motionScale; easing.type: Easing.OutCubic } }
            Rectangle { anchors.horizontalCenter: parent.horizontalCenter; width: 120 * win.u; height: width; radius: 28 * win.u; color: Theme.accent
                Rectangle { anchors.centerIn: parent; width: parent.width * 0.5; height: width; radius: 8 * win.u; color: "#08090d" } }
            Txt { anchors.horizontalCenter: parent.horizontalCenter; text: "OXIDE"; font.pixelSize: 64 * win.u; font.weight: Font.Bold; font.letterSpacing: 18 * win.u }
        }
        Timer { running: win.session && win.shown && !win.splashed; interval: 1800; onTriggered: win.shell.consoleSplashed = true }
    }

    // ------------------------------------------------------------------ starting a game
    Rectangle {
        anchors.fill: parent
        color: "#08090d"
        opacity: win.launching ? 0.94 : 0
        visible: opacity > 0.01
        Behavior on opacity { NumberAnimation { duration: 260 * Theme.motionScale } }
        Column {
            anchors.centerIn: parent
            spacing: 26 * win.u
            Rectangle {
                width: 260 * win.u; height: 390 * win.u; radius: 24 * win.u; color: win.tint; clip: true
                anchors.horizontalCenter: parent.horizontalCenter
                scale: win.launching ? 1.0 : 0.85
                Behavior on scale { NumberAnimation { duration: 500 * Theme.motionScale; easing.type: Theme.spatialType } }
                Image { anchors.fill: parent; source: win.launching && win.launching.cover ? "file://" + win.launching.cover : ""; fillMode: Image.PreserveAspectCrop; asynchronous: true }
            }
            Txt { anchors.horizontalCenter: parent.horizontalCenter; text: win.launching ? win.launching.title : ""; font.pixelSize: 42 * win.u; font.weight: Font.Bold }
            Txt { id: starting; anchors.horizontalCenter: parent.horizontalCenter; text: "Starting"; color: "#b9bfcc"; font.pixelSize: 24 * win.u
                property int dots: 0
                Timer { running: !!win.launching; repeat: true; interval: 400; onTriggered: starting.dots = (starting.dots + 1) % 4 }
                onDotsChanged: text = "Starting" + ".".repeat(dots) }
            // an endless bar
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 360 * win.u; height: 6 * win.u; radius: 3 * win.u; color: Qt.rgba(1, 1, 1, 0.12); clip: true
                Rectangle {
                    width: parent.width * 0.35; height: parent.height; radius: height / 2; color: "white"
                    SequentialAnimation on x { running: !!win.launching && Theme.motionScale > 0; loops: Animation.Infinite
                        NumberAnimation { from: -120 * win.u; to: 360 * win.u; duration: 1300 * Theme.motionScale; easing.type: Easing.InOutQuad } }
                }
            }
            Txt { anchors.horizontalCenter: parent.horizontalCenter; text: "B  cancel"; color: "#8b92a1"; font.pixelSize: 20 * win.u }
        }
    }

    // ------------------------------------------------------------------ pieces
    // a card: a game cover, an app icon, a door to another page, or an open window
    component Tile: Item {
        id: tile
        required property var modelData
        required property int index
        property real tw: 220
        property real th: 330
        property bool sel: false
        readonly property var m: modelData
        readonly property bool game: m && m.kind === "game"
        width: sel ? tw * 1.1 : tw
        height: th
        Behavior on width { NumberAnimation { duration: 260 * Theme.motionScale; easing.type: Easing.OutCubic } }
        // glow under the selection
        Rectangle {
            anchors { fill: face; margins: -10 * win.u }
            radius: face.radius + 10 * win.u
            color: win.tint
            opacity: tile.sel ? 0.5 : 0
            Behavior on opacity { NumberAnimation { duration: 250 * Theme.motionScale } }
        }
        Rectangle {
            id: face
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
            height: tile.sel ? tile.th : tile.th * 0.92
            Behavior on height { NumberAnimation { duration: 260 * Theme.motionScale; easing.type: Easing.OutCubic } }
            radius: 22 * win.u
            clip: true
            color: Qt.rgba(1, 1, 1, 0.08)
            border { width: tile.sel ? 4 * win.u : 0; color: "white" }
            // a game: its cover, or a coloured tile with the first letter
            Rectangle {
                anchors.fill: parent
                visible: tile.game
                gradient: Gradient {
                    GradientStop { position: 0; color: Qt.hsla(win.hue(tile.m ? tile.m.title : ""), 0.55, 0.38, 1) }
                    GradientStop { position: 1; color: Qt.hsla(win.hue(tile.m ? tile.m.title : ""), 0.6, 0.18, 1) }
                }
                Txt { anchors.centerIn: parent; text: tile.m && tile.game ? tile.m.title.charAt(0).toUpperCase() : ""; font.pixelSize: 120 * win.u; font.weight: Font.Bold; color: Qt.rgba(1, 1, 1, 0.5) }
            }
            Image {
                anchors.fill: parent
                visible: tile.game && status === Image.Ready
                source: tile.game && tile.m.cover ? "file://" + tile.m.cover : ""
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                sourceSize.width: 500
            }
            // "playing now" badge
            Rectangle {
                visible: tile.game && !!win.playing(tile.m.id)
                x: 12 * win.u; y: 12 * win.u; height: 34 * win.u; width: pl.implicitWidth + 30 * win.u; radius: height / 2
                color: Theme.good
                Txt { id: pl; anchors.centerIn: parent; text: "Playing"; color: "#08210f"; font.pixelSize: 17 * win.u; font.weight: Font.Bold }
            }
            // an app: its icon; a door: a big icon; a window: its name
            Txt { visible: !tile.game && !!tile.m && tile.m.kind === "app"; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 26 * win.u }
                text: tile.m && tile.m.title ? tile.m.title.charAt(0).toUpperCase() : ""; font.pixelSize: 90 * win.u; font.weight: Font.Bold; color: Qt.rgba(1, 1, 1, 0.12) }
            Image {
                visible: !!tile.m && tile.m.kind === "app"
                anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 30 * win.u }
                width: 96 * win.u; height: width
                source: visible ? Quickshell.iconPath(tile.m.icon || "application-x-executable", true) : ""
                sourceSize: Qt.size(192, 192)
            }
            Icon { visible: !!tile.m && tile.m.kind === "page"; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 70 * win.u }
                name: tile.m && tile.m.icon ? tile.m.icon : ""; size: 100 * win.u; color: "white" }
            Icon { visible: !!tile.m && tile.m.kind === "window"; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 40 * win.u }
                name: tile.m && tile.m.focused ? "play" : "view-grid-outline"; size: 80 * win.u; color: tile.m && tile.m.focused ? Theme.good : "#cfd3dc" }
            // names of everything that has no cover
            Column {
                visible: !tile.game
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 18 * win.u }
                spacing: 2 * win.u
                Txt { width: parent.width; text: tile.m ? tile.m.title : ""; font.pixelSize: 27 * win.u; font.weight: Font.DemiBold; wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight; horizontalAlignment: Text.AlignHCenter }
                Txt { width: parent.width; visible: tile.m && !!tile.m.sub; text: tile.m && tile.m.sub ? tile.m.sub : ""; font.pixelSize: 17 * win.u; color: "#b9bfcc"; elide: Text.ElideRight; horizontalAlignment: Text.AlignHCenter }
            }
        }
    }

    // a row on the Settings page or the quick menu
    component SettingRow: Item {
        id: row
        property bool sel: false
        property bool compact: false
        required property var modelData
        required property int index
        width: ListView.view ? ListView.view.width : 400
        height: (compact ? 78 : 92) * win.u
        readonly property real slider: win.rowSlider(modelData.key)
        Rectangle {
            anchors.fill: parent
            radius: height / 2
            color: row.sel ? "white" : Qt.rgba(1, 1, 1, 0.07)
            Behavior on color { ColorAnimation { duration: 160 * Theme.motionScale } }
        }
        Icon { x: 30 * win.u; anchors.verticalCenter: parent.verticalCenter; name: row.modelData.icon; size: 34 * win.u; color: row.sel ? "#101218" : "#e4e7ee" }
        Txt { x: 88 * win.u; anchors.verticalCenter: parent.verticalCenter; text: row.modelData.title; font.pixelSize: (compact ? 24 : 28) * win.u; font.weight: Font.Medium; color: row.sel ? "#101218" : "#e4e7ee" }
        // value, or a slider
        Txt {
            visible: row.slider < 0
            anchors { right: parent.right; rightMargin: 36 * win.u; verticalCenter: parent.verticalCenter }
            text: win.rowValue(row.modelData.key); font.pixelSize: (compact ? 22 : 26) * win.u; color: row.sel ? "#3a4050" : "#b9bfcc"
        }
        Item {
            visible: row.slider >= 0
            anchors { right: parent.right; rightMargin: 36 * win.u; verticalCenter: parent.verticalCenter }
            width: (compact ? 190 : 380) * win.u; height: 30 * win.u
            Rectangle { anchors.verticalCenter: parent.verticalCenter; width: parent.width; height: 8 * win.u; radius: height / 2; color: row.sel ? "#c9cdd8" : Qt.rgba(1, 1, 1, 0.16) }
            Rectangle { anchors.verticalCenter: parent.verticalCenter; width: parent.width * Math.max(0, Math.min(1, row.slider)); height: 8 * win.u; radius: height / 2; color: row.sel ? "#101218" : "white"
                Behavior on width { NumberAnimation { duration: 120 * Theme.motionScale } } }
        }
    }
}
