// Oxide default shell. Everything lives in this folder: edit freely, then restart the shell from
// Oxide Settings > Shell (or `oxide-ctl restart-shell`).
//
//   Theme.qml        colors, sizes, animation curve
//   OxideState.qml   live data from the compositor (workspaces, windows) + how to send actions
//   Bar.qml          the bar (Workspaces, Tray, clock, status cluster)
//   ControlCenter    quick settings         Calendar     month view
//   Notifications    toasts + history       Launcher     app launcher
//   LockScreen       lock screen (Super+N)
//   Screenshot       screenshot panel; ScreenCapture takes the picture or records
//   Clipboard        clipboard history       Wallpaper    desktop background
//   assistant.qml       the AI assistant (AIClient + AIPanel): its own program, started next to the shell, so it survives reloads
//
// Key binds (Oxide Settings > Shortcuts):  Super+Z quick settings, Super+D launcher, Super+A assistant, Super+/ every shortcut (Cheatsheet).
// They call `quickshell -p ~/.config/oxide/active-shell ipc call <target> <function>` (see IpcHandler below).
import Quickshell
import Quickshell.Io
import QtQuick
import Oxide

ShellRoot {
    id: root

    property bool controlShown: false
    property bool calendarShown: false
    property bool launcherShown: false
    property bool windowShown: false
    property bool clipboardShown: false
    property bool notifShown: false
    property bool shortcutsShown: false
    property bool screenshotShown: false
    // the console: the full-screen interface for a controller (the Guide button opens it)
    // "Oxide Console" session: the console is the whole desktop (no bar, programs open fullscreen)
    readonly property bool consoleSession: Quickshell.env("OXIDE_CONSOLE") === "1"
    property bool consoleShown: consoleSession
    property bool consoleSplashed: false      // the logo of a console session is shown once
    // opened by clicking in the bar (not by a key): the panel then closes once the pointer is away from it
    property bool openedByMouse: false

    property alias dnd: notifs.dnd
    readonly property alias notifications: notifs
    readonly property int notificationCount: notifs.count
    readonly property var recentNotifications: notifs.history.slice(0, 3)
    readonly property var allNotifications: notifs.history

    function closeMenus() { windowShown = false; controlShown = false; calendarShown = false; launcherShown = false; clipboardShown = false; notifShown = false; shortcutsShown = false; screenshotShown = false; }
    function toggleControl(mouse) { const v = !controlShown; closeMenus(); controlShown = v; openedByMouse = mouse === true; }
    function toggleCalendar(mouse) { const v = !calendarShown; closeMenus(); calendarShown = v; openedByMouse = mouse === true; }
    readonly property bool consoleHasWindows: OxideState.windows.some(w => w.workspace < 100 && w.app_id !== "" && w.app_id !== "oxide-console")
    function openConsole() { closeMenus(); consoleShown = true; }
    function closeConsole() { consoleShown = false; }
    // closed from inside (B, or an app was started): the compositor must know, the controller is the desktop's again
    function consoleDismissed() {
        // the console session has nothing behind the console: it stays (until a program is open)
        if (consoleSession && !consoleHasWindows) return; consoleShown = false; Quickshell.execDetached(["oxide-ctl", "dispatch", '{"type":"console_open","arg":false}']); }
    function toggleLauncher() { const v = !launcherShown; closeMenus(); launcherShown = v; }
    function toggleNotifications(mouse) { const v = !notifShown; closeMenus(); notifShown = v; openedByMouse = mouse === true; }
    function toggleWindow() { const v = !windowShown; closeMenus(); windowShown = v; }
    function toggleClipboard() { const v = !clipboardShown; closeMenus(); clipboardShown = v; }
    // the shortcut sheet (Super+/): every bind, searchable
    function toggleShortcuts() { const v = !shortcutsShown; closeMenus(); shortcutsShown = v; }
    // screenshots and recording (Shift+Print); while a delayed one counts down, the key cancels it
    function toggleScreenshot() { if (shots.countdown > 0) { shots.cancel(); return; } const v = !screenshotShown; closeMenus(); screenshotShown = v; }
    function clearNotifications() { notifs.clear(); }
    function dismissNotification(uid) { notifs.remove(uid); }

    Wallpaper { }
    LockScreen { id: lockScreen }
    LockEditor { id: lockEditor }
    // (loaded apart: a Quickshell built without polkit has no such module, the shell must start all the same)
    Loader { source: "Polkit.qml" }
    Switcher {}
    Notifications { id: notifs; centerOpen: root.notifShown; onOpenCenter: root.toggleNotifications(true) }
    ScreenCapture { id: shots; notifications: notifs }
    // remembers what you copy, for the clipboard panel (stops with the shell)
    Process { running: true; command: ["oxide-ctl", "clip", "watch"] }

    Variants {
        model: root.consoleSession ? [] : Quickshell.screens
        Bar {
            required property var modelData
            screen: modelData
            shell: root
        }
    }

    PopLoader { want: root.controlShown; component: Component { ControlCenter { shell: root; mouseOpened: root.openedByMouse; shown: root.controlShown; onDismissed: root.controlShown = false } } }
    PopLoader { want: root.calendarShown; component: Component { Calendar { mouseOpened: root.openedByMouse; shown: root.calendarShown; onDismissed: root.calendarShown = false } } }
    PopLoader { want: root.launcherShown; component: Component { Launcher { shown: root.launcherShown; onDismissed: root.launcherShown = false } } }
    PopLoader { want: root.notifShown; component: Component { NotificationCenter { shell: root; mouseOpened: root.openedByMouse; shown: root.notifShown; onDismissed: root.notifShown = false } } }
    PopLoader { want: root.consoleShown; component: Component { Console { shell: root; shown: root.consoleShown; onDismissed: root.consoleDismissed() } } }
    Loader { active: !root.consoleSession; sourceComponent: Hud {} }
    // window titles on the tabs of window groups (the compositor draws the strip, it cannot draw text)
    TabTitles {}
    ConfigError {}
    WhatsNew {}
    // first login: a one-time welcome card (never in the console session, never over the lock screen)
    Loader { active: !root.consoleSession; sourceComponent: Welcome { blocked: lockScreen.locked } }
    UpdateOffer {}
    ModHost {}
    PopLoader { want: root.windowShown; component: Component { WindowOptions { shown: root.windowShown; onDismissed: root.windowShown = false } } }
    PopLoader { want: root.clipboardShown; component: Component { Clipboard { shown: root.clipboardShown; onDismissed: root.clipboardShown = false } } }
    PopLoader { want: root.screenshotShown; component: Component { Screenshot { capture: shots; shown: root.screenshotShown; onDismissed: root.screenshotShown = false } } }
    PopLoader { want: root.shortcutsShown; component: Component { Cheatsheet { shown: root.shortcutsShown; onDismissed: root.shortcutsShown = false } } }

    // `quickshell ipc call shell toggleControl` etc.
    // key binds arrive straight from the compositor: no process has to start first
    Connections {
        target: OxideState
        // most names are functions of the root; lock and editLock exist only in the IPC handler below
        function onCall(name) {
            if (typeof root[name] === "function") root[name]();
            else if (name === "lock" || name === "editLock") shellIpc[name]();
        }
    }

    IpcHandler {
        id: shellIpc
        target: "shell"
        function toggleControl(): void { root.toggleControl(); }
        function toggleCalendar(): void { root.toggleCalendar(); }
        function toggleLauncher(): void { root.toggleLauncher(); }
        function toggleClipboard(): void { root.toggleClipboard(); }
        function toggleShortcuts(): void { root.toggleShortcuts(); }
        function toggleWindow(): void { root.toggleWindow(); }
        function toggleScreenshot(): void { root.toggleScreenshot(); }
        function toggleNotifications(): void { root.toggleNotifications(); }
        function closeMenus(): void { root.closeMenus(); }
        function openConsole(): void { root.openConsole(); }
        function closeConsole(): void { root.closeConsole(); }
        // the assistant's `music` tool: {do: play, items, index | shuffle, on | pause | next | previous | stop | resume | login}
        function music(cmd: string): void { let m; try { m = JSON.parse(cmd); } catch (e) { return; } Music.command(m); }
        function lock(): void { root.closeMenus(); lockScreen.lock(); }
        function unlock(): void { lockScreen.unlocked(); }
        function editLock(): void { root.closeMenus(); lockEditor.open(); }
    }
}
