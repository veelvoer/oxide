// The lock screen's background: the desktop's picture (see Wallpaper.qml), blurred and a bit darker. Used by the lock screen
// and by the editor that arranges it. No picture (a color or the theme background): the theme's quiet gradient, darkened the same.
import Quickshell
import Quickshell.Io
import QtQuick
import QtQuick.Effects

Item {
    id: root
    property var opts: ({})
    readonly property string mode: { const m = opts.mode || "photo"; return (m === "scene1" || m === "scene2") ? "photo" : m; }
    readonly property string want: mode === "image" ? (opts.path || "") : mode === "photo" ? (opts.photo || "dolomites") + ".jpg" : ""
    readonly property var photoDirs: [Theme.dataDir + "/wallpapers", "/usr/local/share/oxide/wallpapers", "/usr/share/oxide/wallpapers"]
    property int candidate: 0
    onWantChanged: candidate = 0

    FileView {
        path: Theme.configDir + "/wallpaper.json"
        onLoaded: { try { root.opts = JSON.parse(text()); } catch (e) { root.opts = ({}); } }
    }

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: Theme.bg }
            GradientStop { position: 1; color: Qt.darker(Theme.bg, Theme.light ? 1.06 : 1.25) }
        }
    }
    Image {
        id: pic
        anchors.fill: parent
        visible: false
        asynchronous: true
        cache: false
        autoTransform: true
        // blurred anyway: half the size is plenty (and half the memory)
        sourceSize.width: Math.max(1, Math.round(root.width / 2))
        fillMode: Image.PreserveAspectCrop
        source: {
            if (root.want === "") return "";
            if (root.want.charAt(0) === "/") return "file://" + root.want;
            return "file://" + root.photoDirs[Math.min(root.candidate, root.photoDirs.length - 1)] + "/" + root.want;
        }
        onStatusChanged: if (status === Image.Error && root.want.charAt(0) !== "/" && root.candidate < root.photoDirs.length - 1) root.candidate++
    }
    MultiEffect {
        anchors.fill: parent
        source: pic
        visible: pic.status === Image.Ready
        opacity: visible ? 1 : 0
        blurEnabled: true
        blurMax: 48
        blur: 1.0
        autoPaddingEnabled: false
        saturation: -0.05
    }
    // a bit darker (a bit lighter in a light theme, so the text keeps its contrast)
    Rectangle { anchors.fill: parent; color: Theme.light ? "#ffffff" : "#000000"; opacity: Theme.light ? 0.30 : 0.42 }
}
