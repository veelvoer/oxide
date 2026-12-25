// Takes screenshots and records the screen for the panel (Screenshot.qml), which is closed by the time it happens: this part
// lives as long as the shell. Uses grim, slurp, wl-copy, wf-recorder and satty or swappy, whichever are installed.
// Also draws the small pill under the bar: the countdown of a delayed one, and "recording" with its stop button.
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import Oxide

Scope {
    id: root
    // where the outcome is told (Notifications.qml)
    required property var notifications

    // ---- what is installed (looked up each time the panel opens) ----
    property var tools: []
    property bool looked: false
    readonly property bool canShoot: tools.includes("grim")
    readonly property bool canPick: tools.includes("slurp")
    readonly property bool canCopy: tools.includes("wl-copy")
    // not wl-screenrec: it wants the picture in graphics memory, Oxide hands it out in shared memory only
    readonly property bool canRecord: tools.includes("wf-recorder")
    readonly property string editor: tools.includes("satty") ? "satty" : tools.includes("swappy") ? "swappy" : ""
    function look() { finder.running = true; }
    Process {
        id: finder
        command: ["sh", "-c", "for t in grim slurp wl-copy wf-recorder satty swappy; do command -v $t >/dev/null 2>&1 && echo $t; done; true"]
        stdout: StdioCollector { onStreamFinished: { root.tools = text.split("\n").filter(t => t !== ""); root.looked = true; } }
    }

    // ---- the last choices of the panel ----
    property string mode: "area"           // area, window, screen
    property string then: "both"           // copy, save, both, edit
    property int delay: 0                  // seconds
    property bool video: false

    // ---- one capture: choose the place, wait, take it ----
    property var job: null                 // {mode, then, video, screen, target}
    property int countdown: 0
    property bool recording: false
    property bool stopping: false
    property date started: new Date()
    property date now: new Date()
    readonly property bool busy: job !== null

    function start() {
        if (busy || recording) return;
        notifications.hideLocal("Screenshot");
        job = { "mode": mode, "then": then, "video": video, "delay": delay, "screen": OxideState.activeScreen.name, "target": [] };
        settle.restart();
    }
    function cancel() { settle.stop(); second.stop(); last.stop(); countdown = 0; job = null; if (picker.running) picker.signal(15); }
    function fail(what, why) {
        job = null;
        const line = (why || "").trim().split("\n").pop().slice(0, 200);
        notifications.local("Screenshot", what, line, "");
    }

    // the panel has to be off the screen first (it fades out)
    Timer { id: settle; interval: 450; onTriggered: root.choose() }

    // the windows that can be seen now, cut off at the edge of their screen: "x,y wxh"
    function windowBoxes() {
        const boxes = [];
        for (const w of OxideState.windows) {
            const o = OxideState.outputs.find(o => o.workspace === w.workspace);
            if (!o) continue;
            const g = w.target && w.target[2] > 0 ? w.target : w.geometry;
            const x = Math.max(o.x, g[0]), y = Math.max(o.y, g[1]);
            const r = Math.min(o.x + o.width, g[0] + g[2]), b = Math.min(o.y + o.height, g[1] + g[3]);
            if (r - x > 0 && b - y > 0) boxes.push({ "focused": w.focused, "box": x + "," + y + " " + (r - x) + "x" + (b - y) });
        }
        return boxes;
    }
    function hex(c, a) { const h = v => Math.round(v * 255).toString(16).padStart(2, "0"); return "#" + h(c.r) + h(c.g) + h(c.b) + a; }
    function choose() {
        if (!job) return;
        if (job.mode === "screen") { choice(["-o", job.screen]); return; }
        const look = ["-b", hex(Theme.bg, "66"), "-c", hex(Theme.accent, "ff"), "-s", "#00000000", "-w", "2"];
        if (job.mode === "area") { picker.input = ""; picker.command = ["slurp", "-d"].concat(look); picker.running = true; return; }
        const boxes = windowBoxes();
        if (boxes.length === 0) { fail("No window to capture", "There is no window on this workspace."); return; }
        // one window, or nothing to pick with: the focused one
        if (boxes.length === 1 || !canPick) { choice(["-g", (boxes.find(b => b.focused) || boxes[0]).box]); return; }
        picker.input = boxes.map(b => b.box).join("\n") + "\n";
        picker.command = ["slurp", "-r"].concat(look, ["-B", hex(Theme.bg, "66")]);
        picker.running = true;
    }
    Process {
        id: picker
        property string input: ""
        stdinEnabled: true
        onStarted: { if (input !== "") write(input); stdinEnabled = false; }
        stdout: StdioCollector { id: picked }
        onExited: code => {
            stdinEnabled = true;
            const box = picked.text.trim();
            // Escape: nothing happens, the clipboard keeps what it had
            if (!root.job) return;
            if (code !== 0 || !/^-?\d+,-?\d+ \d+x\d+$/.test(box)) { root.job = null; return; }
            root.choice(["-g", box]);
        }
    }
    function choice(target) {
        job.target = target;
        if (job.delay > 0) { countdown = job.delay; second.restart(); }
        else last.restart();
    }
    Timer { id: second; interval: 1000; repeat: true; onTriggered: { root.countdown--; if (root.countdown <= 0) { stop(); last.restart(); } } }
    // slurp or the countdown is still on the screen for a frame or two
    Timer { id: last; interval: 250; onTriggered: if (root.job.video) root.record(); else root.shoot() }

    // $1 $2: which part (grim's -g or -o), $3: copy, save, both or edit. Prints the file it leaves behind
    readonly property string folders: "folder() { d=$(xdg-user-dir $1 2>/dev/null); [ -n \"$d\" ] && [ \"${d%/}\" != \"$HOME\" ] || d=\"$HOME/$2\"; d=\"${d%/}/$3\"; mkdir -p \"$d\" && printf %s \"$d\"; }; "
    readonly property string shootScript: "umask 077; f=$(mktemp \"${XDG_RUNTIME_DIR:-/tmp}/oxide-shot-XXXXXX.png\") || exit 1; "
        + "grim $1 \"$2\" \"$f\" || { rm -f \"$f\"; exit 1; }; [ \"$3\" = edit ] && { echo \"$f\"; exit 0; }; out=''; "
        + "if [ \"$3\" != copy ]; then dir=$(folder PICTURES Pictures Screenshots) && out=\"$dir/Screenshot_$(date +%Y-%m-%d_%H-%M-%S_%N | cut -c1-23).png\" && cp \"$f\" \"$out\" || { rm -f \"$f\"; exit 1; }; fi; "
        + "if [ \"$3\" != save ]; then wl-copy -t image/png < \"$f\" >/dev/null 2>&1 || { rm -f \"$f\"; echo 'wl-copy could not copy it' >&2; exit 1; }; fi; "
        + "rm -f \"$f\"; echo \"$out\""
    readonly property string editScript: "dir=$(folder PICTURES Pictures Screenshots); if [ \"$1\" = satty ]; then satty --filename \"$2\" --output-filename \"$dir/Screenshot_$(date +%Y-%m-%d_%H-%M-%S).png\" --copy-command 'wl-copy -t image/png'; else swappy -f \"$2\"; fi; rm -f \"$2\""
    function shoot() {
        shooter.command = ["sh", "-c", folders + shootScript, "sh"].concat(job.target, [job.then]);
        shooter.running = true;
    }
    Process {
        id: shooter
        stdout: StdioCollector { id: shot }
        stderr: StdioCollector { id: shotError }
        onExited: code => {
            const job = root.job, file = shot.text.trim();
            if (code !== 0 || !job) { root.fail("No screenshot was taken", shotError.text); return; }
            root.job = null;
            if (job.then === "edit") { Quickshell.execDetached(["sh", "-c", root.folders + root.editScript, "sh", root.editor, file]); return; }
            root.notifications.local("Screenshot", job.then === "copy" ? "Screenshot copied" : job.then === "save" ? "Screenshot saved" : "Screenshot copied and saved",
                file !== "" ? file.replace(Quickshell.env("HOME"), "~") : "", file);
        }
    }

    // ---- recording ----
    function record() {
        recorder.said = "";
        recorder.command = ["sh", "-c", folders + "dir=$(folder VIDEOS Videos Recordings) || exit 1; f=\"$dir/Recording_$(date +%Y-%m-%d_%H-%M-%S).mp4\"; echo \"$f\"; exec wf-recorder $1 \"$2\" -f \"$f\"", "sh"].concat(job.target);
        recorder.file = "";
        started = now = new Date();
        recorder.running = true;
    }
    // it finishes the file when it is interrupted (as with Ctrl+C)
    function stopRecording() { if (!recording) return; stopping = true; recorder.signal(2); }
    Timer { interval: 10000; running: root.recording && root.stopping; onTriggered: recorder.signal(15) }
    Process {
        id: recorder
        property string file: ""
        property string said: ""
        stdout: SplitParser { onRead: line => { if (recorder.file === "") recorder.file = line; } }
        stderr: SplitParser { onRead: line => { if (line.trim() !== "") recorder.said = line; } }
        onStarted: { root.recording = true; root.job = null; }
        onExited: code => {
            const asked = root.stopping;
            root.recording = false; root.stopping = false; root.job = null;
            if (asked || code === 0) root.notifications.local("Screenshot", "Recording saved", file.replace(Quickshell.env("HOME"), "~"), file);
            else root.fail("The recording stopped", said);
        }
    }
    Component.onDestruction: if (recording) recorder.signal(2)
    Timer { interval: 1000; repeat: true; running: root.recording && !root.stopping; onTriggered: root.now = new Date() }
    readonly property string elapsed: {
        const s = Math.max(0, Math.floor((now - started) / 1000));
        return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
    }

    // ---- the pill ----
    LazyLoader {
        active: root.recording || root.countdown > 0
        PanelWindow {
            screen: OxideState.activeScreen
            anchors { top: true }
            margins { top: BarConfig.barSpace + 10 }
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "oxide-recording"
            color: "transparent"
            implicitWidth: pill.width
            implicitHeight: pill.height
            Rectangle {
                id: pill
                width: row.implicitWidth + 20; height: Theme.fit(44)
                radius: Theme.expressive ? height / 2 : Theme.rPop
                color: Theme.surface
                border.color: Theme.line
                Row {
                    id: row
                    anchors.centerIn: parent
                    spacing: 10
                    Rectangle {
                        visible: root.recording
                        anchors.verticalCenter: parent.verticalCenter
                        width: 10; height: 10; radius: 5
                        color: Theme.bad
                        SequentialAnimation on opacity {
                            running: root.recording && Theme.motionScale > 0
                            loops: Animation.Infinite
                            NumberAnimation { to: 0.35; duration: 700 }
                            NumberAnimation { to: 1; duration: 700 }
                        }
                    }
                    Txt {
                        anchors.verticalCenter: parent.verticalCenter
                        text: root.stopping ? "Saving" : root.recording ? "Recording" : (root.job && root.job.video ? "Recording in" : "Screenshot in")
                        font.pixelSize: Theme.textLabel
                    }
                    Txt {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.max(implicitWidth, Theme.fit(32))
                        text: root.recording ? root.elapsed : root.countdown + " s"
                        font { family: Theme.mono; pixelSize: Theme.textBody; weight: Font.Medium }
                    }
                    Chip {
                        enabled: !root.stopping
                        anchors.verticalCenter: parent.verticalCenter
                        icon: root.recording ? "stop-circle-outline" : "close"
                        label: root.recording ? "Stop" : "Cancel"
                        danger: true
                        onClicked: root.recording ? root.stopRecording() : root.cancel()
                    }
                }
            }
        }
    }
}
