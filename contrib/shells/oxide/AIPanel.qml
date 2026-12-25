// The assistant chat panel. Uses AIClient for everything that is not drawing.
import Quickshell
import QtQuick

Dock {
    id: root
    required property var ai
    // a sidebar: windows make room for it; close it with the X, Esc or Super+A
    // wide enough to read answers (and code) comfortably: 40 % of the screen, between 520 and 820 px
    contentWidth: 440
    escapeDismisses: input.text === ""
    wantsKeyboard: true

    onShownChanged: if (shown) { input.forceActiveFocus(); chat.positionViewAtEnd(); }
    readonly property bool inputFocused: input.activeFocus
    // ask the compositor for the keyboard again: drop and re-request the layer's keyboard focus
    function refocus() { wantsKeyboard = false; refocusTimer.start(); }
    Timer { id: refocusTimer; interval: 60; onTriggered: { root.wantsKeyboard = true; input.forceActiveFocus(); } }


    Rectangle {
        anchors.fill: parent
        radius: Theme.rPop
        color: Theme.surface
        border.color: Theme.expressive ? "transparent" : Theme.line

        // ---------------- header ----------------
        Item {
            id: head
            x: 16; y: 12
            width: parent.width - 32; height: Theme.fit(44)
            Rectangle {
                id: badge
                width: 34; height: 34; radius: Theme.rControl
                anchors.verticalCenter: parent.verticalCenter
                color: "transparent"
                Icon { anchors.centerIn: parent; name: "robot-outline"; size: 20; color: Theme.muted }
            }
            Column {
                x: 44
                anchors.verticalCenter: parent.verticalCenter
                Txt { text: root.ai.name !== "" ? root.ai.name : "Assistant"; color: Theme.text; font { pixelSize: Theme.textTitle; weight: Font.DemiBold } }
                Txt {
                    // the status line below takes its place while the API is being waited for
                    visible: root.ai.statusText === ""
                    width: head.width - 44 - 120
                    elide: Text.ElideRight
                    text: root.ai.gaveUp ? "assistant program missing"
                        : !root.ai.ready ? "starting..."
                        : (root.ai.model + "  -  " + (root.ai.permission === "full" ? "full control" : root.ai.permission === "ask" ? "asks every time" : "asks before it reads files, runs commands or opens anything"))
                    color: root.ai.gaveUp ? Theme.bad : Theme.muted
                    font.pixelSize: Theme.textSmall
                }
                // waiting for the API: retrying, rate limited or offline
                Txt {
                    visible: root.ai.statusText !== ""
                    width: head.width - 44 - 120
                    elide: Text.ElideRight
                    text: root.ai.statusText
                    color: root.ai.netState === "offline" ? Theme.bad : Theme.warn
                    font.pixelSize: Theme.textSmall
                }
            }
            Row {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                IconButton { icon: "delete-outline"; tip: "New conversation"; tint: Theme.muted; onClicked: root.ai.reset() }
                IconButton { icon: "cog-outline"; tip: "Assistant settings"; tint: Theme.muted; onClicked: Quickshell.execDetached(["oxide-settings", "assistant"]) }
                IconButton { icon: "close"; tip: "Close"; tint: Theme.muted; onClicked: root.dismissed() }
            }
        }
        Rectangle { x: 16; y: 16 + Theme.fit(44); width: parent.width - 32; height: 1; color: Theme.line }

        // ---------------- messages ----------------
        ListView {
            id: chat
            x: 12; y: 24 + Theme.fit(44)
            width: parent.width - 24
            height: parent.height - y - 24 - inputBox.height
            clip: true
            spacing: 10
            // new messages rise in
            add: Transition { ParallelAnimation { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 200 } NumberAnimation { property: "y"; from: 14; duration: 260; easing.type: Easing.OutCubic } } }
            displaced: Transition { NumberAnimation { property: "y"; duration: 220; easing.type: Easing.OutCubic } }
            model: root.ai.messages
            boundsBehavior: Flickable.StopAtBounds
            onCountChanged: positionViewAtEnd()
            onContentHeightChanged: if (atYEnd || root.ai.busy) positionViewAtEnd()

            delegate: Item {
                id: msg
                required property int index
                required property string kind
                required property string text
                required property int tid
                required property string name
                required property string input
                required property string status
                required property string output
                required property string summary
                required property string risk
                required property bool all
                required property string options
                required property bool secret
                width: chat.width
                height: loader.item ? loader.item.implicitHeight : 0
                opacity: 0
                Component.onCompleted: opacity = 1
                Behavior on opacity { NumberAnimation { duration: Theme.normal } }

                Loader {
                    id: loader
                    width: parent.width
                    sourceComponent: msg.kind === "user" ? userBubble : msg.kind === "assistant" ? assistantText : msg.kind === "tool" ? toolCard : errorBox
                }

                Component {
                    id: userBubble
                    Item {
                        implicitHeight: bubble.height
                        Rectangle {
                            id: bubble
                            anchors.right: parent.right
                            width: Math.min(parent.width * 0.9, userText.implicitWidth + 28)
                            height: userText.implicitHeight + 20
                            radius: Theme.rBox
                            color: Theme.accent
                            Txt {
                                id: userText
                                x: 14; y: 10
                                width: Math.min(implicitWidth, chat.width * 0.9 - 28)
                                text: msg.text
                                wrapMode: Text.Wrap
                                color: Theme.ink
                                font.pixelSize: Theme.textBody
                            }
                        }
                    }
                }
                Component {
                    id: assistantText
                    Txt {
                        x: 6
                        width: msg.width - 12
                        text: msg.text
                        textFormat: Text.MarkdownText
                        wrapMode: Text.Wrap
                        color: Theme.text
                        font.pixelSize: Theme.textBody
                        lineHeight: 1.15
                        linkColor: Theme.accentSoft
                    }
                }
                Component {
                    id: errorBox
                    Rectangle {
                        implicitHeight: errText.implicitHeight + 20
                        radius: Theme.rBox
                        color: Theme.alpha(Theme.bad, 0.14)
                        border.color: Theme.alpha(Theme.bad, 0.5)
                        Row {
                            x: 12; y: 10
                            spacing: 10
                            Icon { name: "alert-circle-outline"; size: 18; color: Theme.bad }
                            Txt { id: errText; width: msg.width - 70; text: msg.text; wrapMode: Text.Wrap; color: Theme.text; font.pixelSize: Theme.textLabel }
                        }
                    }
                }
                Component {
                    id: toolCard
                    Rectangle {
                        id: card
                        property bool open: false
                        implicitHeight: cardCol.implicitHeight + 20
                        radius: Theme.rBox
                        color: msg.status === "ask" ? Theme.alpha(Theme.accent, 0.12) : msg.status === "confirm" ? Theme.alpha(Theme.warn, 0.12) : Theme.alpha(Theme.text, 0.05)
                        border.color: msg.status === "ask" ? Theme.alpha(Theme.accent, 0.5) : msg.status === "confirm" ? Theme.alpha(Theme.warn, 0.5) : Theme.alpha(Theme.warn, 0)
                        Behavior on color { ColorAnimation { duration: Theme.fast } }
                        Column {
                            id: cardCol
                            x: 12; y: 10
                            width: parent.width - 24
                            spacing: 8
                            Row {
                                spacing: 10
                                Rectangle {
                                    width: 28; height: 28; radius: Theme.rControl
                                    color: Theme.alpha(msg.status === "failed" || msg.status === "denied" ? Theme.bad : Theme.accent, 0.18)
                                    Icon {
                                        anchors.centerIn: parent
                                        size: 16
                                        color: msg.status === "failed" || msg.status === "denied" ? Theme.bad : Theme.accent
                                        name: msg.name === "shell" || msg.name === "job" ? "console-line" : msg.name === "browser" || msg.name === "fetch_url" || msg.name === "web_search" ? "web" : msg.name === "ask" ? "help-circle-outline" : msg.name === "schedule" ? "clock-outline" : msg.name === "screenshot" ? "monitor-screenshot" : msg.name === "input" ? "cursor-default-click-outline" : msg.name === "oxide_config" ? "tune-variant" : "view-grid-outline"
                                    }
                                }
                                Column {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: card.width - 24 - 28 - 10 - 34
                                    Txt {
                                        width: parent.width
                                        elide: Text.ElideRight
                                        text: root.ai.label(msg.name, msg.input)
                                        color: Theme.text
                                        font { pixelSize: Theme.textLabel; family: msg.name === "shell" || msg.name === "job" ? Theme.mono : Theme.sans }
                                    }
                                    Txt {
                                        text: msg.status === "running" ? "Working..." : msg.status === "ok" ? (msg.name === "ask" && msg.output !== "" ? msg.output : "Done") : msg.status === "failed" ? "Failed" : msg.status === "denied" ? (msg.name === "ask" ? "Skipped" : "Not allowed") : msg.status === "ask" ? "Waiting for your answer" : "Needs your OK"
                                        color: msg.status === "confirm" ? Theme.warn : Theme.muted
                                        font.pixelSize: Theme.textSmall
                                    }
                                }
                                Item {
                                    width: 34; height: 28
                                    Icon { visible: msg.status === "ok"; anchors.centerIn: parent; name: "check"; size: 18; color: Theme.good }
                                    Rectangle {
                                        visible: msg.status === "running"
                                        anchors.centerIn: parent
                                        width: 8; height: 8; radius: 4
                                        color: Theme.accent
                                        SequentialAnimation on opacity { running: msg.status === "running"; loops: Animation.Infinite; NumberAnimation { to: 0.2; duration: 500 } NumberAnimation { to: 1; duration: 500 } }
                                    }
                                }
                            }
                            // a question in the middle of the work
                            Txt { visible: msg.status === "ask"; width: parent.width; wrapMode: Text.Wrap; text: msg.summary; color: Theme.text; font.pixelSize: Theme.textBody }
                            Loader {
                                active: msg.status === "ask"
                                visible: active
                                width: parent.width
                                sourceComponent: AIAsk {
                                    options: msg.options; secret: msg.secret
                                    onAnswered: t => root.ai.answer(msg.tid, t)
                                    onSkipped: root.ai.answer(msg.tid, null)
                                }
                            }
                            // permission question
                            Column {
                                visible: msg.status === "confirm"
                                width: parent.width
                                spacing: 8
                                // the whole action, never shortened: long commands scroll inside the box
                                Rectangle {
                                    width: parent.width
                                    height: Math.min(summaryText.implicitHeight + 12, 220)
                                    radius: Theme.rControl
                                    color: Theme.alpha(Theme.text, 0.05)
                                    Flickable {
                                        id: summaryScroll
                                        anchors.fill: parent
                                        anchors.margins: 6
                                        contentWidth: width
                                        contentHeight: summaryText.implicitHeight
                                        clip: true
                                        boundsBehavior: Flickable.StopAtBounds
                                        Txt {
                                            id: summaryText
                                            width: summaryScroll.width
                                            text: msg.summary
                                            wrapMode: Text.WrapAnywhere
                                            color: Theme.text
                                            font { pixelSize: Theme.textSmall; family: "monospace" }
                                        }
                                    }
                                }
                                Row {
                                    spacing: 8
                                    Rectangle {
                                        width: allowTxt.implicitWidth + 32; height: Theme.fit(32); radius: Theme.rControl
                                        color: allow.containsMouse ? Theme.accentSoft : Theme.accent
                                        Txt { id: allowTxt; anchors.centerIn: parent; text: msg.risk === "high" ? "Allow (risky)" : "Allow"; color: Theme.ink; font { pixelSize: Theme.textLabel; weight: Font.DemiBold } }
                                        PressArea { id: allow; onActivated: root.ai.confirm(msg.tid, true) }
                                    }
                                    Rectangle {
                                        visible: msg.all
                                        width: allTxt.implicitWidth + 28; height: Theme.fit(32); radius: Theme.rControl
                                        color: allowAll.containsMouse ? Theme.raised : Theme.alpha(Theme.accent, 0.18)
                                        Txt { id: allTxt; anchors.centerIn: parent; text: "Allow all for this request"; color: Theme.text; font.pixelSize: Theme.textLabel }
                                        PressArea { id: allowAll; tip: "It goes on without asking until this request is done. What is risky is still asked."; onActivated: root.ai.confirm(msg.tid, true, true) }
                                    }
                                    Rectangle {
                                        width: Theme.fit(72); height: Theme.fit(32); radius: Theme.rControl
                                        color: deny.containsMouse ? Theme.raised : Theme.alpha(Theme.text, 0.08)
                                        Txt { anchors.centerIn: parent; text: "Deny"; color: Theme.text; font.pixelSize: Theme.textLabel }
                                        PressArea { id: deny; onActivated: root.ai.confirm(msg.tid, false) }
                                    }
                                }
                            }
                            Txt {
                                visible: card.open && msg.output !== ""
                                width: parent.width
                                text: msg.output
                                wrapMode: Text.Wrap
                                maximumLineCount: 14
                                elide: Text.ElideRight
                                color: Theme.muted
                                font { pixelSize: Theme.textSmall; family: "monospace" }
                            }
                        }
                        MouseArea {
                            anchors.fill: parent
                            z: -1
                            cursorShape: msg.output !== "" ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: card.open = !card.open
                        }
                    }
                }
            }

            // thinking indicator
            footer: Item {
                width: chat.width
                height: root.ai.thinking ? 34 : 0
                visible: height > 0
                Row {
                    x: 8; y: 6
                    spacing: 5
                    Repeater {
                        model: 3
                        Rectangle {
                            required property int index
                            width: 8; height: 8; radius: 4
                            color: Theme.accent
                            SequentialAnimation on opacity {
                                running: root.ai.thinking
                                loops: Animation.Infinite
                                PauseAnimation { duration: index * 160 }
                                NumberAnimation { to: 0.2; duration: 380 }
                                NumberAnimation { to: 1; duration: 380 }
                                PauseAnimation { duration: (2 - index) * 160 }
                            }
                        }
                    }
                }
            }

            // empty state: one plain line, no hero
            Txt {
                visible: root.ai.messages.count === 0
                x: 16; y: 16
                width: parent.width - 32
                wrapMode: Text.Wrap
                text: root.ai.hasKey ? (root.ai.permission === "full" ? "It can change settings, open apps and run commands without asking (full control)."
                                      : root.ai.permission === "ask" ? "It can change settings, open apps and read your system state. It asks before every action."
                                      : "It can change settings, open apps and read your system state. In safe mode it asks before it reads files, runs commands or opens anything.")
                                     : "Add your Anthropic API key in Settings > Assistant to start."
                color: Theme.muted
                font.pixelSize: Theme.textLabel
            }
        }

        // ---------------- input ----------------
        Rectangle {
            id: inputBox
            x: 12
            // grows with what you type (up to about six lines), the chat above makes room
            height: Math.min(Theme.fit(170), Math.max(Theme.fit(52), input.contentHeight + 28))
            y: parent.height - 12 - height
            width: parent.width - 24
            Behavior on height { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
            radius: Theme.rBox
            color: Theme.raised
            border.color: input.activeFocus ? Theme.alpha(Theme.accent, 0.7) : Theme.alpha(Theme.accent, 0)
            Behavior on border.color { ColorAnimation { duration: Theme.fast } }
            Flickable {
                id: scroller
                x: 16
                width: parent.width - 16 - 56
                height: parent.height - 16
                anchors.verticalCenter: parent.verticalCenter
                contentHeight: input.contentHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // keep the cursor in view while typing a long message
                function follow() { const r = input.cursorRectangle; if (r.y < contentY) contentY = r.y; else if (r.y + r.height > contentY + height) contentY = r.y + r.height - height; }
                TextEdit {
                    id: input
                    width: parent.width
                    // one line sits in the middle of the box, on the same line as the hint
                    y: Math.max(0, (scroller.height - contentHeight) / 2)
                    color: Theme.text
                    selectionColor: Theme.accent
                    font.pixelSize: Theme.textBody
                    wrapMode: TextEdit.Wrap
                    // the chat never loses the cursor to a click somewhere else in the panel
                    enabled: root.ai.ready || root.ai.gaveUp
                    onCursorRectangleChanged: scroller.follow()
                    // Enter sends, Shift+Enter is a new line, Escape throws the text away
                    Keys.onPressed: event => {
                        if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && !(event.modifiers & Qt.ShiftModifier)) {
                            root.ai.send(text);
                            text = "";
                            event.accepted = true;
                        } else if (event.key === Qt.Key_Escape && text !== "") {
                            text = "";
                            event.accepted = true;
                        } else if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) {
                            // to the buttons: a chat has no use for tab characters
                            input.nextItemInFocusChain(event.key === Qt.Key_Tab).forceActiveFocus(Qt.TabFocusReason);
                            event.accepted = true;
                        }
                    }
                }
            }
            Txt {
                visible: input.text === ""
                x: 16
                anchors.verticalCenter: parent.verticalCenter
                text: root.ai.busy ? "Working..." : "Ask anything... (Shift+Enter for a new line)"
                color: Theme.muted
                font.pixelSize: Theme.textBody
            }
            Rectangle {
                width: 38; height: 38; radius: Theme.rControl
                anchors { right: parent.right; rightMargin: 7; bottom: parent.bottom; bottomMargin: 7 }
                color: root.ai.busy ? Theme.surface : Theme.accent

                Icon { anchors.centerIn: parent; name: root.ai.busy ? "stop-circle-outline" : "send"; size: 19; color: root.ai.busy ? Theme.text : Theme.ink }
                PressArea {
                    tip: root.ai.busy ? "Stop" : "Send"
                    onActivated: { if (root.ai.busy) root.ai.cancel(); else { root.ai.send(input.text); input.text = ""; } }
                }
            }
        }
    }
}
