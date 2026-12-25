// Screenshot panel (Shift+Print, or its tile in quick settings): what to take, what to do with it, after how long; or record
// the screen. ScreenCapture.qml does the work once this panel is gone. Only what can be done with the programs that are installed is offered; what is missing is named below.
// Keyboard: Enter takes it, Tab and the arrows move, Space / Enter choose, Escape closes.
import Quickshell
import QtQuick

Pop {
    id: root
    required property var capture
    place: "center"
    wantsKeyboard: true
    contentWidth: Theme.fit(500)
    contentHeight: body.implicitHeight + 32

    onShownChanged: if (shown) begin()
    Component.onCompleted: if (shown) begin()
    function begin() { capture.look(); go.forceActiveFocus(); }
    function finish() {
        dismissed();
        if (capture.recording) { capture.stopRecording(); return; }
        // the choices as they are shown: a stored one may not be possible here
        capture.mode = mode; capture.then = then; capture.video = video;
        capture.start();
    }

    readonly property bool video: capture.canRecord && capture.video
    readonly property bool possible: capture.canShoot || video
    readonly property string mode: capture.mode === "area" && !capture.canPick ? "screen" : capture.mode
    readonly property var thens: [
        { "id": "copy", "label": "Copy", "ok": capture.canCopy }, { "id": "save", "label": "Save", "ok": true },
        { "id": "both", "label": "Copy and save", "ok": capture.canCopy }, { "id": "edit", "label": "Annotate", "ok": capture.editor !== "" }
    ].filter(t => t.ok)
    readonly property string then: thens.some(t => t.id === capture.then) ? capture.then : "save"
    readonly property var missing: !capture.looked ? [] : [
        capture.canShoot ? "" : "Install grim to take screenshots.",
        capture.canPick ? "" : "Install slurp to choose an area.",
        capture.canCopy ? "" : "Install wl-clipboard to copy.",
        capture.editor !== "" ? "" : "Install satty or swappy to draw on a screenshot.",
        capture.canRecord ? "" : "Install wf-recorder to record the screen."
    ].filter(t => t !== "")

    component Line: Item {
        id: line
        property string label: ""
        default property alias content: choices.data
        width: parent ? parent.width : 0
        height: choices.implicitHeight
        Txt { y: (Theme.fit(30) - height) / 2; text: line.label; color: Theme.muted; font.pixelSize: Theme.textLabel }
        Flow { id: choices; x: Theme.fit(72); width: parent.width - x; spacing: 6 }
    }

    Rectangle {
        anchors.fill: parent
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.expressive ? "transparent" : Theme.line

        Column {
            id: body
            x: 16; y: 16
            width: parent.width - 32
            spacing: 14
            Keys.onPressed: e => {
                const next = e.key === Qt.Key_Right || e.key === Qt.Key_Down;
                if (!next && e.key !== Qt.Key_Left && e.key !== Qt.Key_Up) return;
                const item = body.Window.activeFocusItem;
                if (item) item.nextItemInFocusChain(next).forceActiveFocus(next ? Qt.TabFocusReason : Qt.BacktabFocusReason);
                e.accepted = true;
            }

            Txt { text: root.capture.recording ? "Recording the screen" : "Screenshot"; color: Theme.expressive ? Theme.accent : Theme.text; font { pixelSize: Theme.textTitle; weight: Font.DemiBold } }

            Column {
                visible: !root.capture.recording && (root.possible || root.capture.canRecord)
                width: parent.width
                spacing: 12
                Line {
                    label: "What"
                    Chip { visible: root.capture.canPick; icon: "view-grid-outline"; label: "Area"; on: root.mode === "area"; onClicked: root.capture.mode = "area" }
                    Chip { icon: "application-outline"; label: "Window"; on: root.mode === "window"; onClicked: root.capture.mode = "window" }
                    Chip { icon: "monitor-screenshot"; label: "Whole screen"; on: root.mode === "screen"; onClicked: root.capture.mode = "screen" }
                }
                Line {
                    visible: !root.video
                    label: "Then"
                    Repeater {
                        model: root.thens
                        Chip { required property var modelData; label: modelData.label; on: root.then === modelData.id; onClicked: root.capture.then = modelData.id }
                    }
                }
                Line {
                    label: "Wait"
                    Repeater {
                        model: [0, 3, 10]
                        Chip { required property int modelData; label: modelData === 0 ? "No" : modelData + " s"; on: root.capture.delay === modelData; onClicked: root.capture.delay = modelData }
                    }
                }
                Item {
                    visible: root.capture.canRecord && root.capture.canShoot
                    width: parent.width; height: Theme.fit(34)
                    Txt { anchors.verticalCenter: parent.verticalCenter; text: "Record a video instead"; font.pixelSize: Theme.textBody }
                    Toggle { anchors { right: parent.right; verticalCenter: parent.verticalCenter } checked: root.video; onToggled: v => root.capture.video = v }
                }
            }
            Txt { visible: root.capture.recording; text: root.capture.elapsed; font { family: Theme.mono; pixelSize: Theme.textDisplay } }

            Column {
                visible: root.missing.length > 0 && !root.capture.recording
                width: parent.width
                spacing: 2
                Repeater {
                    model: root.missing
                    Txt { required property string modelData; width: parent.width; wrapMode: Text.Wrap; text: modelData; color: Theme.muted; font.pixelSize: Theme.textSmall }
                }
            }

            Rectangle {
                id: go
                readonly property bool stops: root.capture.recording
                visible: stops || root.possible
                x: parent.width - width
                width: goText.implicitWidth + 40; height: Theme.fit(38)
                radius: Theme.expressive ? height / 2 : Theme.rControl
                color: stops ? Theme.bad : goMouse.containsMouse ? Theme.accentSoft : Theme.accent
                Behavior on color { ColorAnimation { duration: Theme.fast } }
                activeFocusOnTab: true
                Keys.onPressed: e => { if (e.key === Qt.Key_Space || e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { root.finish(); e.accepted = true; } }
                Txt { id: goText; anchors.centerIn: parent; text: go.stops ? "Stop recording" : root.video ? "Start recording" : "Take screenshot"; color: Theme.ink; font { pixelSize: Theme.textBody; weight: Font.DemiBold } }
                MouseArea { id: goMouse; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.finish() }
                FocusRing {}
            }
        }
    }
}
