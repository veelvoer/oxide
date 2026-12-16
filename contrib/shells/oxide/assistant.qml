// The assistant and the desktop companion, as a program of its own (a second Quickshell, started next to the shell: `quickshell -p <shell>/assistant.qml`).
// It does not reload when files change and a restart of the shell does not touch it, so you can ask it to change your
// Quickshell (or this shell) and it stays on screen, with the conversation, while the shell reloads.
// Key bind: `oxide-ctl ipc ai toggle` (Super+A); it starts this by itself when it is not running.
import Quickshell
import Quickshell.Io
import QtQuick
import Oxide

ShellRoot {
    id: root
    settings.watchFiles: false

    property bool shown: false
    function closeMenus() { Quickshell.execDetached(["oxide-ctl", "ipc", "shell", "closeMenus"]); }
    // Super+A: open it, or put the cursor back into the chat if it is open but you were elsewhere; closed by pressing it again
    function toggle() {
        if (shown && panel && !panel.inputFocused) { panel.refocus(); return; }
        shown = !shown;
        if (shown) closeMenus();
    }

    AIClient { id: aiClient }
    // the chat panel exists only while it is open (and a moment after): its window costs tens of megabytes
    readonly property var panel: panelLoader.item
    PopLoader { id: panelLoader; want: root.shown; component: Component { AIPanel { ai: aiClient; shown: root.shown; onDismissed: root.shown = false } } }
    // the desktop companion shares the assistant, so it lives here too: it stays when the shell reloads
    Companion { id: companion; ai: aiClient; onOpenChat: { root.shown = true; root.closeMenus(); } }

    IpcHandler {
        target: "ai"
        function toggle(): void { root.toggle(); }
        function open(): void { root.shown = true; root.closeMenus(); }
        function ask(text: string): void { root.shown = true; root.closeMenus(); aiClient.send(text); }
    }
}
