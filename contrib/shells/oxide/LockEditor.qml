// Arrange and style the lock screen: it is shown full screen, as it will look, and you drag the elements around like on a phone's
// home screen. A grid and guides help to line things up (they snap, hold Alt to move freely), the arrow keys nudge the chosen
// element (Shift: ten at a time), scroll over an element to size it. The panel on the right holds everything about the chosen
// element: the clock's face, fonts, colors, opacity and more. Save keeps it (~/.config/oxide/lockscreen.json), Cancel (or Escape)
// throws it away, Reset goes back to the first arrangement.
// Open it from Settings > Theme > Lock screen, or `oxide-ctl ipc shell editLock`.
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import Oxide

Scope {
    id: root
    property bool shown: false
    function open() { shown = true; }
    function close() { shown = false; }

    Loader {
        active: root.shown
        sourceComponent: PanelWindow {
            id: win
            screen: OxideState.activeScreen || Quickshell.screens[0]
            color: "black"
            anchors { top: true; bottom: true; left: true; right: true }
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "oxide-lock-editor"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

            property real shownT: 0
            Component.onCompleted: shownT = 1
            Behavior on shownT { NumberAnimation { duration: 240 * Theme.motionScale; easing.type: Easing.OutCubic } }

            FileView { id: out; path: Theme.configDir + "/lockscreen.json" }

            // ---------------------------------------------------------------- small building blocks
            component Group: Column {
                id: grp
                property string title: ""
                default property alias content: holder.data
                width: parent ? parent.width : 280
                spacing: 6
                Txt { visible: grp.title !== ""; text: grp.title.toUpperCase(); color: Theme.muted; font { pixelSize: Theme.textSmall; weight: Font.DemiBold; letterSpacing: 1 } }
                Flow { id: holder; width: parent.width; spacing: 6 }
            }
            component Slide: Item {
                id: sl
                property string title: ""
                property real from: 0
                property real to: 1
                property real value: 0
                property int decimals: 2
                signal moved(real v)
                // keyboard: Tab reaches it, Left / Right move it a twentieth, Home / End go to the ends
                activeFocusOnTab: true
                Keys.onPressed: e => {
                    const step = (to - from) / 20;
                    const v = e.key === Qt.Key_Left ? value - step : e.key === Qt.Key_Right ? value + step : e.key === Qt.Key_Home ? from : e.key === Qt.Key_End ? to : NaN;
                    if (isNaN(v)) return;
                    sl.moved(Math.max(from, Math.min(to, v)));
                    e.accepted = true;
                }
                opacity: enabled ? 1 : 0.38
                width: parent ? parent.width : 280
                height: 26 + Theme.fit(16)
                Txt { text: sl.title; color: Theme.muted; font { pixelSize: Theme.textSmall; weight: Font.DemiBold; letterSpacing: 1 } }
                Txt { anchors.right: parent.right; text: sl.value.toFixed(sl.decimals); color: Theme.muted; font.pixelSize: Theme.textSmall }
                Rectangle { id: track; x: 0; y: Theme.fit(16) + 12; width: parent.width; height: 4; radius: 2; color: Theme.alpha(Theme.text, 0.15)
                    Rectangle { width: handle.x + handle.width / 2; height: parent.height; radius: 2; color: Theme.accent } }
                Rectangle {
                    id: handle
                    y: Theme.fit(16) + 6; width: 16; height: 16; radius: 8
                    x: (sl.value - sl.from) / (sl.to - sl.from) * (track.width - width)
                    color: Theme.accent
                    scale: area.pressed ? 1.2 : 1
                    Behavior on scale { NumberAnimation { duration: 100 * Theme.motionScale } }
                    FocusRing { shown: sl.activeFocus }
                }
                MouseArea {
                    id: area
                    x: 0; y: Theme.fit(16) - 2; width: parent.width; height: 28
                    cursorShape: Qt.PointingHandCursor
                    function set(mx) { sl.moved(sl.from + Math.max(0, Math.min(1, (mx - handle.width / 2) / (track.width - handle.width))) * (sl.to - sl.from)); }
                    onPressed: m => set(m.x)
                    onPositionChanged: m => { if (pressed) set(m.x); }
                }
            }
            // a little picture of an alignment
            component AIcon: Item {
                id: ai
                property string kind: "left"
                property color color: Theme.text
                width: 16; height: 16
                readonly property bool vert: kind === "top" || kind === "vcenter" || kind === "bottom"
                // the line they line up on
                Rectangle {
                    color: ai.color
                    x: ai.vert ? 0 : (ai.kind === "left" ? 1 : ai.kind === "right" ? 14 : 7.5)
                    y: ai.vert ? (ai.kind === "top" ? 1 : ai.kind === "bottom" ? 14 : 7.5) : 0
                    width: ai.vert ? 16 : 1.5; height: ai.vert ? 1.5 : 16
                }
                Rectangle {
                    color: ai.color; radius: 1
                    width: ai.vert ? 4 : 9; height: ai.vert ? 9 : 4
                    x: ai.vert ? 3 : (ai.kind === "left" ? 3.5 : ai.kind === "right" ? 3.5 : 3.5)
                    y: ai.vert ? (ai.kind === "top" ? 3.5 : ai.kind === "bottom" ? 3.5 : 3.5) : 2
                }
                Rectangle {
                    color: ai.color; radius: 1
                    width: ai.vert ? 4 : 6; height: ai.vert ? 6 : 4
                    x: ai.vert ? 9 : (ai.kind === "left" ? 3.5 : ai.kind === "right" ? 6.5 : 5)
                    y: ai.vert ? (ai.kind === "top" ? 3.5 : ai.kind === "bottom" ? 6.5 : 5) : 10
                }
            }

            // ---------------------------------------------------------------- the screen
            Item {
                id: wrap
                anchors.fill: parent
                opacity: win.shownT
                focus: true
                Keys.onEscapePressed: root.close()
                Keys.onPressed: e => {
                    if (items.selected === "") return;
                    const k = e.modifiers & Qt.ShiftModifier ? 10 : 1;
                    if (e.key === Qt.Key_Left) { items.nudge(items.selected, -k, 0); e.accepted = true; }
                    else if (e.key === Qt.Key_Right) { items.nudge(items.selected, k, 0); e.accepted = true; }
                    else if (e.key === Qt.Key_Up) { items.nudge(items.selected, 0, -k); e.accepted = true; }
                    else if (e.key === Qt.Key_Down) { items.nudge(items.selected, 0, k); e.accepted = true; }
                }

                LockBackdrop { anchors.fill: parent }

                // the grid
                Item {
                    anchors.fill: parent
                    visible: items.gridOn
                    Repeater { model: Math.ceil(wrap.width / items.gridSize) + 1; Rectangle { required property int index; x: index * items.gridSize; width: 1; height: wrap.height; color: Theme.alpha(Theme.text, index % 4 === 0 ? 0.16 : 0.07) } }
                    Repeater { model: Math.ceil(wrap.height / items.gridSize) + 1; Rectangle { required property int index; y: index * items.gridSize; height: 1; width: wrap.width; color: Theme.alpha(Theme.text, index % 4 === 0 ? 0.16 : 0.07) } }
                }
                // the middle of the screen and the margin it keeps
                Rectangle { x: wrap.width / 2; width: 1; height: wrap.height; color: Theme.alpha(Theme.accent, 0.18) }
                Rectangle { y: wrap.height / 2; height: 1; width: wrap.width; color: Theme.alpha(Theme.accent, 0.18) }

                LockItems {
                    id: items
                    anchors.fill: parent
                    editing: true
                    follow: false
                    enter: 1
                    // a click on the empty screen chooses nothing
                    MouseArea { anchors.fill: parent; z: -1; onClicked: items.selected = "" }
                }

                // what it lined up with while you drag
                Rectangle { visible: items.guideX >= 0; x: items.guideX; width: 1; height: wrap.height; color: Theme.accent; z: 50 }
                Rectangle { visible: items.guideY >= 0; y: items.guideY; height: 1; width: wrap.width; color: Theme.accent; z: 50 }

                // ---------------------------------------------------------------- the top: grid and alignment
                Rectangle {
                    id: top
                    anchors { top: parent.top; horizontalCenter: parent.horizontalCenter; topMargin: 20 }
                    width: topRow.width + 28; height: Theme.fit(30) + 16; radius: height / 2
                    color: Theme.alpha(Theme.surface, 0.92); border.color: Theme.line
                    Row {
                        id: topRow
                        anchors.centerIn: parent
                        spacing: 8
                        Chip { label: "Grid"; on: items.gridOn; onClicked: items.gridOn = !items.gridOn }
                        Chip { label: "Snap"; on: items.snapOn; onClicked: items.snapOn = !items.snapOn }
                        Repeater {
                            model: [16, 32, 48, 64]
                            Chip { required property int modelData; visible: items.gridOn; label: modelData + ""; on: items.gridSize === modelData; onClicked: items.gridSize = modelData }
                        }
                        Rectangle { width: 1; height: 22; anchors.verticalCenter: parent.verticalCenter; color: Theme.line }
                        Repeater {
                            model: ["left", "hcenter", "right", "top", "vcenter", "bottom"]
                            Rectangle {
                                required property string modelData
                                width: 32; height: Theme.fit(30); radius: Math.min(width, height) / 2
                                opacity: am.enabled ? 1 : 0.38
                                color: am.containsMouse ? Theme.raised : Theme.clear(Theme.raised)
                                AIcon { anchors.centerIn: parent; kind: parent.modelData }
                                PressArea { id: am; enabled: items.selected !== ""; tip: ({ left: "Align left", hcenter: "Centre across", right: "Align right", top: "Align to the top", vcenter: "Centre up and down", bottom: "Align to the bottom" })[parent.modelData]; onActivated: items.alignTo(items.selected, parent.modelData) }
                            }
                        }
                        Chip { label: "Space evenly"; onClicked: items.stackEvenly() }
                    }
                }
                Txt {
                    anchors { top: top.bottom; horizontalCenter: parent.horizontalCenter; topMargin: 10 }
                    text: "Drag to move, scroll to size, arrow keys to nudge. Hold Alt to move without snapping."
                    opacity: 0.75
                    font.pixelSize: Theme.textSmall
                }

                // ---------------------------------------------------------------- the bottom: what is on the screen
                Rectangle {
                    id: bar
                    anchors { bottom: parent.bottom; horizontalCenter: parent.horizontalCenter; bottomMargin: 24 + (1 - win.shownT) * 40 }
                    width: Math.min(parent.width - 48, 900)
                    height: tools.childrenRect.height + 28
                    radius: Theme.rPop
                    color: Theme.alpha(Theme.surface, 0.92)
                    border.color: Theme.line
                    Flow {
                        id: tools
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 16 }
                        spacing: 8
                        Repeater {
                            model: items.ids
                            Chip {
                                required property string modelData
                                label: items.names[modelData]
                                readonly property bool placed: !!items.get(modelData, "shown")
                                on: placed
                                enabled: modelData !== "field"
                                opacity: enabled ? 1 : 0.6
                                onClicked: { items.set(modelData, "shown", !placed); if (!placed) items.selected = modelData; }
                            }
                        }
                        Chip { label: "Reset all"; onClicked: items.reset() }
                        Chip { label: "Cancel"; onClicked: root.close() }
                        Chip {
                            icon: "check"; label: "Save"; on: true
                            onClicked: { out.setText(JSON.stringify({ items: items.dump() }, null, 2)); root.close(); }
                        }
                    }
                }

                // ---------------------------------------------------------------- the right: everything about the chosen element
                Rectangle {
                    id: panel
                    readonly property string sel: items.selected
                    anchors { top: parent.top; bottom: parent.bottom; right: parent.right; topMargin: 84; bottomMargin: bar.height + 48; rightMargin: 20 + (sel === "" ? -340 : 0) }
                    Behavior on anchors.rightMargin { NumberAnimation { duration: 220 * Theme.motionScale; easing.type: Easing.OutCubic } }
                    width: 300
                    radius: Theme.rPop
                    color: Theme.alpha(Theme.surface, 0.94)
                    border.color: Theme.line
                    visible: x < wrap.width
                    clip: true

                    Flickable {
                        anchors.fill: parent
                        anchors.margins: 16
                        contentHeight: col.height
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        Column {
                            id: col
                            width: parent.width
                            spacing: 14
                            Txt { text: panel.sel !== "" ? items.names[panel.sel] : ""; font { pixelSize: Theme.textTitle; weight: Font.DemiBold } }

                            // ---- this element's own things
                            Group {
                                visible: panel.sel === "clock"; title: "Face"
                                Repeater {
                                    model: [["digital", "Digital"], ["stacked", "Stacked"], ["analog", "Analog"], ["ring", "Ring"], ["words", "Words"]]
                                    Chip { required property var modelData; label: modelData[1]; on: items.get("clock", "face") === modelData[0]; onClicked: items.set("clock", "face", modelData[0]) }
                                }
                            }
                            Group {
                                visible: panel.sel === "clock"; title: "Time"
                                Chip { label: "24 hour"; on: items.get("clock", "fmt") !== "12"; onClicked: items.set("clock", "fmt", "24") }
                                Chip { label: "12 hour"; on: items.get("clock", "fmt") === "12"; onClicked: items.set("clock", "fmt", "12") }
                                Chip { label: "Seconds"; on: items.get("clock", "style") === "seconds"; onClicked: items.set("clock", "style", items.get("clock", "style") === "seconds" ? "" : "seconds") }
                            }
                            Group {
                                visible: panel.sel === "date"; title: "Format"
                                Repeater {
                                    model: ["dddd d MMMM", "ddd d MMM", "d MMMM yyyy", "MMMM d", "dd/MM/yyyy", "yyyy-MM-dd"]
                                    Chip { required property string modelData; label: Qt.formatDateTime(new Date(), modelData); on: items.get("date", "fmt") === modelData; onClicked: items.set("date", "fmt", modelData) }
                                }
                            }
                            Group {
                                visible: panel.sel === "field"; title: "Style"
                                Repeater {
                                    model: [["pill", "Pill"], ["box", "Box"], ["underline", "Line"], ["minimal", "Minimal"]]
                                    Chip { required property var modelData; label: modelData[1]; on: items.get("field", "style") === modelData[0]; onClicked: items.set("field", "style", modelData[0]) }
                                }
                            }
                            Slide {
                                visible: panel.sel === "field"; title: "Width"; from: 160; to: 560; decimals: 0
                                value: items.get("field", "extra") || 320
                                onMoved: v => items.set("field", "extra", Math.round(v))
                            }
                            Group {
                                visible: panel.sel === "media"; title: "Style"
                                Chip { label: "With icon"; on: items.get("media", "style") !== "text"; onClicked: items.set("media", "style", "pill") }
                                Chip { label: "Text only"; on: items.get("media", "style") === "text"; onClicked: items.set("media", "style", "text") }
                            }
                            Group {
                                visible: panel.sel === "battery"; title: "Show"
                                Chip { label: "Icon and %"; on: items.get("battery", "style") === "both"; onClicked: items.set("battery", "style", "both") }
                                Chip { label: "Only %"; on: items.get("battery", "style") === "pct"; onClicked: items.set("battery", "style", "pct") }
                                Chip { label: "Only icon"; on: items.get("battery", "style") === "icon"; onClicked: items.set("battery", "style", "icon") }
                            }
                            // a text of your own (note, greeting, the password field's hint)
                            Column {
                                visible: panel.sel === "note" || panel.sel === "greeting" || panel.sel === "field"
                                width: parent.width; spacing: 6
                                Txt { text: panel.sel === "greeting" ? "YOUR OWN GREETING ({name}, {greeting})" : panel.sel === "field" ? "HINT IN THE FIELD" : "TEXT"; color: Theme.muted; font { pixelSize: Theme.textSmall; weight: Font.DemiBold; letterSpacing: 1 } }
                                Rectangle {
                                    width: parent.width; height: Theme.fit(34); radius: height / 2; color: Theme.raised; border.color: txtIn.activeFocus ? Theme.accent : Theme.line
                                    TextInput {
                                        id: txtIn
                                        anchors { fill: parent; leftMargin: 14; rightMargin: 14 }
                                        verticalAlignment: TextInput.AlignVCenter
                                        color: Theme.text; font.family: Theme.sans; font.pixelSize: Theme.textLabel
                                        selectByMouse: true
                                        Binding on text { value: panel.sel !== "" ? (items.get(panel.sel, "txt") || "") : ""; when: !txtIn.activeFocus }
                                        onTextEdited: items.set(panel.sel, "txt", text)
                                    }
                                }
                            }

                            // ---- what every element has
                            Group {
                                visible: panel.sel !== "glyph" && !(panel.sel === "clock" && (items.get("clock", "face") === "analog")); title: "Weight"
                                Repeater {
                                    model: [[200, "Thin"], [300, "Light"], [400, "Regular"], [500, "Medium"], [700, "Bold"]]
                                    Chip { required property var modelData; label: modelData[1]; on: panel.sel !== "" && items.get(panel.sel, "weight") === modelData[0]; onClicked: items.set(panel.sel, "weight", on ? 0 : modelData[0]) }
                                }
                            }
                            Slide {
                                visible: panel.sel !== ""; title: "Size"; from: 0.4; to: 3
                                value: panel.sel !== "" ? items.get(panel.sel, "sc") || 1 : 1
                                onMoved: v => items.set(panel.sel, "sc", v)
                            }
                            Slide {
                                visible: panel.sel !== "" && panel.sel !== "glyph" && panel.sel !== "battery"; title: "Letter spacing"; from: -2; to: 14; decimals: 1
                                value: panel.sel !== "" ? items.get(panel.sel, "spacing") || 0 : 0
                                onMoved: v => items.set(panel.sel, "spacing", v)
                            }
                            Slide {
                                visible: panel.sel !== ""; title: "Opacity"; from: 0.1; to: 1
                                value: panel.sel !== "" ? items.get(panel.sel, "alpha") || 1 : 1
                                onMoved: v => items.set(panel.sel, "alpha", v)
                            }
                            Group {
                                visible: panel.sel !== ""; title: "Color"
                                Repeater {
                                    model: [["", "Theme"], ["accent", "Accent"], ["muted", "Soft"], ["#ffffff", "White"], ["#000000", "Black"], ["#ffb86c", "Amber"], ["#8be9fd", "Ice"], ["#ff79c6", "Pink"], ["#50fa7b", "Mint"]]
                                    Rectangle {
                                        required property var modelData
                                        readonly property bool on: panel.sel !== "" && items.get(panel.sel, "col") === modelData[0]
                                        width: 28; height: 28; radius: 14
                                        color: modelData[0] === "" ? Theme.text : modelData[0] === "accent" ? Theme.accent : modelData[0] === "muted" ? Theme.muted : modelData[0]
                                        border.width: on ? 3 : 1; border.color: on ? Theme.accent : Theme.alpha(Theme.text, 0.3)
                                        Rectangle { visible: modelData[0] === ""; anchors.centerIn: parent; width: 10; height: 2; rotation: -45; color: Theme.bg }
                                        PressArea { tip: modelData[1]; onActivated: items.set(panel.sel, "col", modelData[0]) }
                                    }
                                }
                            }
                            Group {
                                visible: panel.sel !== "" && panel.sel !== "glyph"; title: "Shadow"
                                Chip { label: "Soft shadow"; on: panel.sel !== "" && !!items.get(panel.sel, "shadow"); onClicked: items.set(panel.sel, "shadow", !on) }
                            }

                            // ---- the font: all of the system's
                            Column {
                                visible: panel.sel !== "" && panel.sel !== "glyph" && !(panel.sel === "clock" && (items.get("clock", "face") === "analog"))
                                width: parent.width; spacing: 6
                                Txt { text: "FONT"; color: Theme.muted; font { pixelSize: Theme.textSmall; weight: Font.DemiBold; letterSpacing: 1 } }
                                Rectangle {
                                    width: parent.width; height: Theme.fit(34); radius: height / 2; color: Theme.raised; border.color: fontIn.activeFocus ? Theme.accent : Theme.line
                                    TextInput {
                                        id: fontIn
                                        anchors { fill: parent; leftMargin: 14; rightMargin: 14 }
                                        verticalAlignment: TextInput.AlignVCenter
                                        color: Theme.text; font.family: Theme.sans; font.pixelSize: Theme.textLabel
                                        selectByMouse: true
                                    }
                                    Txt { visible: fontIn.text === ""; anchors { verticalCenter: parent.verticalCenter; left: parent.left; leftMargin: 14 } text: panel.sel !== "" && items.get(panel.sel, "font") !== "" ? items.get(panel.sel, "font") : "Search fonts…"; color: Theme.muted; font.pixelSize: Theme.textLabel }
                                }
                                Rectangle {
                                    width: parent.width; height: 170; radius: Theme.rBox; color: Theme.alpha(Theme.text, 0.05); clip: true
                                    ListView {
                                        id: fontList
                                        anchors.fill: parent; anchors.margins: 4
                                        clip: true
                                        boundsBehavior: Flickable.StopAtBounds
                                        model: {
                                            const all = Qt.fontFamilies(), q = fontIn.text.trim().toLowerCase();
                                            const r = [""];
                                            for (const f of all) if (q === "" || f.toLowerCase().indexOf(q) >= 0) r.push(f);
                                            return r;
                                        }
                                        delegate: Rectangle {
                                            required property string modelData
                                            width: fontList.width; height: Theme.fit(30); radius: Theme.rControl
                                            readonly property bool on: panel.sel !== "" && items.get(panel.sel, "font") === modelData
                                            color: on ? Theme.alpha(Theme.accent, 0.25) : fm.containsMouse ? Theme.alpha(Theme.text, 0.08) : "transparent"
                                            Txt { anchors { verticalCenter: parent.verticalCenter; left: parent.left; leftMargin: 10 } text: modelData === "" ? "Default" : modelData; font { family: modelData === "" ? Theme.sans : modelData; pixelSize: Theme.textBody } }
                                            PressArea { id: fm; onActivated: items.set(panel.sel, "font", modelData) }
                                        }
                                    }
                                }
                            }
                            Chip { visible: panel.sel !== ""; label: "Reset this element"; onClicked: { const b = items.base(panel.sel); for (const k of items.fields) if (k !== "px" && k !== "py") items.set(panel.sel, k, b[k]); } }
                            Item { width: 1; height: 8 }
                        }
                    }
                }
            }
        }
    }
}
