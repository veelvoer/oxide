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
    // the same for text: it also follows the text scale
    readonly property real ts: u * Theme.textScale

    // ------------------------------------------------------------------ colours
    // The console is always dark (it is looked at from a couch, over artwork), also with a light theme. The accent and the
    // tints are the theme's: what is selected is filled with `accent` and written on in `ink`.
    readonly property color base: "#08090d"                                  // the screen behind everything
    readonly property color panel: Qt.tint("#14171f", Theme.alpha(Theme.accent, 0.06))
    readonly property color fg: "#eceef4"                                    // text and icons
    readonly property color fgSoft: "#b9bfcc"                                // second lines and values
    readonly property color accent: onDark(Theme.accent)
    readonly property color ink: base                                        // on top of accent, good and bad
    readonly property color good: onDark(Theme.good)
    readonly property color bad: onDark(Theme.bad)
    // a see-through light layer: cards, rows, buttons
    function layer(a) { return Theme.alpha(fg, a); }
    // a see-through dark layer, so text stays readable on artwork
    function shade(a) { return Theme.alpha(base, a); }
    function luminance(c) {
        const f = v => v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
        return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
    }
    // a theme colour made light enough for 6:1 against `base` (the accents of light themes are dark)
    function onDark(c) {
        let out = c;
        for (let l = c.hslLightness; l < 0.95 && (luminance(out) + 0.05) / (luminance(base) + 0.05) < 6; l += 0.02)
            out = Qt.hsla(Math.max(0, c.hslHue), c.hslSaturation, l, 1);
        return out;
    }
    // a theme colour as a deep, calm one for the background
    function deep(c) { return Qt.hsla(Math.max(0, c.hslHue), Math.min(0.62, c.hslSaturation), 0.42, 1); }
    component Label: Txt { color: win.fg }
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
        onLoaded: { try { const p = JSON.parse(text()); win.soundsOn = p.sounds !== false; win.pins = Array.isArray(p.pins) ? p.pins : []; } catch (e) {} }
    }
    function savePrefs() { prefs.setText(JSON.stringify({ sounds: soundsOn, pins: pins })); }
    // favourites: "game:<Steam id>" or "app:<desktop file>", first on Home, in the order they were pinned
    property var pins: []
    function pinKey(m) { return !m ? "" : m.kind === "game" ? "game:" + m.id : m.kind === "app" ? "app:" + m.entry.id : ""; }
    function pinned(m) { return pins.indexOf(pinKey(m)) >= 0; }
    function togglePin(m) {
        const k = pinKey(m);
        if (k === "") return;
        pins = pinned(m) ? pins.filter(p => p !== k) : pins.concat([k]);
        savePrefs(); play("message-new-instant");
    }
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
    readonly property var pinnedItems: pins.map(k => games.concat(apps).find(m => pinKey(m) === k)).filter(m => !!m)
    readonly property var homeItems: pinnedItems.concat(games.filter(g => !pinned(g)).slice(0, 14)).concat([
        { kind: "page", title: "Library", sub: libraryGames.length + " games", icon: "library", page: 1 },
        { kind: "page", title: "Apps", sub: apps.length + " apps", icon: "apps", page: 2 },
        { kind: "page", title: "Music", sub: "YouTube Music", icon: "music", page: 6 },
        { kind: "page", title: "Settings", sub: "Sound, screen, network", icon: "cog-outline", page: 4 }
    ])

    // windows that are open: games by their Steam id, everything else by workspace
    function playing(id) { return OxideState.windows.find(w => w.app_id === "steam_app_" + id) || null; }
    property var running: []
    function refreshRunning() {
        const r = OxideState.windows.filter(w => w.workspace < 100 && w.app_id !== "" && w.app_id !== "oxide-console")
            .map(w => ({ kind: "window", title: w.title || w.app_id, sub: w.app_id, ws: w.workspace, uid: w.uid, focused: w.focused, app: w.app_id }));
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
        { name: "Running", icon: "view-grid-outline" }, { name: "Settings", icon: "cog-outline" }, { name: "Power", icon: "power" },
        { name: "Music", icon: "music" }
    ]
    // left to right in the top bar
    readonly property var pageOrder: [0, 1, 2, 6, 3, 4, 5]
    function stepPage(d) { goPage(pageOrder[(pageOrder.indexOf(page) + d + pageOrder.length) % pageOrder.length]); }
    readonly property var views: [homeList, libGrid, appGrid, runView, setList, powerList]
    readonly property var view: views[page] || homeList
    // the thing the selection is on (drives the background and the details)
    readonly property var current: {
        const m = [homeItems, libraryGames, apps, running, null, null, null][page];
        if (!m) return null;
        return m[Math.max(0, Math.min(view.currentIndex, m.length - 1))] || null;
    }
    readonly property var currentGame: current && current.kind === "game" ? current : null
    property bool quick: false
    // opened over a program that is running (a game): only the quick menu, over the picture of the game; B or the Guide button
    // goes back to the game, "Console home" opens the console itself
    property bool over: false
    property real fullT: over ? 0 : 1
    Behavior on fullT { NumberAnimation { duration: 220 * Theme.motionScale } }
    property real introT: 1
    NumberAnimation { id: intro; target: win; property: "introT"; from: 0; to: 1; duration: 800 * Theme.motionScale + 1; easing.type: Easing.OutCubic }
    property var launching: null     // { title, cover, id }
    property real launchedAt: 0

    function goPage(n) { over = false; const k = (n + pages.length) % pages.length; if (k === page) return; page = k; pageSwap.restart(); play("message-new-instant"); }
    // the compositor opens the next program fullscreen and comes back here when it closes; in an "app" the controller is the
    // keyboard and the pointer
    function tell(action) { Quickshell.execDetached(["oxide-ctl", "dispatch", JSON.stringify(action)]); }
    function starts(kind) { tell({ "type": "console_launch", "arg": kind }); }
    // Everything that is started from here goes through this: a "Starting" screen until its window is there, then the console gets
    // out of its way. `kind`: "game" or "app".
    property var knownWindows: ({})
    property bool slow: false
    property string trouble: ""         // the last start that failed, shown for a few seconds
    function begin(item, kind, run) {
        const k = {};
        for (const w of OxideState.windows) k[w.uid] = true;
        knownWindows = k;
        trouble = ""; slow = false;
        launching = { title: item.title, cover: item.cover || "", id: item.id || "", kind: kind };
        launchedAt = Date.now();
        starts(kind); run(); play("complete");
    }
    function stopWaiting(why) {
        if (!launching) return;
        launching = null; slow = false;
        starts("none");
        if (why) { trouble = why; troubleGone.restart(); play("dialog-warning"); }
    }
    // the window of what was started: the compositor makes it fullscreen; a small program may stay small
    function arrived() {
        const l = launching;
        if (!l) return false;
        const old = Date.now() - launchedAt > 4000;
        return OxideState.windows.some(w => !knownWindows[w.uid] && w.app_id !== "" && !(l.kind === "game" && w.app_id.toLowerCase() === "steam") && (w.fullscreen || old && l.kind === "app"));
    }
    function openSettings(args) { quick = false; over = false; begin({ title: "Settings" }, "app", () => Quickshell.execDetached(["oxide-settings"].concat(args))); }
    function closeWindow(uid) { Quickshell.execDetached(["oxide-ctl", "window", String(uid), "close"]); }
    // X on the Running page
    function closeRunning() {
        if (page !== 3 || !current) return;
        closeWindow(current.uid);
        play("complete");
    }
    function launchGame(g) {
        const w = playing(g.id);
        if (w) { tell({ "type": "focus_window", "arg": w.uid }); play("complete"); win.dismissed(); return; }
        // (a Flatpak Steam has no `steam` command)
        begin(g, "game", () => Quickshell.execDetached(["sh", "-c", "if command -v steam >/dev/null; then exec steam \"$1\"; else exec flatpak run com.valvesoftware.Steam \"$1\"; fi", "sh", "steam://rungameid/" + g.id]));
    }
    function activate() {
        if (quick) { quickAct(); return; }
        if (launching) return;
        const c = current;
        if (page === 6) { musicPage.activate(); return; }
        if (page === 4) { setAct(setList.currentIndex); return; }
        if (page === 5) { powerAct(powerList.currentIndex); return; }
        if (!c) return;
        if (c.kind === "game") launchGame(c);
        else if (c.kind === "page") goPage(c.page);
        else if (c.kind === "app") begin(c, (c.entry.categories || []).indexOf("Game") >= 0 ? "game" : "app", () => c.entry.execute());
        else if (c.kind === "window") { tell({ "type": "focus_window", "arg": c.uid }); win.dismissed(); }
    }
    function back() {
        if (launching) { stopWaiting(""); return; }
        if (over) { win.dismissed(); return; }
        if (quick) { quick = false; return; }
        if (page === 6 && musicPage.back()) return;
        if (page !== 0) { goPage(0); return; }
        win.dismissed();
    }
    function move(dx, dy) {
        if (quick) { quickMove(dx, dy); return; }
        if (launching) return;
        if (page === 6) { musicPage.move(dx, dy); return; }
        const v = view;
        if (page === 4) { if (dy !== 0) { dy > 0 ? v.incrementCurrentIndex() : v.decrementCurrentIndex(); } else adjust(setList.currentIndex, dx); return; }
        if (v.moveCurrentIndexLeft) {            // a grid
            if (dx < 0) v.moveCurrentIndexLeft(); else if (dx > 0) v.moveCurrentIndexRight();
            else if (dy < 0) v.moveCurrentIndexUp(); else if (dy > 0) v.moveCurrentIndexDown();
        } else if (dx !== 0) { dx > 0 ? v.incrementCurrentIndex() : v.decrementCurrentIndex(); }
    }

    onShownChanged: if (shown) {
        over = !!behind; page = 0; homeList.currentIndex = 0; quick = over; quickList.currentIndex = 0; launching = null; slow = false; refreshRunning(); keys.forceActiveFocus(); play("service-login"); intro.restart();
    }
    // a launched game's window showed up: get out of its way
    Connections {
        target: OxideState
        function onWindowsChanged() {
            if (win.launching && !done.running && win.arrived()) done.restart();
        }
    }
    Timer { id: done; interval: 900; onTriggered: { if (win.launching) { win.launching = null; win.dismissed(); } } }
    Timer {
        running: !!win.launching; interval: 1000; repeat: true
        onTriggered: {
            const t = (Date.now() - win.launchedAt) / 1000, app = win.launching.kind === "app";
            if (!done.running && win.arrived()) { done.restart(); return; }
            win.slow = t > 25;
            // a program that was open already shows itself in its old window: nothing new to wait for
            if (app && t > 12) { win.launching = null; win.starts("none"); win.dismissed(); }
            else if (t > 300) win.stopWaiting(win.launching.title + " did not start. Open Steam on the desktop to see why.");
        }
    }
    Timer { id: troubleGone; interval: 8000; onTriggered: win.trouble = "" }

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
    // what is open behind the console: the last program started from here, or any fullscreen window
    readonly property var behind: OxideState.windows.find(w => w.workspace < 100 && w.fullscreen) || null
    readonly property var quickRows: (behind ? [{ key: "resume", title: "Back to " + (behind.title || behind.app_id), icon: "play" }, { key: "home", title: "Console home", icon: "home" }, { key: "closebehind", title: "Close it", icon: "close" }] : []).concat([{ key: "music", title: "Music", icon: "music" }, { key: "shuffle", title: "Shuffle", icon: "shuffle" }, { key: "musiclib", title: "Choose music", icon: "playlist-music" }])
        .concat(settingRows.slice(0, 5)).concat([{ key: "close", title: "Close the console", icon: "close" }])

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
        case "shuffle": return Music.shuffleOn ? "On" : "Off";
        case "closebehind": return armed === "closebehind" ? "Press A again: unsaved progress is lost" : "";
        case "sounds": return soundsOn ? "On" : "Off";
        case "session": return armed === "session" ? "Press A again: this closes your programs" : session ? "Switch to the desktop" : "Restart as a console";
        case "wifi": return Sys.wifiNet ? Sys.wifiNet.name : "Not connected";
        default: return "";
        }
    }
    function rowSlider(key) { return key === "volume" ? Sys.volume : key === "bright" && brightness >= 0 ? brightness / 100 : -1; }
    function rowAct(key) {
        switch (key) {
        case "resume": if (behind) { tell({ "type": "focus_window", "arg": behind.uid }); win.dismissed(); } break;
        case "home": quick = false; over = false; goPage(0); break;
        case "closebehind":
            if (armed !== "closebehind") { armed = "closebehind"; disarm.restart(); play("dialog-warning"); return; }
            armed = "";
            if (behind) closeWindow(behind.uid);
            quick = false; over = false;
            break;
        case "music": if (Music.cardActive) Music.toggle(); else { quick = false; goPage(6); } break;
        case "musiclib": quick = false; goPage(6); break;
        case "shuffle": Music.setShuffle(!Music.shuffleOn); play("device-added"); break;
        case "mute": Sys.toggleMute(); break;
        case "dnd": if (win.shell) win.shell.dnd = !win.shell.dnd; break;
        case "sounds": soundsOn = !soundsOn; savePrefs(); break;
        case "wifi": openSettings(["wifi"]); break;
        case "bt": openSettings(["bluetooth"]); break;
        case "all": openSettings([]); break;
        case "close": win.dismissed(); break;
        case "session":
            if (armed !== "session") { armed = "session"; disarm.restart(); play("dialog-warning"); return; }
            armed = "";
            Quickshell.execDetached(["oxide-ctl", "session", session ? "desktop" : "console"]);
            break;
        }
    }
    function rowAdjust(key, dx) {
        if (key === "music") { if (dx > 0) Music.next(); else if (dx < 0) Music.prev(); }
        else if (key === "volume") Sys.setVolume(Sys.volume + dx * 0.05);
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
    // (a game has a colour of its own, made from its title; everywhere else it is the theme's)
    property color tint: currentGame ? Qt.hsla(hue(currentGame.title), 0.62, 0.42, 1) : deep(Theme.accent)
    readonly property color tint2: currentGame ? Qt.hsla((tint.hslHue + 0.55) % 1, 0.6, 0.4, 1) : deep(Theme.tertiary)
    readonly property color tint3: currentGame ? Qt.hsla((tint.hslHue + 0.12) % 1, 0.7, 0.45, 1) : deep(Theme.accentSoft)
    Behavior on tint { ColorAnimation { duration: 600 * Theme.motionScale } }

    Rectangle { anchors.fill: parent; color: win.base; opacity: win.t * win.fullT }
    // over a game: its picture stays, a little darker
    Rectangle { anchors.fill: parent; color: "#000000"; opacity: win.t * (1 - win.fullT) * 0.45 }

    // soft drifting colour blobs (they carry the look when a game has no artwork)
    Item {
        id: orbs
        anchors.fill: parent
        opacity: win.t * 0.9 * win.fullT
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
        Orb { sx: 0.85; sy: 0.75; dx: 0.1; dy: 0.08; ms: 17000; opacity: 0.30; c: win.tint2 }
        Orb { sx: 0.55; sy: 0.1; dx: 0.12; dy: 0.1; ms: 21000; width: win.height * 0.5; opacity: 0.22; c: win.tint3 }
    }

    // artwork: two layers that cross-fade, with a slow zoom
    Item {
        id: hero
        anchors.fill: parent
        opacity: win.t * win.fullT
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
        opacity: win.t * win.fullT
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: win.shade(0.86) }
            GradientStop { position: 0.55; color: win.shade(0.35) }
            GradientStop { position: 1.0; color: win.shade(0.15) }
        }
    }
    Rectangle {
        anchors.fill: parent
        opacity: win.t * win.fullT
        gradient: Gradient {
            GradientStop { position: 0.0; color: win.shade(0.55) }
            GradientStop { position: 0.35; color: win.shade(0) }
            GradientStop { position: 0.6; color: win.shade(0.2) }
            GradientStop { position: 1.0; color: win.shade(0.92) }
        }
    }

    // ------------------------------------------------------------------ keys
    Item {
        id: keys
        anchors.fill: parent
        focus: true
        opacity: win.t * win.fullT
        transform: Translate { y: (1 - win.t) * 30 * win.u }

        Keys.onPressed: event => {
            event.accepted = true;
            switch (event.key) {
            case Qt.Key_Left: win.move(-1, 0); break;
            case Qt.Key_Right: win.move(1, 0); break;
            case Qt.Key_Up: win.move(0, -1); break;
            case Qt.Key_Down: win.move(0, 1); break;
            case Qt.Key_PageUp: win.over = false; win.quick = false; win.stepPage(-1); break;
            case Qt.Key_PageDown: win.over = false; win.quick = false; win.stepPage(1); break;
            case Qt.Key_Return: case Qt.Key_Enter: win.activate(); break;
            case Qt.Key_F1: if (win.page === 3 && !win.quick) win.closeRunning(); else Music.toggle(); break;
            case Qt.Key_F2: if (win.page <= 2 && !win.quick && win.pinKey(win.current) !== "") win.togglePin(win.current); else Music.next(); break;
            case Qt.Key_Backspace: if (win.page === 6 && musicPage.typing) musicPage.erase(); break;
            case Qt.Key_F9: win.over = false; win.quick = false; win.goPage(0); break;
            case Qt.Key_F10: win.over = false; win.quick = false; win.goPage(4); break;
            case Qt.Key_F12: if (win.over) { win.dismissed(); break; } win.quick = !win.quick; if (win.quick) { quickList.currentIndex = 0; win.play("device-added"); } break;
            case Qt.Key_Escape: win.back(); break;
            default:
                if (win.page === 6 && !win.quick && musicPage.typing && event.text.length === 1 && event.text >= " ") musicPage.type(event.text);
                else event.accepted = false;
            }
        }

        // ---- top bar: profile, pages, status
        Row {
            x: 80 * win.u; y: 44 * win.u
            spacing: 16 * win.u
            Rectangle {
                width: 56 * win.u; height: width; radius: width / 2
                color: win.accent
                Label { anchors.centerIn: parent; text: (Quickshell.env("USER") || "?").charAt(0).toUpperCase(); font.pixelSize: 28 * win.ts; font.weight: Font.Bold; color: win.ink }
            }
            Label { anchors.verticalCenter: parent.verticalCenter; text: Quickshell.env("USER") || ""; font.pixelSize: 24 * win.ts; font.weight: Font.Medium }
        }
        Row {
            id: pageBar
            anchors.horizontalCenter: parent.horizontalCenter
            y: 40 * win.u
            spacing: 14 * win.u
            Repeater {
                model: win.pageOrder
                delegate: Item {
                    required property int modelData
                    readonly property var info: win.pages[modelData]
                    readonly property bool on: modelData === win.page
                    width: on ? 64 * win.u + lbl.implicitWidth + 24 * win.u : 64 * win.u
                    height: 64 * win.u
                    Behavior on width { NumberAnimation { duration: 260 * Theme.motionScale; easing.type: Easing.OutCubic } }
                    Rectangle {
                        anchors.fill: parent
                        radius: height / 2
                        color: on ? win.accent : win.layer(0.08)
                        Behavior on color { ColorAnimation { duration: 200 * Theme.motionScale } }
                    }
                    Icon { x: 16 * win.u; anchors.verticalCenter: parent.verticalCenter; name: info.icon; size: 32 * win.u; color: on ? win.ink : win.fg }
                    Label {
                        id: lbl
                        x: 64 * win.u; anchors.verticalCenter: parent.verticalCenter
                        text: info.name
                        opacity: on ? 1 : 0
                        Behavior on opacity { NumberAnimation { duration: 200 * Theme.motionScale } }
                        color: win.ink; font.pixelSize: 24 * win.ts; font.weight: Font.DemiBold
                    }
                }
            }
        }
        Row {
            anchors { right: parent.right; rightMargin: 80 * win.u }
            y: 44 * win.u; height: 56 * win.u
            spacing: 20 * win.u
            Icon { anchors.verticalCenter: parent.verticalCenter; name: "controller"; size: 30 * win.u; color: win.fg }
            Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.wifiIcon; size: 28 * win.u; color: win.fg }
            Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.volumeIcon; size: 28 * win.u; color: win.fg }
            Row {
                visible: Sys.hasBattery
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6 * win.u
                Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.batteryIcon; size: 28 * win.u; color: win.fg }
                Label { anchors.verticalCenter: parent.verticalCenter; text: Sys.batteryPct + "%"; font.pixelSize: 22 * win.ts; color: win.fg }
            }
            Label {
                id: clock
                anchors.verticalCenter: parent.verticalCenter
                font.pixelSize: 36 * win.ts; font.weight: Font.Medium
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
                        Label {
                            visible: logoImg.status !== Image.Ready
                            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                            text: win.current ? win.current.title : ""
                            font.pixelSize: 64 * win.ts; font.weight: Font.Bold
                            wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight
                        }
                    }
                    Label {
                        width: parent.width
                        text: win.currentGame ? (win.playing(win.currentGame.id) ? "Playing now" : win.ago(win.currentGame.last)) + (win.gb(win.currentGame.size) ? "  ·  " + win.gb(win.currentGame.size) : "")
                              : win.current ? (win.current.sub || "") : ""
                        color: win.currentGame && win.playing(win.currentGame.id) ? win.good : win.fgSoft
                        font.pixelSize: 26 * win.ts
                    }
                    Item { width: 1; height: 8 * win.u }
                    Rectangle {
                        visible: !!win.current
                        width: playLbl.implicitWidth + 120 * win.u; height: 68 * win.u; radius: height / 2
                        color: win.accent
                        Row {
                            anchors.centerIn: parent
                            spacing: 14 * win.u
                            Rectangle { width: 36 * win.u; height: width; radius: width / 2; color: win.ink; anchors.verticalCenter: parent.verticalCenter
                                Label { anchors.centerIn: parent; text: "A"; color: win.accent; font.pixelSize: 20 * win.ts; font.weight: Font.Bold } }
                            Label { id: playLbl; anchors.verticalCenter: parent.verticalCenter; color: win.ink; font.pixelSize: 28 * win.ts; font.weight: Font.DemiBold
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
                Label { x: 120 * win.u; y: 0; text: "Library"; font.pixelSize: 56 * win.ts; font.weight: Font.Bold }
                Label { x: 120 * win.u; y: 70 * win.ts; text: win.libraryGames.length + " games"; color: win.fgSoft; font.pixelSize: 24 * win.ts }
                GridView {
                    id: libGrid
                    anchors { fill: parent; topMargin: 40 * win.u + 90 * win.ts; leftMargin: 100 * win.u; rightMargin: 100 * win.u }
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
                Label { x: 120 * win.u; y: 0; text: "Apps"; font.pixelSize: 56 * win.ts; font.weight: Font.Bold }
                GridView {
                    id: appGrid
                    anchors { fill: parent; topMargin: 30 * win.u + 80 * win.ts; leftMargin: 100 * win.u; rightMargin: 100 * win.u }
                    cellWidth: 150 * win.u + 80 * win.ts; cellHeight: tileH + 30 * win.u
                    // room for an icon, two lines of name and a line under it
                    readonly property real tileH: 162 * win.u + 100 * win.ts
                    model: win.apps
                    clip: true
                    highlightMoveDuration: 200 * Theme.motionScale
                    delegate: Item {
                        required property var modelData
                        required property int index
                        readonly property bool cur: GridView.isCurrentItem
                        width: appGrid.cellWidth; height: appGrid.cellHeight
                        Tile { anchors.centerIn: parent; tw: appGrid.cellWidth - 30 * win.u; th: appGrid.tileH; sel: parent.cur && win.page === 2; modelData: parent.modelData; index: parent.index }
                    }
                }
            }

            // ===== Running
            Item {
                anchors.fill: parent
                visible: win.page === 3
                Label { x: 120 * win.u; y: 0; text: "Running"; font.pixelSize: 56 * win.ts; font.weight: Font.Bold }
                Label { visible: win.running.length === 0; anchors.centerIn: parent; text: "Nothing is open"; color: win.fgSoft; font.pixelSize: 32 * win.ts }
                ListView {
                    id: runView
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
                    height: appGrid.tileH + 40 * win.u
                    orientation: ListView.Horizontal
                    model: win.running
                    spacing: 22 * win.u
                    leftMargin: 120 * win.u
                    highlightMoveDuration: 220 * Theme.motionScale
                    delegate: Tile { tw: 360 * win.u; th: appGrid.tileH; sel: ListView.isCurrentItem && win.page === 3 }
                }
            }

            // ===== Settings
            Item {
                anchors.fill: parent
                visible: win.page === 4
                Label { x: 120 * win.u; y: 0; text: "Settings"; font.pixelSize: 56 * win.ts; font.weight: Font.Bold }
                ListView {
                    id: setList
                    anchors { fill: parent; topMargin: 30 * win.u + 80 * win.ts; leftMargin: 120 * win.u; rightMargin: 120 * win.u }
                    model: win.settingRows
                    spacing: 10 * win.u
                    clip: true
                    highlightMoveDuration: 160 * Theme.motionScale
                    delegate: SettingRow { sel: ListView.isCurrentItem && win.page === 4 && !win.quick }
                }
            }

            // ===== Music
            ConsoleMusic {
                id: musicPage
                anchors.fill: parent
                visible: win.page === 6
                active: visible && win.shown
                con: win
            }

            // ===== Power
            Item {
                anchors.fill: parent
                visible: win.page === 5
                Label { x: 120 * win.u; y: 0; text: "Power"; font.pixelSize: 56 * win.ts; font.weight: Font.Bold }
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
                            color: arm ? win.bad : sel ? win.accent : win.layer(0.09)
                            scale: sel ? 1.12 : 0.94
                            Behavior on color { ColorAnimation { duration: 180 * Theme.motionScale } }
                            Behavior on scale { NumberAnimation { duration: 240 * Theme.motionScale; easing.type: Theme.spatialType; easing.overshoot: 1.4 } }
                            Icon { anchors.centerIn: parent; anchors.verticalCenterOffset: -14 * win.u; name: modelData.icon; size: 84 * win.u; color: arm || sel ? win.ink : win.fg }
                            Label { anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 34 * win.u }
                                text: arm ? "Press A again" : modelData.title; font.pixelSize: 22 * win.ts; font.weight: Font.Medium; color: arm || sel ? win.ink : win.fg }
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
                    color: win.layer(0.14)
                    Label { id: g; anchors.centerIn: parent; text: parent.parent.pad; font { pixelSize: 24 * win.ts; weight: Font.Bold } }
                }
                Label { anchors.verticalCenter: parent.verticalCenter; text: parent.what; color: win.fg; font.pixelSize: 30 * win.ts; font.weight: Font.Medium }
            }
            Hint { pad: "A"; what: win.page === 4 || win.page === 5 ? "Choose" : "Select" }
            Hint { pad: "B"; what: win.page === 0 && !win.quick ? "Back to the desktop" : "Back" }
            Hint { visible: win.page <= 2 && !win.quick && win.pinKey(win.current) !== ""; pad: "Y"; what: win.pinned(win.current) ? "Unpin" : "Pin to Home" }
            Hint { visible: win.page === 3 && win.running.length > 0; pad: "X"; what: "Close" }
            Hint { visible: win.page === 6 && Music.cardActive; pad: "X"; what: Music.cardPlaying ? "Pause" : Music.player.active ? "Play" : "Continue" }
            Hint { visible: win.page === 6 && Music.cardActive; pad: "Y"; what: "Next song" }
            Hint { pad: "LB RB"; what: "Pages" }
            Hint { pad: "Xbox"; what: win.quick ? "Close quick menu" : "Quick menu" }
        }
    }

    // ------------------------------------------------------------------ the quick menu
    Rectangle {
        id: quickPanel
        width: 200 * win.u + 360 * win.ts
        height: parent.height - 130 * win.u - 70 * win.u
        y: 130 * win.u
        x: win.quick ? parent.width - width - 50 * win.u : parent.width + 20 * win.u
        Behavior on x { NumberAnimation { duration: 320 * Theme.motionScale; easing.type: Easing.OutCubic } }
        // not shown until asked for (at the first open the window has no width yet, which put the panel at the left edge for a moment)
        opacity: win.quick ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 160 * Theme.motionScale } }
        visible: opacity > 0.01 && x < parent.width
        radius: 36 * win.u
        color: Theme.alpha(win.panel, 0.94)
        border { width: 1; color: win.layer(0.1) }
        Label { x: 36 * win.u; y: 30 * win.u; text: "Quick menu"; font.pixelSize: 34 * win.ts; font.weight: Font.Bold }
        // the time (over a game there is no other clock)
        property date now: new Date()
        Timer { running: win.shown; repeat: true; interval: 5000; triggeredOnStart: true; onTriggered: quickPanel.now = new Date() }
        Column {
            anchors { right: parent.right; rightMargin: 36 * win.u; top: parent.top; topMargin: 22 * win.u }
            Label { anchors.right: parent.right; text: Qt.formatTime(quickPanel.now, "HH:mm"); font.pixelSize: 44 * win.ts; font.weight: Font.Bold }
            Label { anchors.right: parent.right; text: Qt.formatDate(quickPanel.now, "ddd d MMM"); font.pixelSize: 20 * win.ts; color: win.fgSoft }
        }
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
        color: win.base
        visible: !win.splashed || opacity > 0.01
        opacity: win.splashed ? 0 : 1
        Behavior on opacity { NumberAnimation { duration: 700 * Theme.motionScale } }
        Column {
            anchors.centerIn: parent
            spacing: 18 * win.u
            scale: win.splashed ? 1.15 : 1.0
            Behavior on scale { NumberAnimation { duration: 900 * Theme.motionScale; easing.type: Easing.OutCubic } }
            Rectangle { anchors.horizontalCenter: parent.horizontalCenter; width: 120 * win.u; height: width; radius: 28 * win.u; color: win.accent
                Rectangle { anchors.centerIn: parent; width: parent.width * 0.5; height: width; radius: 8 * win.u; color: win.base } }
            Label { anchors.horizontalCenter: parent.horizontalCenter; text: "OXIDE"; font.pixelSize: 64 * win.ts; font.weight: Font.Bold; font.letterSpacing: 18 * win.u }
        }
        Timer { running: win.session && win.shown && !win.splashed; interval: 1800; onTriggered: win.shell.consoleSplashed = true }
    }

    // ------------------------------------------------------------------ starting a game
    Rectangle {
        anchors.fill: parent
        color: win.base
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
            Label { anchors.horizontalCenter: parent.horizontalCenter; text: win.launching ? win.launching.title : ""; font.pixelSize: 42 * win.ts; font.weight: Font.Bold }
            Label { id: starting; anchors.horizontalCenter: parent.horizontalCenter; text: "Starting"; color: win.fgSoft; font.pixelSize: 24 * win.ts
                property int dots: 0
                Timer { running: !!win.launching; repeat: true; interval: 400; onTriggered: starting.dots = (starting.dots + 1) % 4 }
                onDotsChanged: text = (win.slow ? "Still starting. Steam may be updating it or preparing its shaders" : "Starting") + ".".repeat(dots) }
            // an endless bar
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 360 * win.u; height: 6 * win.u; radius: 3 * win.u; color: win.layer(0.12); clip: true
                Rectangle {
                    width: parent.width * 0.35; height: parent.height; radius: height / 2; color: win.accent
                    SequentialAnimation on x { running: !!win.launching && Theme.motionScale > 0; loops: Animation.Infinite
                        NumberAnimation { from: -120 * win.u; to: 360 * win.u; duration: 1300 * Theme.motionScale; easing.type: Easing.InOutQuad } }
                }
            }
            Label { anchors.horizontalCenter: parent.horizontalCenter; text: "B  cancel"; color: win.fgSoft; font.pixelSize: 20 * win.ts }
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
            color: win.layer(0.08)
            border { width: tile.sel ? 4 * win.u : 0; color: win.accent }
            // a game: its cover, or a coloured tile with the first letter
            Rectangle {
                anchors.fill: parent
                visible: tile.game
                gradient: Gradient {
                    GradientStop { position: 0; color: Qt.hsla(win.hue(tile.m ? tile.m.title : ""), 0.55, 0.38, 1) }
                    GradientStop { position: 1; color: Qt.hsla(win.hue(tile.m ? tile.m.title : ""), 0.6, 0.18, 1) }
                }
                Label { anchors.centerIn: parent; text: tile.m && tile.game ? tile.m.title.charAt(0).toUpperCase() : ""; font.pixelSize: 120 * win.ts; font.weight: Font.Bold; color: win.layer(0.5) }
            }
            Image {
                anchors.fill: parent
                visible: tile.game && status === Image.Ready
                source: tile.game && tile.m.cover ? "file://" + tile.m.cover : ""
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                sourceSize.width: 500
            }
            Rectangle {
                visible: win.pins.length > 0 && !!tile.m && win.pinned(tile.m)
                anchors { right: parent.right; top: parent.top; margins: 12 * win.u }
                width: 36 * win.u; height: width; radius: width / 2; color: Theme.alpha(win.base, 0.6); z: 2
                Icon { anchors.centerIn: parent; name: "pin"; size: 20 * win.u; color: win.accent }
            }
            // "playing now" badge
            Rectangle {
                visible: tile.game && !!win.playing(tile.m.id)
                x: 12 * win.u; y: 12 * win.u; height: 34 * win.u; width: pl.implicitWidth + 30 * win.u; radius: height / 2
                color: win.good
                Label { id: pl; anchors.centerIn: parent; text: "Playing"; color: win.ink; font.pixelSize: 17 * win.ts; font.weight: Font.Bold }
            }
            // an app: its icon; a door: a big icon; a window: its name
            Label { visible: !!tile.m && tile.m.kind === "app" && appIcon.status !== Image.Ready; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 26 * win.u }
                text: tile.m && tile.m.title ? tile.m.title.charAt(0).toUpperCase() : ""; font.pixelSize: 90 * win.ts; font.weight: Font.Bold; color: win.layer(0.12) }
            Image {
                id: appIcon
                visible: !!tile.m && tile.m.kind === "app"
                anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 30 * win.u }
                width: 96 * win.u; height: width
                source: visible ? Quickshell.iconPath(tile.m.icon || "application-x-executable", true) : ""
                sourceSize: Qt.size(192, 192)
            }
            Icon { visible: !!tile.m && tile.m.kind === "page"; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 70 * win.u }
                name: tile.m && tile.m.kind === "page" ? tile.m.icon : ""; size: 100 * win.u; color: win.fg }
            Icon { visible: !!tile.m && tile.m.kind === "window"; anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 40 * win.u }
                name: tile.m && tile.m.focused ? "play" : "view-grid-outline"; size: 80 * win.u; color: tile.m && tile.m.focused ? win.good : win.fg }
            // names of everything that has no cover
            Column {
                visible: !tile.game
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 18 * win.u }
                spacing: 2 * win.u
                Label { width: parent.width; text: tile.m ? tile.m.title : ""; font.pixelSize: 27 * win.ts; font.weight: Font.DemiBold; wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight; horizontalAlignment: Text.AlignHCenter }
                Label { width: parent.width; visible: tile.m && !!tile.m.sub; text: tile.m && tile.m.sub ? tile.m.sub : ""; font.pixelSize: 17 * win.ts; color: win.fgSoft; elide: Text.ElideRight; horizontalAlignment: Text.AlignHCenter }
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
        readonly property bool music: modelData.key === "music"
        height: (music ? 188 : compact ? 78 : 92) * win.u
        readonly property real slider: win.rowSlider(modelData.key)
        Rectangle {
            anchors.fill: parent
            radius: row.music ? 40 * win.u : height / 2
            color: row.sel ? win.accent : win.layer(0.07)
            Behavior on color { ColorAnimation { duration: 160 * Theme.motionScale } }
        }
        // the music card: cover, title, artist, progress; left and right skip, A plays or pauses
        Item {
            visible: row.music
            anchors { fill: parent; margins: 18 * win.u }
            Rectangle {
                id: cover
                width: parent.height; height: parent.height; radius: 22 * win.u
                color: row.sel ? Theme.alpha(win.ink, 0.18) : win.layer(0.1)
                clip: true
                Image { anchors.fill: parent; fillMode: Image.PreserveAspectCrop; asynchronous: true; source: Music.cardArt; visible: status === Image.Ready }
                Icon { anchors.centerIn: parent; name: "music"; size: 44 * win.u; color: row.sel ? win.ink : win.fgSoft; visible: Music.cardArt === "" }
            }
            Column {
                anchors { left: cover.right; leftMargin: 22 * win.u; right: parent.right; verticalCenter: parent.verticalCenter }
                spacing: 4 * win.u
                Label { width: parent.width; elide: Text.ElideRight; text: Music.cardTitle; font.pixelSize: 26 * win.ts; font.weight: Font.Bold; color: row.sel ? win.ink : win.fg }
                Label { width: parent.width; elide: Text.ElideRight; text: Music.cardSub; font.pixelSize: 20 * win.ts; color: row.sel ? win.ink : win.fgSoft; opacity: 0.85 }
                Item { width: 1; height: 6 * win.u }
                Row {
                    spacing: 26 * win.u
                    Icon { name: "skip-previous"; size: 36 * win.u; color: row.sel ? win.ink : win.fgSoft; opacity: Music.cardActive ? 1 : 0.35 }
                    Icon { name: Music.cardPlaying ? "pause" : "play"; size: 40 * win.u; color: row.sel ? win.ink : win.fg }
                    Icon { name: "skip-next"; size: 36 * win.u; color: row.sel ? win.ink : win.fgSoft; opacity: Music.cardActive ? 1 : 0.35 }
                }
                Rectangle {
                    visible: Music.cardActive
                    width: parent.width; height: 6 * win.u; radius: height / 2
                    color: row.sel ? Theme.alpha(win.ink, 0.28) : win.layer(0.16)
                    Rectangle { width: parent.width * Math.max(0, Math.min(1, Music.cardAt)); height: parent.height; radius: height / 2; color: row.sel ? win.ink : win.accent }
                }
            }
        }
        Icon { visible: !row.music; x: 30 * win.u; anchors.verticalCenter: parent.verticalCenter; name: row.modelData.icon; size: 34 * win.u; color: row.sel ? win.ink : win.fg }
        Label { visible: !row.music; x: 88 * win.u; anchors.verticalCenter: parent.verticalCenter; width: parent.width - x - 52 * win.u - (row.slider < 0 ? val.implicitWidth : sld.width); elide: Text.ElideRight; text: row.modelData.title; font.pixelSize: (compact ? 24 : 28) * win.ts; font.weight: Font.Medium; color: row.sel ? win.ink : win.fg }
        // value, or a slider
        Label {
            id: val
            visible: row.slider < 0 && !row.music
            anchors { right: parent.right; rightMargin: 36 * win.u; verticalCenter: parent.verticalCenter }
            text: win.rowValue(row.modelData.key); font.pixelSize: (compact ? 22 : 26) * win.ts; color: row.sel ? win.ink : win.fgSoft
        }
        Item {
            id: sld
            visible: row.slider >= 0
            anchors { right: parent.right; rightMargin: 36 * win.u; verticalCenter: parent.verticalCenter }
            width: (compact ? 190 : 380) * win.u; height: 30 * win.u
            Rectangle { anchors.verticalCenter: parent.verticalCenter; width: parent.width; height: 8 * win.u; radius: height / 2; color: row.sel ? Theme.alpha(win.ink, 0.28) : win.layer(0.16) }
            Rectangle { anchors.verticalCenter: parent.verticalCenter; width: parent.width * Math.max(0, Math.min(1, row.slider)); height: 8 * win.u; radius: height / 2; color: row.sel ? win.ink : win.accent
                Behavior on width { NumberAnimation { duration: 120 * Theme.motionScale } } }
        }
    }
}
