// YouTube Music for the console: the page (ConsoleMusic.qml) and the quick menu's card use it. ytmusic.py talks to YouTube Music
// with your Google login (or the one of ytmusic-tui) and plays through mpv. It starts when it is first asked for something and stays, so the music
// goes on while the console is closed and a game runs.
pragma Singleton
import Quickshell
import Quickshell.Io
import Quickshell.Services.Mpris
import QtQuick

Singleton {
    id: root
    property bool wanted: false
    property var lists: ({})         // key -> { title, items }; keys: home, library, liked, search, open
    property var errors: ({})        // key -> what went wrong
    property var pending: ({})       // key -> true while it is being fetched
    property var player: ({ active: false, song: null, pos: 0, dur: 0, paused: false, loading: false, index: -1, count: 0 })
    readonly property var song: player.song
    readonly property bool playing: player.active && !player.paused
    property var queue: []           // sent before the helper runs
    // what played last (also before a restart of the PC): ytmusic.py writes it, and it is read here without the helper
    property var saved: ({})
    readonly property var resumeSong: !player.active && !other && saved && saved.queue && saved.index >= 0 && saved.index < saved.queue.length ? saved.queue[saved.index] : null
    readonly property bool shuffleOn: player.active ? !!player.shuffle : !!(saved && saved.shuffle)
    function setShuffle(on) { send({ cmd: "shuffle", on: on }); if (!player.active) saved = Object.assign({}, saved, { shuffle: on }); }
    function resume() { if (resumeSong) { put("errors", "player", undefined); send({ cmd: "resume" }); } }
    FileView {
        path: (Quickshell.env("XDG_STATE_HOME") || (Quickshell.env("HOME") + "/.local/state")) + "/oxide/music.json"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: { try { root.saved = JSON.parse(text()); } catch (e) { root.saved = ({}); } }
    }
    property string account: "out"   // in, out (signed in to Google or not), waiting (the sign-in window is open), failed
    property string accountText: ""
    readonly property bool needsLogin: account === "out" || account === "failed"
    function login() { if (account !== "waiting") { account = "waiting"; accountText = "Opening the browser…"; send({ cmd: "login" }); } }
    function logout() { send({ cmd: "logout" }); }

    // ytmusic-tui itself, or whatever else plays: the card shows it while our own player is silent
    readonly property var other: Mpris.players.values.find(p => ((p.dbusName || "") + (p.identity || "")).toLowerCase().indexOf("ytmusic") >= 0) || null

    function send(m) {
        if (proc.running) proc.write(JSON.stringify(m) + "\n");
        else { queue.push(m); wanted = true; }
    }
    function put(prop, key, v) { const o = Object.assign({}, root[prop]); if (v === undefined) delete o[key]; else o[key] = v; root[prop] = o; }
    function load(key, m) { put("errors", key, undefined); put("pending", key, true); send(Object.assign({ cmd: key }, m || {})); }
    // a list that is there already is shown at once
    function need(key) { if (!lists[key] && !pending[key]) load(key); }
    function open(item) { put("lists", "open", undefined); load("open", { id: item.id, title: item.title }); }
    function search(q) { put("lists", "search", undefined); load("search", { q: q }); }
    function play(items, index, at) {
        for (const p of Mpris.players.values) if (p.isPlaying && p.canPause && (p.identity || "").toLowerCase() !== "mpv") p.pause();
        put("errors", "player", undefined);
        send({ cmd: "play", items: items, index: index, at: at || 0 });
    }
    function toggle() { if (player.active) send({ cmd: "toggle" }); else if (other) other.togglePlaying(); else if (resumeSong) resume(); }
    function next() { if (player.active) send({ cmd: "next" }); else if (other && other.canGoNext) other.next(); }
    function prev() { if (player.active) send({ cmd: "prev" }); else if (other && other.canGoPrevious) other.previous(); }

    function command(m) {
        switch (m.do) {
        case "play": if (m.items && m.items.length > 0) play(m.items, m.index || 0, m.at || 0); break;
        case "seek": if (player.active) send({ cmd: "seek", to: m.to }); break;
        case "jump": if (player.active) send({ cmd: "jump", index: m.index }); break;
        case "shuffle": setShuffle(!!m.on); break;
        case "pause": toggle(); break;
        case "next": next(); break;
        case "previous": prev(); break;
        case "stop": if (player.active) send({ cmd: "stop" }); else if (other && other.canPause) other.pause(); break;
        case "resume": if (player.active) { if (player.paused) toggle(); } else resume(); break;
        case "login": login(); break;
        }
    }

    // one look at both players for the quick menu's card
    readonly property bool cardActive: player.active || !!other || !!resumeSong
    readonly property bool cardPlaying: player.active ? !player.paused : !!other && other.isPlaying
    readonly property string cardTitle: song ? song.title : other ? (other.trackTitle || "Nothing playing") : resumeSong ? resumeSong.title : "Music"
    readonly property string cardSub: song ? song.sub : other ? (other.trackArtist || "") : resumeSong ? "Press A to continue" : "Press A to choose something"
    readonly property string cardArt: song ? song.art : other ? (other.trackArtUrl || "") : resumeSong ? (resumeSong.art || "") : ""
    readonly property real cardAt: player.active ? (player.dur > 0 ? player.pos / player.dur : 0) : resumeSong ? (saved.dur > 0 ? saved.pos / saved.dur : 0) : other && other.length > 0 ? other.position / other.length : 0
    Timer { running: !root.player.active && !!root.other && root.other.isPlaying; interval: 1000; repeat: true; onTriggered: root.other.positionChanged() }

    Process {
        id: proc
        running: root.wanted
        command: ["python3", "-I", Quickshell.shellPath("ytmusic.py")]
        stdinEnabled: true
        onStarted: { const q = root.queue; root.queue = []; for (const m of q) proc.write(JSON.stringify(m) + "\n"); }
        stdout: SplitParser {
            onRead: line => {
                let m; try { m = JSON.parse(line); } catch (e) { return; }
                if (m.ev === "state") root.player = m;
                else if (m.ev === "list") { root.put("pending", m.key, undefined); root.put("lists", m.key, { title: m.title, items: m.items }); }
                else if (m.ev === "login") {
                    root.account = m.state; root.accountText = m.text || "";
                    // signed in or out: what was loaded is not right any more
                    if (m.state === "in" || m.state === "out") { for (const k of ["library", "liked", "home"]) { root.put("lists", k, undefined); root.put("errors", k, undefined); } }
                    if (m.state === "in" && root.wanted) { root.load("home"); }
                }
                else if (m.ev === "error") {
                    if (m.login) root.account = "out"; root.put("pending", m.key, undefined); root.put("errors", m.key, m.text); }
            }
        }
        onExited: {
            root.wanted = false;
            const lost = Object.keys(root.pending);
            root.pending = ({});
            for (const k of lost) root.put("errors", k, "The music helper stopped. Is python3 installed?");
            root.player = { active: false, song: null, pos: 0, dur: 0, paused: false, loading: false, index: -1, count: 0 };
        }
    }
}
