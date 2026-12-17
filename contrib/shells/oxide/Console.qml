// The Oxide console: a full-screen interface made for a controller. Opened with the Guide (Xbox / PlayStation) button.
// The compositor turns the controller into keys while this is open: arrows (D-pad or left stick), Return (A), Escape (B),
// Page Up / Page Down (LB / RB: the tabs), F10 (Start: System). It also works over a game: the game keeps running behind it.
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import Oxide

PanelWindow {
    id: win
    property bool shown: false
    signal dismissed()

    screen: OxideState.activeScreen || Quickshell.screens[0]
    color: "transparent"
    anchors { top: true; bottom: true; left: true; right: true }
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "oxide-console"
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

    // 0 -> 1 while it opens, back while it closes
    property real t: shown ? 1 : 0
    Behavior on t { NumberAnimation { duration: win.shown ? 260 * Theme.motionScale : 140 * Theme.motionScale; easing.type: Easing.OutCubic } }
    visible: shown || t > 0.01

    // ------------------------------------------------------------------ what is on the tabs
    property int tab: 0
    readonly property var tabs: [
        { name: "Games", icon: "play" },
        { name: "Apps", icon: "apps" },
        { name: "Running", icon: "view-grid-outline" },
        { name: "System", icon: "cog-outline" }
    ]

    property var games: []
    Process {
        id: scan
        command: ["sh", Quickshell.shellPath("steam-games.sh")]
        running: win.shown
        stdout: StdioCollector {
            onStreamFinished: {
                const out = [];
                for (const l of text.split("\n")) {
                    const p = l.split("|");
                    if (p.length >= 2 && p[0]) out.push({ title: p[1], sub: "Steam", art: p[2] || "", id: p[0] });
                }
                out.sort((a, b) => a.title.localeCompare(b.title));
                win.games = out;
                if (out.length === 0 && win.tab === 0) win.tab = 1;
            }
        }
    }

    readonly property var apps: DesktopEntries.applications.values.filter(a => !a.noDisplay)
        .map(a => ({ title: a.name, sub: a.genericName || "", icon: a.icon, entry: a }))
        .sort((a, b) => a.title.localeCompare(b.title))

    readonly property var running: OxideState.windows.filter(w => w.workspace < 100 && w.app_id !== "")
        .map(w => ({ title: w.title || w.app_id, sub: w.app_id + " · workspace " + w.workspace, ws: w.workspace, focused: w.focused }))

    function pct(v) { return Math.round(v * 100) + "%"; }
    readonly property var system: [
        { title: "Volume up", sub: pct(Sys.volume), icon: "volume-high", run: () => Sys.setVolume(Sys.volume + 0.05), stay: true },
        { title: "Volume down", sub: pct(Sys.volume), icon: "volume-high", run: () => Sys.setVolume(Sys.volume - 0.05), stay: true },
        { title: Sys.muted ? "Unmute" : "Mute", sub: "", icon: "volume-off", run: () => Sys.toggleMute(), stay: true },
        { title: "Brighter", sub: "screen", icon: "brightness-6", run: () => Quickshell.execDetached(["brightnessctl", "set", "5%+"]), stay: true },
        { title: "Dimmer", sub: "screen", icon: "brightness-6", run: () => Quickshell.execDetached(["brightnessctl", "set", "5%-"]), stay: true },
        { title: "Wi-Fi", sub: "network settings", icon: "wifi", run: () => Quickshell.execDetached(["oxide-settings", "wifi"]) },
        { title: "Bluetooth", sub: "pair a controller", icon: "bluetooth", run: () => Quickshell.execDetached(["oxide-settings", "bluetooth"]) },
        { title: "Settings", sub: "Oxide", icon: "cog-outline", run: () => Quickshell.execDetached(["oxide-settings"]) },
        { title: "Lock", sub: "", icon: "lock-outline", run: () => Quickshell.execDetached(["oxide-ctl", "lock"]) },
        { title: "Sleep", sub: "", icon: "power-sleep", run: () => Quickshell.execDetached(["systemctl", "suspend"]) },
        { title: "Restart", sub: "", icon: "restart", run: () => Quickshell.execDetached(["systemctl", "reboot"]) },
        { title: "Shut down", sub: "", icon: "power", run: () => Quickshell.execDetached(["systemctl", "poweroff"]) },
        { title: "Log out", sub: "", icon: "logout", run: () => Quickshell.execDetached(["oxide-ctl", "quit"]) }
    ]

    readonly property var items: tab === 0 ? games : tab === 1 ? apps : tab === 2 ? running : system
    readonly property bool tall: tab === 0

    function open() {
        const it = items[list.currentIndex];
        if (!it) return;
        if (tab === 0) { Quickshell.execDetached(["steam", "steam://rungameid/" + it.id]); win.dismissed(); }
        else if (tab === 1) { it.entry.execute(); win.dismissed(); }
        else if (tab === 2) { OxideState.workspace(it.ws); win.dismissed(); }
        else { it.run(); if (!it.stay) win.dismissed(); }
    }
    function goTab(n) { tab = (n + tabs.length) % tabs.length; list.currentIndex = 0; }
    onShownChanged: if (shown) { tab = 0; list.currentIndex = 0; keys.forceActiveFocus(); }

    // ------------------------------------------------------------------ look
    Rectangle {
        anchors.fill: parent
        opacity: win.t
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.rgba(Theme.bg.r, Theme.bg.g, Theme.bg.b, 0.94) }
            GradientStop { position: 1; color: Qt.rgba(Theme.surface.r, Theme.surface.g, Theme.surface.b, 0.97) }
        }
    }
    Item {
        id: keys
        anchors.fill: parent
        focus: true
        opacity: win.t
        transform: Translate { y: (1 - win.t) * 24 }

        Keys.onPressed: event => {
            event.accepted = true;
            switch (event.key) {
            case Qt.Key_Left: list.decrementCurrentIndex(); break;
            case Qt.Key_Right: list.incrementCurrentIndex(); break;
            case Qt.Key_Up: win.goTab(win.tab - 1); break;
            case Qt.Key_Down: win.goTab(win.tab + 1); break;
            case Qt.Key_PageUp: win.goTab(win.tab - 1); break;
            case Qt.Key_PageDown: win.goTab(win.tab + 1); break;
            case Qt.Key_Return: case Qt.Key_Enter: win.open(); break;
            case Qt.Key_F10: win.goTab(3); break;
            case Qt.Key_Escape: win.dismissed(); break;
            default: event.accepted = false;
            }
        }

        // ---- top: tabs, clock, status
        Row {
            id: tabRow
            x: 72; y: 56
            spacing: 14
            Repeater {
                model: win.tabs
                delegate: Rectangle {
                    required property var modelData
                    required property int index
                    readonly property bool on: index === win.tab
                    height: 52; width: lbl.implicitWidth + 64
                    radius: Theme.expressive ? 26 : Theme.rControl
                    color: on ? Theme.accent : Theme.raised
                    Behavior on color { ColorAnimation { duration: Theme.fast } }
                    scale: on ? 1.06 : 1
                    Behavior on scale { NumberAnimation { duration: 180 * Theme.motionScale; easing.type: Easing.OutBack } }
                    Row {
                        anchors.centerIn: parent
                        spacing: 10
                        Icon { anchors.verticalCenter: parent.verticalCenter; name: modelData.icon; size: 22; color: parent.parent.on ? Theme.ink : Theme.muted }
                        Txt { id: lbl; anchors.verticalCenter: parent.verticalCenter; text: modelData.name; font.pixelSize: 20; font.weight: Font.Medium; color: parent.parent.on ? Theme.ink : Theme.muted }
                    }
                }
            }
        }
        Row {
            anchors { right: parent.right; rightMargin: 72 }
            y: 56; height: 52
            spacing: 18
            Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.wifiIcon; size: 24; color: Theme.muted }
            Icon { anchors.verticalCenter: parent.verticalCenter; name: Sys.volumeIcon; size: 24; color: Theme.muted }
            Txt { visible: Sys.hasBattery; anchors.verticalCenter: parent.verticalCenter; text: Sys.batteryPct + "%"; color: Theme.muted; font.pixelSize: 20 }
            Txt {
                id: clock
                anchors.verticalCenter: parent.verticalCenter
                font { pixelSize: 30; weight: Font.Medium }
                text: Qt.formatTime(new Date(), "HH:mm")
                Timer { running: win.shown; repeat: true; interval: 15000; triggeredOnStart: true; onTriggered: clock.text = Qt.formatTime(new Date(), "HH:mm") }
            }
        }

        // ---- the carousel
        ListView {
            id: list
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; verticalCenterOffset: 10 }
            height: win.tall ? 460 : 300
            Behavior on height { NumberAnimation { duration: 220 * Theme.motionScale; easing.type: Easing.OutCubic } }
            orientation: ListView.Horizontal
            spacing: 28
            model: win.items
            currentIndex: 0
            clip: false
            highlightRangeMode: ListView.StrictlyEnforceRange
            preferredHighlightBegin: width / 2 - cardW / 2
            preferredHighlightEnd: width / 2 + cardW / 2
            highlightMoveDuration: 260 * Theme.motionScale
            readonly property real cardW: win.tall ? 300 : 240
            leftMargin: 0
            rightMargin: 0

            delegate: Item {
                id: card
                required property var modelData
                required property int index
                readonly property bool cur: ListView.isCurrentItem
                width: list.cardW; height: list.height
                // the selected card grows a little and lifts
                Rectangle {
                    id: face
                    width: parent.width; height: parent.height - 40
                    anchors.verticalCenter: parent.verticalCenter
                    radius: Theme.expressive ? 30 : Theme.rBox
                    color: Theme.raised
                    clip: true
                    scale: card.cur ? 1.08 : 0.94
                    opacity: card.cur ? 1 : 0.72
                    Behavior on scale { NumberAnimation { duration: 220 * Theme.motionScale; easing.type: Easing.OutBack; easing.overshoot: 1.3 } }
                    Behavior on opacity { NumberAnimation { duration: 160 * Theme.motionScale } }
                    border.width: card.cur ? 3 : 0
                    border.color: Theme.accentSoft

                    // a game: its cover (or a coloured tile with the first letter)
                    Image {
                        id: art
                        anchors.fill: parent
                        visible: win.tab === 0 && card.modelData.art !== ""
                        source: visible ? "file://" + card.modelData.art : ""
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        sourceSize.width: 600
                    }
                    Rectangle {
                        anchors.fill: parent
                        visible: win.tab === 0 && !art.visible || art.status !== Image.Ready && win.tab === 0
                        gradient: Gradient {
                            GradientStop { position: 0; color: Theme.container }
                            GradientStop { position: 1; color: Theme.surface }
                        }
                        Txt { anchors.centerIn: parent; text: (card.modelData.title || "?").charAt(0).toUpperCase(); font.pixelSize: 110; font.weight: Font.Bold; color: Theme.accentSoft }
                    }
                    // an app or a system entry: its icon (the first letter shows when the app has none)
                    Txt {
                        visible: win.tab === 1
                        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 40 }
                        text: (card.modelData.title || "?").charAt(0).toUpperCase()
                        font.pixelSize: 96; font.weight: Font.Bold
                        color: Theme.container
                    }
                    Image {
                        visible: win.tab === 1
                        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 48 }
                        width: 112; height: 112
                        source: visible ? Quickshell.iconPath(card.modelData.icon || "application-x-executable", true) : ""
                        sourceSize: Qt.size(224, 224)
                        smooth: true
                    }
                    Icon {
                        visible: win.tab === 3
                        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 56 }
                        name: card.modelData.icon || ""
                        size: 96
                        color: card.cur ? Theme.accentSoft : Theme.muted
                    }
                    Icon {
                        visible: win.tab === 2
                        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 56 }
                        name: card.modelData.focused ? "play" : "view-grid-outline"
                        size: 96
                        color: card.modelData.focused ? Theme.good : Theme.muted
                    }
                    // the name (not over a cover)
                    Txt {
                        visible: win.tab !== 0
                        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 22 }
                        text: card.modelData.title
                        font { pixelSize: 24; weight: Font.Medium }
                        elide: Text.ElideRight
                        horizontalAlignment: Text.AlignHCenter
                    }
                }
            }
        }

        // ---- under the carousel: the name of the selection
        Column {
            anchors { left: parent.left; leftMargin: 72; right: parent.right; rightMargin: 72; bottom: parent.bottom; bottomMargin: 120 }
            spacing: 6
            Txt {
                width: parent.width
                text: win.items.length > 0 && win.items[list.currentIndex] ? win.items[list.currentIndex].title : (win.tab === 0 ? "No Steam games found" : win.tab === 2 ? "Nothing is running" : "")
                font { pixelSize: 40; weight: Font.DemiBold }
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
            }
            Txt {
                width: parent.width
                text: win.items.length > 0 && win.items[list.currentIndex] ? (win.items[list.currentIndex].sub || "") : ""
                color: Theme.muted
                font.pixelSize: 20
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
            }
        }

        // ---- bottom: what the buttons do
        Row {
            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 40 }
            spacing: 36
            component Hint: Row {
                property string pad: ""
                property string what: ""
                spacing: 10
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.max(32, g.implicitWidth + 16); height: 32; radius: 16
                    color: Theme.raised
                    border { width: 1; color: Theme.line }
                    Txt { id: g; anchors.centerIn: parent; text: parent.parent.pad; font { pixelSize: 15; weight: Font.Bold } }
                }
                Txt { anchors.verticalCenter: parent.verticalCenter; text: parent.what; color: Theme.muted; font.pixelSize: 18 }
            }
            Hint { pad: "A"; what: win.tab === 3 ? "Do it" : win.tab === 2 ? "Go there" : "Start" }
            Hint { pad: "B"; what: "Back to the desktop" }
            Hint { pad: "LB RB"; what: "Change tab" }
            Hint { pad: "Menu"; what: "System" }
            Hint { pad: "Xbox"; what: "Close" }
        }
    }
}
