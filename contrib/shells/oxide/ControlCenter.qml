// Quick settings: Wi-Fi (or Ethernet), Bluetooth, VPN, airplane mode, sound output and microphone, brightness, media,
// recent notifications and power buttons. Keyboard: Tab / arrows move between tiles, Space / Enter press, Escape closes.
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pipewire
import Quickshell.Services.Mpris
import Quickshell.Bluetooth
import Quickshell.Networking
import QtQuick
import Oxide

Pop {
    id: root
    warm: true
    closeOnLeave: true
    // Escape closes the panel and Tab / arrows move between tiles while it has the keyboard
    wantsKeyboard: true
    required property var shell
    contentWidth: Theme.fit(384)
    contentHeight: body.implicitHeight + 24

    // ---- sound: the default output and input, and every device to pick from ----
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property var source: Pipewire.defaultAudioSource
    PwObjectTracker { objects: [root.sink, root.source] }
    readonly property var sinks: Pipewire.nodes.values.filter(n => n.isSink && !n.isStream && !!n.audio)
    readonly property var sources: Pipewire.nodes.values.filter(n => !n.isSink && !n.isStream && !!n.audio)
    function nodeName(n) { return n ? (n.description || n.nickname || n.name || "Unknown device") : ""; }

    // ---- network (shared with the bar through Sys) ----
    readonly property var adapter: Bluetooth.defaultAdapter
    readonly property var wifi: Sys.wifi
    readonly property var wifiNet: Sys.wifiNet
    readonly property bool wifiConnecting: !!wifi && wifi.networks.values.some(n => n.state === ConnectionState.Connecting)
    // networks that failed to join, by name: "Failed — wrong password?" until the next try
    property var wifiFailed: ({})
    function markFailed(name, text) { const m = Object.assign({}, wifiFailed); m[name] = text; wifiFailed = m; }
    function clearFailed(name) { const m = Object.assign({}, wifiFailed); delete m[name]; wifiFailed = m; }
    function secured(n) { return n.security !== WifiSecurityType.Open && n.security !== WifiSecurityType.Owe; }
    function signalIcon(s) { return s >= 0.75 ? "wifi-strength-4" : s >= 0.5 ? "wifi-strength-3" : s >= 0.25 ? "wifi-strength-2" : "wifi-strength-1"; }
    function openSettings(args) { Quickshell.execDetached(["oxide-settings"].concat(args)); root.dismissed(); }

    // ---- VPN (NetworkManager VPN and WireGuard profiles) ----
    property var vpns: []
    Process {
        id: vpnList
        command: ["nmcli", "-t", "-f", "NAME,UUID,TYPE,STATE", "connection", "show"]
        stdout: StdioCollector { onStreamFinished: root.vpns = root.parseVpns(text) }
    }
    Timer { id: vpnRefresh; interval: 2500; onTriggered: vpnList.running = true }
    // one line of `nmcli -t`: fields split on ':', with '\:' and '\\' escaped
    function terse(line) {
        const out = [""];
        for (let i = 0; i < line.length; i++) {
            const c = line[i];
            if (c === "\\" && i + 1 < line.length) out[out.length - 1] += line[++i];
            else if (c === ":") out.push("");
            else out[out.length - 1] += c;
        }
        return out;
    }
    function parseVpns(text) {
        return text.split("\n").map(l => root.terse(l)).filter(f => f.length >= 4 && (f[2] === "vpn" || f[2] === "wireguard"))
            .map(f => ({ "name": f[0], "uuid": f[1], "active": f[3] === "activated", "activating": f[3] === "activating" }));
    }
    function vpnSwitch(v, on) { Quickshell.execDetached(["nmcli", "connection", on ? "up" : "down", "uuid", v.uuid]); vpnRefresh.restart(); }
    readonly property bool vpnOn: vpns.some(v => v.active)

    // ---- airplane mode: every radio off ----
    readonly property bool airplane: Sys.networkUp && !Networking.wifiEnabled && !(adapter && adapter.enabled)
    function setAirplane(on) {
        Quickshell.execDetached(["sh", "-c", on ? "nmcli radio all off; bluetoothctl power off"
                                                : "rfkill unblock all; nmcli radio all on; bluetoothctl power on"]);
    }

    readonly property var player: Mpris.players && Mpris.players.values.length > 0 ? Mpris.players.values[0] : null
    // brightness: unknown until brightnessctl answered (no fake 50 % on a PC without a backlight)
    property real brightness: -1
    property bool brightChecked: false
    property string confirm: ""
    // which tile is opened up into a list: "" | "wifi" | "bt" | "vpn" | "audio" | "mic"
    property string expand: ""
    onExpandChanged: if (adapter) adapter.discovering = (expand === "bt" && shown)

    onShownChanged: {
        confirm = "";
        if (!shown) expand = "";
        if (shown) {
            getBright.running = true;
            if (Sys.networkUp) vpnList.running = true;
        }
    }
    Process {
        id: getBright
        command: ["brightnessctl", "-m"]
        stdout: SplitParser { onRead: l => { const p = parseInt(l.split(",")[3]); if (!isNaN(p)) root.brightness = p / 100; } }
        onExited: code => { root.brightChecked = true; if (code !== 0) root.brightness = -1; }
    }
    Process { id: setBright }
    Process { id: power }
    function run(cmd) { power.command = cmd; power.running = true; root.dismissed(); }

    Rectangle {
        anchors.fill: parent
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.expressive ? "transparent" : Theme.line

        Column {
            id: body
            x: 12; y: 12
            width: parent.width - 24
            spacing: 10
            // arrows move between everything in here that does not use them itself (sliders do)
            Keys.onPressed: e => {
                const next = e.key === Qt.Key_Right || e.key === Qt.Key_Down;
                if (!next && e.key !== Qt.Key_Left && e.key !== Qt.Key_Up) return;
                const item = body.Window.activeFocusItem;
                if (item) item.nextItemInFocusChain(next).forceActiveFocus(Qt.TabFocusReason);
                e.accepted = true;
            }

            // ---- tiles ----
            Grid {
                width: parent.width
                columns: 2
                spacing: 8
                component Tile: Rectangle {
                    id: tile
                    property string icon: ""
                    property string title: ""
                    property string sub: ""
                    property bool on: false
                    // switchable tiles: a click on the tile opens its list, the switch turns it on or off
                    property bool switchable: false
                    property bool open: false
                    property int order: 0
                    signal clicked()
                    signal toggled()
                    width: (body.width - 8) / 2
                    height: Theme.fit(Theme.expressive ? 72 : 84)
                    // keyboard: Tab / arrows move between tiles, Enter opens (or presses), Space switches
                    activeFocusOnTab: true
                    Keys.onPressed: e => {
                        if (e.key === Qt.Key_Space) { if (tile.switchable) tile.toggled(); else tile.clicked(); e.accepted = true; }
                        else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { tile.clicked(); e.accepted = true; }
                    }
                    FocusRing {}
                    // Expressive: an on tile fills with the container color and turns squarer; pressing squishes it
                    radius: !Theme.expressive ? Theme.rBox : (tm.pressed || dm.pressed) ? 14 : tile.on ? 20 : 32
                    color: Theme.expressive ? (tile.on ? (tm.containsMouse ? Qt.tint(Theme.container, Theme.alpha(Theme.onContainer, 0.08)) : Theme.container)
                                                       : (tm.containsMouse ? Theme.surfaceHighest : Theme.surfaceHigh))
                         : (tm.containsMouse ? Theme.line : Theme.raised)
                    border.color: Theme.expressive ? (open ? Theme.accent : "transparent") : (open ? Theme.alpha(Theme.accent, 0.6) : Theme.alpha(Theme.line, 0.6))
                    border.width: Theme.expressive && open ? 2 : 1
                    Behavior on color { ColorAnimation { duration: Theme.normal } }
                    Behavior on border.color { ColorAnimation { duration: Theme.fast } }
                    Behavior on radius { NumberAnimation { duration: Theme.spatial; easing.type: Easing.OutBack; easing.overshoot: 1.4 } }
                    MouseArea { id: tm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: tile.clicked() }
                    // the round icon is the switch (on = accent); the rest of the tile opens its list
                    Rectangle {
                        id: dot
                        // Expressive: icon on the left, text beside it; otherwise icon on top, text below
                        x: Theme.expressive ? 14 : 12
                        y: Theme.expressive ? (tile.height - height) / 2 : 10
                        width: Theme.expressive ? 36 : 30; height: width
                        radius: Theme.expressive && tile.on ? 12 : width / 2
                        Behavior on radius { NumberAnimation { duration: Theme.spatial; easing.type: Easing.OutBack; easing.overshoot: 1.4 } }
                        color: tile.on ? Theme.accent : (Theme.expressive ? Theme.surfaceHighest : Theme.surface)
                        Behavior on color { ColorAnimation { duration: Theme.normal } }
                        scale: dm.pressed ? 0.92 : 1
                        Behavior on scale { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
                        Icon { anchors.centerIn: parent; name: tile.icon; size: 17; color: tile.on ? Theme.ink : Theme.muted }
                        MouseArea { id: dm; anchors.fill: parent; anchors.margins: -3; cursorShape: Qt.PointingHandCursor; onClicked: tile.switchable ? tile.toggled() : tile.clicked() }
                    }
                    Icon {
                        visible: tile.switchable
                        anchors { right: parent.right; rightMargin: 12; top: Theme.expressive ? undefined : parent.top; topMargin: 14; verticalCenter: Theme.expressive ? parent.verticalCenter : undefined }
                        name: "chevron-down"; size: 16; color: Theme.muted
                        rotation: tile.open ? 180 : 0
                        Behavior on rotation { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
                    }
                    Column {
                        x: Theme.expressive ? dot.x + dot.width + 12 : 14
                        y: Theme.expressive ? (tile.height - height) / 2 : tile.height - height - 10
                        width: parent.width - x - (Theme.expressive && tile.switchable ? 34 : 14)
                        spacing: 0
                        Txt { width: parent.width; elide: Text.ElideRight; text: tile.title; color: Theme.expressive && tile.on ? Theme.onContainer : Theme.text; font { pixelSize: Theme.textBody; weight: Font.DemiBold } }
                        Txt { width: parent.width; elide: Text.ElideRight; text: tile.sub; color: Theme.expressive && tile.on ? Theme.alpha(Theme.onContainer, 0.75) : Theme.muted; font.pixelSize: Theme.textSmall }
                    }
                    Arrive { when: root.shown; order: tile.order }
                    Elastic { radius: tile.radius }
                }

                // Wi-Fi; Ethernet on a PC without Wi-Fi; an explanation when NetworkManager is not there
                Tile {
                    order: 0
                    readonly property bool hasWifi: !!root.wifi
                    icon: !Sys.networkUp ? "wifi-off" : !hasWifi ? "ethernet" : Networking.wifiEnabled ? (root.wifiNet || !Sys.wired ? "wifi" : "ethernet") : "wifi-off"
                    title: !Sys.networkUp ? "Network" : hasWifi ? "Wi-Fi" : "Ethernet"
                    sub: !Sys.networkUp ? "Not available"
                       : Sys.netTrouble === "portal" ? "Sign-in needed"
                       : Sys.netTrouble === "none" ? "No internet"
                       : !hasWifi ? (Sys.wired ? "Connected" : "Cable unplugged")
                       : !Networking.wifiHardwareEnabled ? "Switched off (key or rfkill)"
                       : !Networking.wifiEnabled ? (Sys.wired ? "Off · Wired" : "Off")
                       : root.wifiNet ? root.wifiNet.name
                       : root.wifiConnecting ? "Connecting…"
                       : Sys.wired ? "Wired" : "Not connected"
                    on: Sys.networkUp && (hasWifi ? Networking.wifiEnabled : !!Sys.wired)
                    switchable: Sys.networkUp && hasWifi
                    open: root.expand === "wifi"
                    // without NetworkManager the settings page shows the command that starts it
                    onClicked: {
                        if (!Sys.networkUp) root.openSettings(["wifi"]);
                        else if (hasWifi) root.expand = root.expand === "wifi" ? "" : "wifi";
                    }
                    onToggled: Networking.wifiEnabled = !Networking.wifiEnabled
                }
                Tile {
                    order: 1
                    visible: !!root.adapter
                    icon: root.adapter && root.adapter.enabled ? "bluetooth" : "bluetooth-off"
                    title: "Bluetooth"
                    sub: !root.adapter || !root.adapter.enabled ? "Off" : (root.adapter.devices.values.filter(d => d.connected).length + " connected")
                    on: !!root.adapter && root.adapter.enabled
                    switchable: true
                    open: root.expand === "bt"
                    onClicked: root.expand = root.expand === "bt" ? "" : "bt"
                    onToggled: if (root.adapter) root.adapter.enabled = !root.adapter.enabled
                }
                Tile {
                    order: 2
                    visible: root.vpns.length > 0
                    icon: "shield-check-outline"
                    title: "VPN"
                    sub: root.vpns.some(v => v.activating) ? "Connecting…" : root.vpnOn ? root.vpns.filter(v => v.active).map(v => v.name).join(", ") : "Off"
                    on: root.vpnOn
                    switchable: true
                    open: root.expand === "vpn"
                    onClicked: root.expand = root.expand === "vpn" ? "" : "vpn"
                    // one VPN: the switch turns it on or off; more: pick one from the list
                    onToggled: {
                        if (root.vpns.length === 1) root.vpnSwitch(root.vpns[0], !root.vpns[0].active);
                        else root.expand = "vpn";
                    }
                }
                Tile {
                    order: 2
                    visible: Sys.networkUp || !!root.adapter
                    icon: "airplane"
                    title: "Airplane mode"
                    sub: root.airplane ? "All radios off" : "Off"
                    on: root.airplane
                    onClicked: root.setAirplane(!root.airplane)
                }
                Tile {
                    order: 2
                    icon: root.shell.dnd ? "bell-off-outline" : "bell-outline"
                    title: "Do not disturb"
                    sub: root.shell.dnd ? "On" : "Off"
                    on: root.shell.dnd
                    onClicked: root.shell.dnd = !root.shell.dnd
                }
                Tile {
                    order: 3
                    icon: "monitor-screenshot"
                    title: "Screenshot"
                    sub: "Picture or video"
                    onClicked: root.shell.toggleScreenshot()
                }
                Tile {
                    order: 3
                    icon: "cog-outline"
                    title: "Settings"
                    sub: "Oxide"
                    onClicked: { Quickshell.execDetached(["oxide-settings"]); root.dismissed(); }
                }
            }

            // ---- performance: eco / normal / performance ----
            Rectangle {
                id: perf
                width: parent.width
                height: Theme.fit(64)
                radius: Theme.rBox
                color: Theme.alpha(Theme.text, 0.05)
                readonly property var items: [
                    { id: "eco", icon: "leaf", label: "Eco", hint: "Longest battery" },
                    { id: "normal", icon: "speedometer", label: "Normal", hint: "Balanced" },
                    { id: "performance", icon: "rocket-launch-outline", label: "Performance", hint: "Full speed" }
                ]
                readonly property int cur: Math.max(0, items.findIndex(i => i.id === OxideState.profileChoice))
                readonly property real cellW: (width - 8) / 3
                // auto-eco on a low battery: the picked one stays marked, the one in force gets a dot
                readonly property bool forced: OxideState.profile !== OxideState.profileChoice
                Rectangle {
                    y: 4; height: parent.height - 8; width: perf.cellW; radius: Theme.rBox - 2
                    x: 4 + perf.cur * perf.cellW
                    color: Theme.expressive ? Theme.container : Theme.accent
                    Behavior on x { NumberAnimation { duration: 240 * Theme.motionScale; easing.type: Easing.OutBack; easing.overshoot: 0.8 } }
                }
                Row {
                    x: 4; y: 4
                    Repeater {
                        model: perf.items
                        delegate: Item {
                            required property var modelData
                            required property int index
                            width: perf.cellW; height: perf.height - 8
                            readonly property real radius: Theme.rBox - 2
                            readonly property bool sel: index === perf.cur
                            Column {
                                anchors.centerIn: parent
                                spacing: 1
                                Row {
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    spacing: 6
                                    Icon { name: modelData.icon; size: 16; color: sel ? (Theme.expressive ? Theme.onContainer : Theme.ink) : Theme.muted; anchors.verticalCenter: parent.verticalCenter }
                                    Txt { text: modelData.label; color: sel ? (Theme.expressive ? Theme.onContainer : Theme.ink) : Theme.text; font.pixelSize: Theme.textLabel; font.weight: Font.DemiBold; anchors.verticalCenter: parent.verticalCenter }
                                }
                                Txt {
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    text: sel && perf.forced ? "Eco: battery low" : modelData.hint
                                    color: sel ? Theme.alpha(Theme.expressive ? Theme.onContainer : Theme.ink, 0.75) : Theme.muted
                                    font.pixelSize: Theme.textSmall
                                }
                            }
                            PressArea {
                                onActivated: OxideState.dispatch({ "type": "set_profile", "arg": modelData.id })
                            }
                        }
                    }
                }
            }

            // ---- the opened tile: networks or devices to connect to ----
            Rectangle {
                id: listBox
                // folds open and shut like a drawer
                visible: height > 0.5
                opacity: root.expand !== "" ? 1 : 0
                width: parent.width
                height: root.expand !== "" ? Math.min(6, Math.max(netList.count, 1)) * Theme.fit(40) + 12 : 0
                Behavior on height { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }
                Behavior on opacity { NumberAnimation { duration: 180 } }
                radius: Theme.rBox
                color: Theme.alpha(Theme.text, 0.05)
                clip: true

                ListView {
                    id: netList
                    x: 6; y: 6
                    width: parent.width - 12
                    height: parent.height - 12
                    clip: true
                    // Wi-Fi: the connected network first, then by signal strength
                    model: root.expand === "wifi" ? (root.wifi && Networking.wifiEnabled
                                ? root.wifi.networks.values.slice().sort((a, b) => (b.connected - a.connected) || (b.signalStrength - a.signalStrength)) : [])
                         : root.expand === "bt" ? (root.adapter && root.adapter.enabled ? root.adapter.devices.values : [])
                         : root.expand === "vpn" ? root.vpns
                         : root.expand === "audio" ? root.sinks
                         : root.expand === "mic" ? root.sources : []
                    delegate: Rectangle {
                        id: nrow
                        required property var modelData
                        readonly property string kind: root.expand
                        readonly property bool isWifi: kind === "wifi"
                        readonly property bool locked: isWifi && root.secured(modelData)
                        readonly property bool current: kind === "audio" ? !!root.sink && modelData.id === root.sink.id
                                                      : kind === "mic" ? !!root.source && modelData.id === root.source.id
                                                      : kind === "vpn" ? modelData.active
                                                      : !!modelData.connected
                        readonly property string failure: isWifi ? (root.wifiFailed[modelData.name] || "") : ""
                        readonly property string status: {
                            if (isWifi) {
                                if (modelData.state === ConnectionState.Connecting) return "Connecting…";
                                if (modelData.state === ConnectionState.Disconnecting) return "Disconnecting…";
                                if (current) return "Connected";
                                if (failure !== "") return failure;
                                return Math.round(modelData.signalStrength * 100) + "%";
                            }
                            if (kind === "vpn") return modelData.activating ? "Connecting…" : current ? "On" : "";
                            if (kind === "audio" || kind === "mic") return current ? "In use" : "";
                            return current ? "Connected" : "";
                        }
                        width: netList.width
                        height: Theme.fit(40)
                        radius: Theme.rControl
                        color: nm.containsMouse ? Theme.raised : Theme.clear(Theme.raised)
                        Behavior on color { ColorAnimation { duration: Theme.fast } }
                        // keyboard: Tab reaches each row, Space / Enter picks it
                        activeFocusOnTab: true
                        Keys.onPressed: e => {
                            if (e.key === Qt.Key_Space || e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { nrow.activate(); e.accepted = true; }
                        }
                        FocusRing {}
                        // a join that fails (wrong password, out of range) shows on the row
                        Connections {
                            target: nrow.isWifi ? nrow.modelData : null
                            ignoreUnknownSignals: true
                            function onConnectionFailed(reason) {
                                root.markFailed(nrow.modelData.name, reason === ConnectionFailReason.NoSecrets ? "Failed — wrong password?" : "Could not connect");
                            }
                        }
                        function activate() {
                            const n = nrow.modelData;
                            if (nrow.isWifi) {
                                if (n.connected) { n.disconnect(); return; }
                                // a secured network without a saved password (or whose password failed): the settings app asks for it
                                if (nrow.locked && (!n.known || nrow.failure !== "")) { root.openSettings(["wifi", "--ssid", n.name]); return; }
                                root.clearFailed(n.name);
                                n.connect();
                            } else if (nrow.kind === "bt") {
                                try {
                                    if (nrow.current) n.disconnect();
                                    else n.connect();
                                } catch (e) {
                                    root.openSettings(["bluetooth"]);
                                }
                            } else if (nrow.kind === "audio") {
                                Pipewire.preferredDefaultAudioSink = n;
                            } else if (nrow.kind === "mic") {
                                Pipewire.preferredDefaultAudioSource = n;
                            } else if (nrow.kind === "vpn") {
                                root.vpnSwitch(n, !n.active);
                            }
                        }
                        Icon {
                            x: 10; anchors.verticalCenter: parent.verticalCenter
                            size: 18
                            name: nrow.isWifi ? root.signalIcon(nrow.modelData.signalStrength)
                                : nrow.kind === "bt" ? (nrow.current ? "bluetooth-connect" : "bluetooth")
                                : nrow.kind === "vpn" ? "shield-check-outline"
                                : nrow.kind === "mic" ? "microphone" : "volume-high"
                            color: nrow.current ? Theme.accent : Theme.muted
                        }
                        Txt {
                            x: 38; anchors.verticalCenter: parent.verticalCenter
                            width: parent.width - 38 - stat.width - 16
                            elide: Text.ElideRight
                            text: nrow.kind === "audio" || nrow.kind === "mic" ? root.nodeName(nrow.modelData)
                                : (nrow.modelData.name || nrow.modelData.address || "Unknown")
                            color: Theme.text
                            font.pixelSize: Theme.textLabel
                        }
                        Row {
                            id: stat
                            anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter }
                            spacing: 6
                            Txt {
                                anchors.verticalCenter: parent.verticalCenter
                                text: nrow.status
                                color: nrow.failure !== "" && !nrow.current ? Theme.bad : nrow.current ? Theme.accent : Theme.muted
                                font.pixelSize: Theme.textSmall
                            }
                            // secured network
                            Icon { visible: nrow.locked; anchors.verticalCenter: parent.verticalCenter; name: "lock-small"; size: 13; color: Theme.muted }
                        }
                        MouseArea {
                            id: nm
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: nrow.activate()
                        }
                    }
                }
                Txt {
                    visible: netList.count === 0
                    x: 14; anchors.verticalCenter: parent.verticalCenter
                    text: root.expand === "wifi" ? (Networking.wifiEnabled ? "No networks found." : "Turn Wi-Fi on to see networks.")
                        : root.expand === "vpn" ? "No VPN profiles."
                        : root.expand === "audio" ? "No sound outputs."
                        : root.expand === "mic" ? "No microphones."
                        : (root.adapter && root.adapter.enabled ? "Searching for devices..." : "Turn Bluetooth on to see devices.")
                    color: Theme.muted
                    font.pixelSize: Theme.textLabel
                }
            }

            // ---- sliders: output volume and microphone (the arrow lists the devices to pick from), brightness ----
            Row {
                visible: !!root.sink
                width: parent.width
                spacing: 6
                PillSlider {
                    Arrive { when: root.shown; order: 4 }
                    width: parent.width - outPick.width - 6
                    tip: "Volume (the icon mutes)"
                    icon: root.sink && root.sink.audio && (root.sink.audio.muted || root.sink.audio.volume <= 0) ? "volume-off" : "volume-high"
                    value: root.sink && root.sink.audio ? root.sink.audio.volume : 0
                    muted: root.sink && root.sink.audio ? root.sink.audio.muted : false
                    onMoved: v => { if (root.sink && root.sink.audio) { root.sink.audio.muted = false; root.sink.audio.volume = v; } }
                    onIconClicked: if (root.sink && root.sink.audio) root.sink.audio.muted = !root.sink.audio.muted
                }
                IconButton {
                    id: outPick
                    anchors.verticalCenter: parent.verticalCenter
                    icon: "chevron-down"
                    tip: "Sound output: " + root.nodeName(root.sink)
                    active: root.expand === "audio"
                    rotation: root.expand === "audio" ? 180 : 0
                    onClicked: root.expand = root.expand === "audio" ? "" : "audio"
                }
            }
            Row {
                visible: !!root.source
                width: parent.width
                spacing: 6
                PillSlider {
                    Arrive { when: root.shown; order: 4 }
                    width: parent.width - inPick.width - 6
                    tip: "Microphone (the icon mutes)"
                    icon: root.source && root.source.audio && root.source.audio.muted ? "microphone-off" : "microphone"
                    value: root.source && root.source.audio ? root.source.audio.volume : 0
                    muted: root.source && root.source.audio ? root.source.audio.muted : false
                    onMoved: v => { if (root.source && root.source.audio) { root.source.audio.muted = false; root.source.audio.volume = v; } }
                    onIconClicked: if (root.source && root.source.audio) root.source.audio.muted = !root.source.audio.muted
                }
                IconButton {
                    id: inPick
                    anchors.verticalCenter: parent.verticalCenter
                    icon: "chevron-down"
                    tip: "Microphone: " + root.nodeName(root.source)
                    active: root.expand === "mic"
                    rotation: root.expand === "mic" ? 180 : 0
                    onClicked: root.expand = root.expand === "mic" ? "" : "mic"
                }
            }
            // no network service: the tile only says "Not available", the reason and the fix are here
            Txt {
                visible: !Sys.networkUp
                width: parent.width
                leftPadding: 4
                wrapMode: Text.Wrap
                text: "Network: NetworkManager is not running (Settings › Wi-Fi shows how to start it)."
                color: Theme.muted
                font.pixelSize: Theme.textSmall
            }
            // connected but no internet: say it, and open the sign-in page of a hotel or train network
            Row {
                visible: Sys.netTrouble !== ""
                width: parent.width
                spacing: 8
                Txt {
                    width: parent.width - portalChip.width - 8
                    leftPadding: 4
                    anchors.verticalCenter: parent.verticalCenter
                    wrapMode: Text.Wrap
                    text: Sys.netTrouble === "portal" ? Sys.networkLabel + " wants you to sign in first." : Sys.networkLabel + " is connected, but there is no internet."
                    color: Theme.muted
                    font.pixelSize: 12
                }
                Chip {
                    id: portalChip
                    anchors.verticalCenter: parent.verticalCenter
                    label: Sys.netTrouble === "portal" ? "Sign in" : "Check again"
                    onClicked: if (Sys.netTrouble === "portal") { Sys.openPortal(); root.dismissed(); } else Sys.recheckNetwork()
                }
            }
            // no sound service: say so instead of a slider that does nothing
            Txt {
                visible: !root.sink
                width: parent.width
                leftPadding: 4
                wrapMode: Text.Wrap
                text: !Pipewire.ready ? "Sound: PipeWire is not running (Settings › Sound shows how to start it)." : "Sound: no output device found."
                color: Theme.muted
                font.pixelSize: Theme.textSmall
            }
            PillSlider {
                visible: root.brightness >= 0
                Arrive { when: root.shown; order: 5 }
                width: parent.width
                icon: "brightness-6"
                tip: "Screen brightness"
                value: Math.max(0, root.brightness)
                onMoved: v => { root.brightness = v; setBright.command = ["brightnessctl", "set", Math.max(1, Math.round(v * 100)) + "%"]; setBright.running = true; }
            }
            Txt {
                visible: root.brightChecked && root.brightness < 0
                width: parent.width
                leftPadding: 4
                wrapMode: Text.Wrap
                text: "Brightness: no built-in screen found (or brightnessctl is not installed)."
                color: Theme.muted
                font.pixelSize: Theme.textSmall
            }

            // ---- media ----
            Rectangle {
                visible: !!root.player
                width: parent.width
                height: visible ? Theme.fit(66) : 0
                radius: Theme.rBox
                color: Theme.alpha(Theme.text, 0.06)
                Rectangle {
                    x: 12; anchors.verticalCenter: parent.verticalCenter
                    width: 42; height: 42; radius: Theme.rControl
                    color: Theme.alpha(Theme.accent, 0.2)
                    Icon { anchors.centerIn: parent; name: "music-note-outline"; size: 22; color: Theme.accent }
                }
                Column {
                    x: 64; anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - 64 - 112
                    Txt { width: parent.width; elide: Text.ElideRight; text: root.player ? root.player.trackTitle : ""; color: Theme.text; font { pixelSize: Theme.textBody; weight: Font.DemiBold } }
                    Txt { width: parent.width; elide: Text.ElideRight; text: root.player ? root.player.trackArtist : ""; color: Theme.muted; font.pixelSize: Theme.textSmall }
                }
                Row {
                    anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    IconButton { icon: "skip-previous"; tip: "Previous"; onClicked: if (root.player) root.player.previous() }
                    IconButton { icon: root.player && root.player.isPlaying ? "pause" : "play"; tip: root.player && root.player.isPlaying ? "Pause" : "Play"; onClicked: if (root.player) root.player.togglePlaying() }
                    IconButton { icon: "skip-next"; tip: "Next"; onClicked: if (root.player) root.player.next() }
                }
            }

            // ---- notifications ----
            Column {
                visible: root.shell.notificationCount > 0
                width: parent.width
                spacing: 6
                Item {
                    width: parent.width; height: Theme.fit(24)
                    Txt { text: "Notifications"; color: Theme.muted; font { pixelSize: Theme.textSmall; weight: Font.DemiBold } anchors.verticalCenter: parent.verticalCenter; x: 4 }
                    Txt {
                        anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                        text: "Clear"
                        color: clearMouse.containsMouse ? Theme.accent : Theme.muted
                        font.pixelSize: Theme.textSmall
                        PressArea { id: clearMouse; anchors.margins: -6; tip: "Remove all notifications"; onActivated: root.shell.clearNotifications() }
                    }
                }
                Repeater {
                    model: root.shell.recentNotifications
                    Rectangle {
                        required property var modelData
                        width: body.width
                        height: nCol.implicitHeight + 18
                        radius: Theme.rBox
                        color: Theme.alpha(Theme.text, 0.06)
                        Column {
                            id: nCol
                            x: 12; y: 9
                            width: parent.width - 24
                            spacing: 2
                            Txt { width: parent.width; elide: Text.ElideRight; text: modelData.summary; color: Theme.text; font { pixelSize: Theme.textLabel; weight: Font.DemiBold } }
                            Txt { visible: modelData.body !== ""; width: parent.width; elide: Text.ElideRight; maximumLineCount: 2; wrapMode: Text.Wrap; text: modelData.body; color: Theme.muted; font.pixelSize: Theme.textSmall }
                        }
                    }
                }
            }

            // ---- power ----
            Row {
                width: parent.width
                spacing: 8
                component PowerBtn: Rectangle {
                    id: pb
                    property string icon: ""
                    property string label: ""
                    property var cmd: []
                    property bool armed: root.confirm === label
                    property int order: 6
                    width: (body.width - 24) / 4
                    height: Theme.fit(52)
                    radius: Theme.expressive ? (pm.pressed ? 12 : height / 2) : Theme.rBox
                    color: armed ? Theme.bad : Theme.expressive ? (pm.containsMouse ? Theme.surfaceHighest : Theme.surfaceHigh)
                                                            : (pm.containsMouse ? Theme.raised : Theme.alpha(Theme.text, 0.06))
                    Behavior on color { ColorAnimation { duration: Theme.fast } }
                    Behavior on radius { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutBack; easing.overshoot: 1.6 } }
                    Column {
                        anchors.centerIn: parent
                        spacing: 2
                        Icon { anchors.horizontalCenter: parent.horizontalCenter; name: pb.icon; size: 19; color: pb.armed ? Theme.ink : Theme.text }
                        Txt { anchors.horizontalCenter: parent.horizontalCenter; text: pb.armed ? "Sure?" : pb.label; color: pb.armed ? Theme.ink : Theme.muted; font.pixelSize: Theme.textSmall }
                    }
                    Timer { id: disarm; interval: 3000; onTriggered: if (root.confirm === pb.label) root.confirm = "" }
                    PressArea {
                        id: pm
                        onActivated: {
                            if (pb.label === "Lock" || pb.armed) root.run(pb.cmd);
                            else { root.confirm = pb.label; disarm.restart(); }
                        }
                    }
                    Arrive { when: root.shown; order: pb.order }
                    Elastic { radius: pb.radius }
                }
                PowerBtn { order: 6; icon: "lock-outline"; label: "Lock"; cmd: ["sh", "-c", "command -v hyprlock >/dev/null && hyprlock || loginctl lock-session"] }
                PowerBtn { order: 7; icon: "logout"; label: "Log out"; cmd: ["oxide-ctl", "quit"] }
                PowerBtn { order: 8; icon: "restart"; label: "Restart"; cmd: ["systemctl", "reboot"] }
                PowerBtn { order: 9; icon: "power"; label: "Shut down"; cmd: ["systemctl", "poweroff"] }
            }
        }
    }
}
