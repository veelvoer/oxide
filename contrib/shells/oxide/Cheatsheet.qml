// Shortcut sheet (Super+/): every key bind of the running config with what it does, grouped and searchable.
// The list comes from `oxide-ctl binds --json` (the compositor's live binds) and is read again each time the sheet
// opens, so a bind just added to oxide.toml shows up without restarting anything.
import Quickshell
import Quickshell.Io
import QtQuick

Pop {
    id: root
    place: "center"
    contentWidth: Theme.fit(640)
    contentHeight: 28 + Theme.fit(48) + list.height + 14 + (noMatch.visible ? noMatch.height : 0)
    wantsKeyboard: true

    property var binds: []
    property string query: ""
    readonly property var order: ["Windows", "Workspaces", "Apps", "System", "Typing"]

    onShownChanged: if (shown) { query = ""; input.text = ""; input.forceActiveFocus(); loader.running = true; }

    Process {
        id: loader
        command: ["oxide-ctl", "binds", "--json"]
        stdout: StdioCollector {
            onStreamFinished: { try { root.binds = JSON.parse(text); } catch (e) { root.binds = []; } }
        }
    }

    function pretty(k) {
        const names = {
            "Return": "Enter", "space": "Space", "comma": ",", "period": ".", "minus": "-", "equal": "=", "slash": "/",
            "grave": "`", "Print": "PrtSc", "Prior": "PgUp", "Next": "PgDn", "BackSpace": "Backspace", "Escape": "Esc",
            "XF86AudioRaiseVolume": "Volume up", "XF86AudioLowerVolume": "Volume down", "XF86AudioMute": "Mute",
            "XF86AudioMicMute": "Mic mute", "XF86MonBrightnessUp": "Brightness up", "XF86MonBrightnessDown": "Brightness down",
            "XF86AudioNext": "Next track", "XF86AudioPrev": "Previous track", "XF86AudioPlay": "Play", "XF86AudioPause": "Pause"
        };
        if (names[k] !== undefined) return names[k];
        return k.length === 1 ? k.toUpperCase() : k;
    }
    function keysOf(b) {
        const mods = (b.mods || "").split("+").map(m => m.trim()).filter(m => m !== "")
            .map(m => { const u = m.toUpperCase(); return u === "SUPER" ? "Super" : u === "CTRL" ? "Ctrl" : u === "ALT" ? "Alt" : u === "SHIFT" ? "Shift" : m; });
        return mods.concat([pretty(b.key)]);
    }

    // a flat list: a heading row before each group, then its binds
    readonly property var rows: {
        const q = query.trim().toLowerCase();
        const match = b => q === "" || b.desc.toLowerCase().includes(q) || keysOf(b).join(" + ").toLowerCase().includes(q) || b.category.toLowerCase().includes(q);
        const cats = order.slice();
        for (const b of binds) if (!cats.includes(b.category)) cats.push(b.category);
        const out = [];
        for (const c of cats) {
            const members = binds.filter(b => b.category === c && match(b));
            if (members.length === 0) continue;
            out.push({ head: true, name: c });
            for (const b of members) out.push({ head: false, desc: b.desc, keys: keysOf(b) });
        }
        return out;
    }

    Rectangle {
        anchors.fill: parent
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.expressive ? "transparent" : Theme.line

        Rectangle {
            x: 14; y: 14
            width: parent.width - 28; height: Theme.fit(48)
            radius: Theme.rBox
            color: Theme.raised
            Icon { x: 16; anchors.verticalCenter: parent.verticalCenter; name: "magnify"; size: 20; color: Theme.muted }
            TextInput {
                id: input
                x: 48
                width: parent.width - 64
                anchors.verticalCenter: parent.verticalCenter
                color: Theme.text
                selectionColor: Theme.accent
                font.pixelSize: Theme.textTitle
                clip: true
                onTextChanged: { root.query = text; list.contentY = 0; }
                Keys.onDownPressed: list.flick(0, -800)
                Keys.onUpPressed: list.flick(0, 800)
            }
            Txt {
                visible: input.text === ""
                x: 48
                anchors.verticalCenter: parent.verticalCenter
                text: "Search shortcuts (what they do or their keys)"
                color: Theme.muted
                font.pixelSize: Theme.textTitle
                elide: Text.ElideRight
                width: parent.width - 64
            }
        }

        ListView {
            id: list
            x: 14; y: 24 + Theme.fit(48)
            width: parent.width - 28
            height: Math.min(contentHeight, 480)
            model: root.rows
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            delegate: Item {
                id: row
                required property var modelData
                required property int index
                width: list.width
                height: Theme.fit(modelData.head ? 34 : 38)

                Txt {
                    visible: row.modelData.head
                    x: 8
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 6
                    text: row.modelData.head ? row.modelData.name : ""
                    color: Theme.accent
                    font { pixelSize: Theme.textSmall; weight: Font.DemiBold }
                }

                Txt {
                    visible: !row.modelData.head
                    x: 8
                    width: parent.width - keyRow.width - 28
                    anchors.verticalCenter: parent.verticalCenter
                    elide: Text.ElideRight
                    text: row.modelData.head ? "" : row.modelData.desc
                    color: Theme.text
                    font.pixelSize: Theme.textBody
                }

                // the keys, drawn as keycaps
                Row {
                    id: keyRow
                    visible: !row.modelData.head
                    anchors.right: parent.right
                    anchors.rightMargin: 8
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 4
                    Repeater {
                        model: row.modelData.head ? [] : row.modelData.keys
                        Rectangle {
                            required property var modelData
                            width: Math.max(26, cap.implicitWidth + 14)
                            height: Theme.fit(26)
                            radius: Math.min(Theme.rControl, 7)
                            color: Theme.raised
                            border.color: Theme.line
                            // a slightly darker bottom edge: reads as a key
                            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; radius: parent.radius; color: Theme.alpha(Theme.line, 0.9) }
                            Txt {
                                id: cap
                                anchors.centerIn: parent
                                text: parent.modelData
                                color: Theme.text
                                font { pixelSize: Theme.textSmall; family: Theme.mono; weight: Font.Medium }
                            }
                        }
                    }
                }
            }
        }

        Item {
            id: noMatch
            x: 14; y: 24 + Theme.fit(48)
            width: parent.width - 28; height: Theme.fit(44)
            visible: list.count === 0
            Icon { x: 16; anchors.verticalCenter: parent.verticalCenter; name: "magnify"; size: 18; color: Theme.muted }
            Txt {
                x: 48; width: parent.width - 60
                anchors.verticalCenter: parent.verticalCenter
                elide: Text.ElideRight
                text: root.binds.length === 0 ? "Loading shortcuts..." : "No shortcut matches"
                color: Theme.muted
                font.pixelSize: Theme.textBody
            }
        }
    }
}
