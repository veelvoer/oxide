// Notification daemon: toasts slide in under the bar, history shows in quick settings and in the notification list.
// (Only one program can own org.freedesktop.Notifications at a time: stop mako/dunst/swaync to use this.)
//
// Every notification is one entry (below). It copies what the app sent, because the notification itself is gone once it is
// closed towards the app (its time was up, it was dismissed) while the entry stays in the history.
import Quickshell
import Quickshell.Wayland
import Quickshell.Services.Notifications
import QtQuick
import Oxide

Item {
    id: root
    property bool dnd: false
    property var history: []               // entries, newest first
    readonly property int count: history.length
    property var toasts: []                // entries on the screen: critical first, then newest first
    // the list is open: it shows everything, so the toasts make place for it
    property bool centerOpen: false
    onCenterOpenChanged: if (centerOpen) for (const e of toasts.slice()) unToast(e)
    signal openCenter()

    readonly property int maxToasts: 3
    readonly property int keep: 30
    readonly property int defaultTimeout: 7000
    property int nextUid: 1

    function clear() { for (const e of history.slice()) forget(e); }
    // remove one entry (and tell the sending app it was dismissed)
    function remove(uid) { const e = history.find(h => h.uid === uid); if (e) forget(e); }

    function fileUrl(path) { return "file://" + encodeURI(path).replace(/#/g, "%23").replace(/\?/g, "%3F"); }
    // a notification of the shell itself; `file` is opened by a click
    function local(app, summary, body, file) {
        arrive(entryComponent.createObject(root, { "uid": nextUid++, "appName": app, "summary": summary, "body": body, "file": file || "",
            "image": /\.png$/.test(file || "") ? fileUrl(file) : "", "timeout": defaultTimeout }));
    }
    // the shell's own ones off the screen (they would be in the next screenshot)
    function hideLocal(app) { for (const e of toasts.slice()) if (!e.note && e.appName === app) unToast(e); }

    // ---- what happens to an entry ----
    function arrive(e) {
        if (!e.passing) {
            const all = [e].concat(history);
            history = all.slice(0, keep);
            for (const old of all.slice(keep)) forget(old);
        }
        if (dnd && !e.critical) { if (e.passing) forget(e); }
        else toast(e);
    }
    function toast(e) {
        if (centerOpen) { if (e.passing) forget(e); return; }
        const all = [e].concat(toasts.filter(t => t !== e));
        toasts = all.filter(t => t.critical).concat(all.filter(t => !t.critical));
    }
    // off the screen, nothing else
    function unToast(e) {
        toasts = toasts.filter(t => t !== e);
        e.leaving = false;
        if (!e.note) e.dropPicture();
        if (e.passing) forget(e);
    }
    function close(e, expired) {
        if (e.note) { if (expired) e.note.expire(); else e.note.dismiss(); }
        e.leave();
    }
    // gone altogether, also from the history
    function forget(e) {
        if (e.dead) return;
        e.dead = true;
        if (e.note) e.note.dismiss();
        history = history.filter(h => h !== e);
        e.leave();
        // after the toast has finished leaving
        e.destroy(1500);
    }

    // the app's window: by its desktop entry or name. The one that is used or asks for attention first
    function windowOf(e) {
        const names = [e.desktopEntry, e.appName].filter(s => s !== "").map(s => s.toLowerCase().replace(/\.desktop$/, ""));
        const last = s => s.split(".").pop();
        const mine = OxideState.windows.filter(w => { const id = (w.app_id || "").toLowerCase(); return id !== "" && names.some(n => n === id || last(n) === last(id)); });
        return mine.find(w => w.focused) || mine.find(w => w.urgent) || mine[0] || null;
    }
    function invoke(e, id) {
        const a = e.note ? Array.from(e.note.actions).find(a => a.identifier === id) : null;
        if (!a) return false;
        const stays = e.note.resident;
        a.invoke();
        // dealt with: it does not have to wait in the history
        if (!stays) forget(e);
        return true;
    }
    // a click on it: what the app wants to happen, else just away; its window comes to the front
    function activate(e) {
        const w = windowOf(e);
        if (w && !w.focused) OxideState.dispatch({ "type": "focus_window", "arg": w.uid });
        if (e.file !== "") Quickshell.execDetached(["xdg-open", e.file]);
        else if (invoke(e, "default")) return;
        close(e, false);
    }

    Component {
        id: entryComponent
        QtObject {
            id: entry
            property int uid
            property var note: null        // the live notification; null once it is closed
            property string appName: ""
            property string summary: ""
            property string body: ""
            property string icon: ""       // image sources
            property string image: ""
            property string desktopEntry: ""
            property bool critical: false
            property bool passing: false   // the "transient" hint: not kept in the history
            property int progress: -1      // 0 to 100, -1: none
            property var actions: []       // buttons: {id, text}
            property bool canOpen: false   // has a default action
            property string file: ""
            property real timeout: 0       // ms, 0: stays
            property bool ownTimeout: false
            property bool held: false      // the pointer is on it
            property bool leaving: false
            property bool dead: false
            property bool synced: false

            // pixels sent over D-Bus live as long as the notification
            function dropPicture() { if (image.startsWith("image://") && !image.startsWith("image://icon/")) image = ""; }
            // only what is on this computer: an address on the web is not loaded
            function source(s) {
                if (!s) return "";
                // an icon name: nothing when there is no such icon (not the "missing" checkerboard)
                if (s.startsWith("image://icon/")) s = decodeURIComponent(s.slice(13).split("?")[0]);
                if (s.startsWith("/")) return root.fileUrl(s);
                return /^(file:|image:|qrc:)/.test(s) ? s : /^[a-z]+:\//i.test(s) ? "" : Quickshell.iconPath(s, true);
            }
            function sync() {
                const n = note;
                if (!n) return;
                const news = synced && summary !== n.summary;
                synced = true;
                appName = n.appName; summary = n.summary; body = n.body; desktopEntry = n.desktopEntry;
                const app = n.desktopEntry !== "" ? DesktopEntries.byId(n.desktopEntry) : n.appName !== "" ? DesktopEntries.heuristicLookup(n.appName) : null;
                icon = source(n.appIcon) || source(app ? app.icon : "") || source(n.desktopEntry);
                image = source(n.image);
                critical = n.urgency === NotificationUrgency.Critical;
                passing = n.transient;
                const v = n.hints["value"];
                progress = typeof v === "number" ? Math.max(0, Math.min(100, Math.round(v))) : -1;
                const all = Array.from(n.actions);
                canOpen = all.some(a => a.identifier === "default");
                actions = all.filter(a => a.identifier !== "default" && a.text !== "").map(a => ({ "id": a.identifier, "text": a.text.slice(0, 40) }));
                ownTimeout = n.expireTimeout > 0;
                timeout = n.expireTimeout < 0 ? root.defaultTimeout : n.expireTimeout;
                if (timer.running) timer.restart();
                // replaced by something new while it was only in the history: say so again (a progress step is not new)
                if (news && !dead && !root.toasts.includes(entry) && (critical || !root.dnd)) root.toast(entry);
            }
            function leave() { if (!leaving && root.toasts.includes(entry)) { leaving = true; gone.start(); } }

            onNoteChanged: if (note) sync()
            // the app replaced it (replaces_id): the same object with new contents
            readonly property Connections follow: Connections {
                target: entry.note
                function onAppNameChanged() { Qt.callLater(entry.sync); }
                function onSummaryChanged() { Qt.callLater(entry.sync); }
                function onBodyChanged() { Qt.callLater(entry.sync); }
                function onAppIconChanged() { Qt.callLater(entry.sync); }
                function onImageChanged() { Qt.callLater(entry.sync); }
                function onHintsChanged() { Qt.callLater(entry.sync); }
                function onActionsChanged() { Qt.callLater(entry.sync); }
                function onUrgencyChanged() { Qt.callLater(entry.sync); }
                function onExpireTimeoutChanged() { Qt.callLater(entry.sync); }
                function onClosed(reason) {
                    entry.note = null;
                    entry.actions = []; entry.canOpen = false;
                    entry.leave();
                    if (!root.toasts.includes(entry)) entry.dropPicture();
                    // taken back by the app (read on the phone, call answered): it is not in the history either
                    if (reason === NotificationCloseReason.CloseRequested) root.forget(entry);
                }
            }
            // one that never was on the screen (do not disturb) keeps its actions in the list, unless the app set a time itself
            readonly property Timer timer: Timer {
                interval: Math.max(1, entry.timeout)
                running: entry.timeout > 0 && !entry.critical && !entry.held && !entry.leaving && !entry.dead && !root.centerOpen
                         && (root.toasts.includes(entry) || (entry.ownTimeout && !!entry.note))
                onTriggered: root.close(entry, true)
            }
            readonly property Timer gone: Timer { interval: Theme.slow + 1; onTriggered: root.unToast(entry) }
        }
    }

    NotificationServer {
        keepOnReload: false
        actionsSupported: true
        bodySupported: true
        bodyMarkupSupported: false
        imageSupported: true
        onNotification: n => {
            n.tracked = true;
            root.arrive(entryComponent.createObject(root, { "uid": root.nextUid++, "note": n }));
        }
    }

    PanelWindow {
        id: toastWin
        screen: Quickshell.screens[0]
        Connections {
            target: OxideState
            function onActiveScreenChanged() { if (root.toasts.length === 0) toastWin.screen = OxideState.activeScreen; }
        }
        visible: root.toasts.length > 0
        color: "transparent"
        anchors { top: true; right: true }
        margins { top: BarConfig.barSpace + 18; right: 12 }
        implicitWidth: Theme.fit(372)
        implicitHeight: Math.max(1, col.implicitHeight)
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "oxide-toasts"

        Column {
            id: col
            width: parent.width
            spacing: 10
            move: Transition { NumberAnimation { properties: "y"; duration: Theme.normal; easing.type: Easing.OutCubic } }

            Repeater {
                model: ScriptModel { values: root.toasts.slice(0, root.maxToasts) }
                Item {
                    id: slot
                    required property var modelData
                    width: col.width
                    height: toast.height
                    Rectangle {
                        id: toast
                        readonly property var entry: slot.modelData
                        property bool here: false
                        readonly property bool gone: !entry || entry.leaving
                        Component.onCompleted: here = true

                        width: parent.width
                        height: Math.max(picture.height, texts.implicitHeight) + 24
                        radius: Theme.rBox
                        color: Theme.expressive ? Theme.surfaceHigh : Theme.surface
                        border.color: entry && entry.critical ? Theme.bad : (Theme.expressive ? "transparent" : Theme.line)
                        border.width: entry && entry.critical && Theme.expressive ? 2 : 1
                        // swipe it away to the right; a short swipe springs back
                        property real swipe: 0
                        opacity: !here || gone ? 0 : 1 - Math.min(0.7, Math.max(0, swipe) / 300)
                        x: gone ? (swipe > 0 ? width + 40 : 40) : !here ? (Theme.expressive ? 120 : 60) : swipe
                        Behavior on opacity { NumberAnimation { duration: Theme.normal } }
                        Behavior on x {
                            enabled: !drag.active
                            NumberAnimation { duration: Theme.expressive && !toast.gone ? Theme.spatial : Theme.slow; easing.type: Theme.expressive ? Easing.OutBack : Easing.BezierSpline; easing.overshoot: 1.0; easing.bezierCurve: Theme.curve }
                        }
                        DragHandler {
                            id: drag
                            target: null
                            xAxis.enabled: true; yAxis.enabled: false
                            onTranslationChanged: if (active) toast.swipe = Math.max(-20, translation.x)
                            onActiveChanged: if (!active) { if (toast.swipe > 90) root.close(toast.entry, false); else toast.swipe = 0; }
                        }
                        // it does not disappear under the pointer
                        HoverHandler { onHoveredChanged: if (toast.entry) toast.entry.held = hovered }
                        Component.onDestruction: if (entry) entry.held = false

                        MouseArea {
                            anchors.fill: parent
                            enabled: !toast.gone
                            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                            cursorShape: Qt.PointingHandCursor
                            onClicked: m => m.button === Qt.LeftButton ? root.activate(toast.entry) : root.close(toast.entry, false)
                        }

                        NotificationPicture { id: picture; x: 14; y: 12; entry: toast.entry }
                        // text from apps is plain text (Txt): no markup, no remote images
                        Column {
                            id: texts
                            x: picture.x + picture.width + 12; y: 12
                            width: parent.width - x - 14
                            spacing: 3
                            Txt { width: parent.width - 26; elide: Text.ElideRight; text: toast.entry ? toast.entry.appName : ""; color: Theme.muted; font.pixelSize: Theme.textSmall }
                            Txt { width: parent.width; wrapMode: Text.Wrap; maximumLineCount: 2; elide: Text.ElideRight; text: toast.entry ? toast.entry.summary : ""; color: Theme.text; font { pixelSize: Theme.textBody; weight: Font.DemiBold } }
                            Txt { visible: text !== ""; width: parent.width; wrapMode: Text.Wrap; maximumLineCount: 3; elide: Text.ElideRight; text: toast.entry ? toast.entry.body : ""; color: Theme.muted; font.pixelSize: Theme.textLabel }
                            NotificationProgress { visible: value >= 0; width: parent.width; value: toast.entry ? toast.entry.progress : -1 }
                            Flow {
                                visible: !!toast.entry && toast.entry.actions.length > 0
                                width: parent.width
                                spacing: 6
                                topPadding: 4
                                Repeater {
                                    model: toast.entry ? toast.entry.actions : []
                                    Chip {
                                        required property var modelData
                                        label: modelData.text
                                        onClicked: root.invoke(toast.entry, modelData.id)
                                    }
                                }
                            }
                        }
                        IconButton {
                            anchors { right: parent.right; top: parent.top; margins: 6 }
                            icon: "close"; iconSize: 14
                            tip: "Dismiss"
                            onClicked: root.close(toast.entry, false)
                        }
                    }
                }
            }
            // the rest waits in the list
            Rectangle {
                visible: root.toasts.length > root.maxToasts
                x: parent.width - width
                width: more.implicitWidth + 28; height: Theme.fit(32)
                radius: Theme.rField
                color: moreMouse.containsMouse ? Theme.raised : (Theme.expressive ? Theme.surfaceHigh : Theme.surface)
                border.color: Theme.expressive ? "transparent" : Theme.line
                Txt { id: more; anchors.centerIn: parent; text: "+" + (root.toasts.length - root.maxToasts) + " more"; color: Theme.text; font.pixelSize: Theme.textLabel }
                PressArea { id: moreMouse; tip: "Show all notifications"; onActivated: root.openCenter() }
            }
        }
    }
}
