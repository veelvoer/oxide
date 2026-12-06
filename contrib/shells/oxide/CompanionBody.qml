// The companion's body: a small pebble of oxidized metal with a pilot-light ember on a stalk and the four Oxide tiles on its
// chest. Drawn with plain shapes (no images), so it follows the theme and costs nothing while it is still.
//
// Mood: "idle" | "thinking" | "listening" | "working" | "happy" | "confused" | "sleeping". Everything that moves is a short
// animation started by an event (a blink, a breath, a glance, a hop): when nothing happens, nothing is drawn.
import QtQuick
import QtQuick.Shapes

Item {
    id: root
    property string mood: "idle"
    property bool speaking: false
    property real lookX: 0            // -1..1 where the eyes point (the pointer, a window)
    property real lookY: 0
    property real lean: 0             // -1..1 while it moves sideways
    property real unit: 1             // size factor
    property bool active: true        // false while it is away: nothing runs
    readonly property bool alive: visible && active
    readonly property bool asleep: mood === "sleeping"

    width: 120 * unit
    height: 132 * unit

    // ---- the mood as numbers; every one eases to its target
    readonly property var look: ({
        idle: [0, 0], thinking: [-0.55, -0.7], listening: [0, 0], working: [0, 0.55], happy: [0, 0], confused: [0.5, -0.2], sleeping: [0, 0.4]
    })
    property real eyeOpen: ({ idle: 1, thinking: 0.85, listening: 1.18, working: 0.6, happy: 1, confused: 1, sleeping: 0.06 })[mood]
    property real smileEyes: mood === "happy" ? 1 : 0
    property real mouthCurve: ({ idle: 0.65, thinking: 0, listening: 0.05, working: 0.15, happy: 1, confused: -0.55, sleeping: 0.1 })[mood]
    property real mouthOpen: mood === "listening" ? 0.5 : (mood === "happy" ? 0.25 : 0)
    property color ember: ({ idle: Theme.accentSoft, thinking: Theme.warn, listening: Theme.blue, working: Theme.accentSoft, happy: Theme.good, confused: Theme.warn, sleeping: Theme.muted })[mood]
    property real emberGlow: ({ idle: 0.55, thinking: 0.9, listening: 0.9, working: 0.8, happy: 1, confused: 0.7, sleeping: 0.12 })[mood]
    Behavior on eyeOpen { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on smileEyes { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on mouthCurve { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    Behavior on mouthOpen { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
    Behavior on emberGlow { NumberAnimation { duration: Theme.normal } }
    Behavior on ember { ColorAnimation { duration: Theme.normal } }

    // where the eyes look: the mood's own direction plus the pointer / glances
    property real gx: 0
    property real gy: 0
    readonly property real eyeX: Math.max(-1, Math.min(1, look[mood][0] + lookX + gx))
    readonly property real eyeY: Math.max(-1, Math.min(1, look[mood][1] + lookY + gy))
    Behavior on gx { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }
    Behavior on gy { NumberAnimation { duration: Theme.normal; easing.type: Easing.OutCubic } }

    // ---- life: blinks, breaths, glances (each a short animation on a timer; still frames in between)
    property real blink: 0
    property real breath: 0
    property real hop: 0              // 0..1 up and down
    property real wiggle: 0           // -1..1 a shake of the head
    function blinkNow() { blinkAnim.restart(); }
    function hopNow() { hopAnim.restart(); }
    function shake() { shakeAnim.restart(); }
    SequentialAnimation { id: blinkAnim
        NumberAnimation { target: root; property: "blink"; to: 1; duration: 70; easing.type: Easing.OutCubic }
        NumberAnimation { target: root; property: "blink"; to: 0; duration: 130; easing.type: Easing.OutCubic }
    }
    SequentialAnimation { id: hopAnim
        NumberAnimation { target: root; property: "hop"; to: 1; duration: 150; easing.type: Easing.OutCubic }
        NumberAnimation { target: root; property: "hop"; to: 0; duration: 360; easing.type: Easing.OutBounce }
    }
    SequentialAnimation { id: shakeAnim
        NumberAnimation { target: root; property: "wiggle"; to: 1; duration: 70 }
        NumberAnimation { target: root; property: "wiggle"; to: -1; duration: 110 }
        NumberAnimation { target: root; property: "wiggle"; to: 0.5; duration: 90 }
        NumberAnimation { target: root; property: "wiggle"; to: 0; duration: 100 }
    }
    SequentialAnimation { id: breathAnim
        NumberAnimation { target: root; property: "breath"; to: 1; duration: root.asleep ? 1500 : 900; easing.type: Easing.InOutSine }
        NumberAnimation { target: root; property: "breath"; to: 0; duration: root.asleep ? 1900 : 1100; easing.type: Easing.InOutSine }
    }
    Timer { interval: root.asleep ? 3400 : 3900; running: root.alive; repeat: true; onTriggered: breathAnim.restart() }
    Timer {
        interval: 2600 + Math.random() * 3200; running: root.alive && !root.asleep; repeat: true
        onTriggered: { root.blinkNow(); interval = 2200 + Math.random() * 4200; }
    }
    // a look to the side now and then, and back
    Timer {
        id: glance
        interval: 5200; running: root.alive && root.mood === "idle"; repeat: true
        onTriggered: {
            interval = 4500 + Math.random() * 6000;
            root.gx = (Math.random() - 0.5) * 1.3; root.gy = (Math.random() - 0.5) * 0.5;
            back.restart();
        }
    }
    Timer { id: back; interval: 1100; onTriggered: { root.gx = 0; root.gy = 0; } }
    // an ember that flickers: a quick random flare, only while it is awake
    property real flare: 0
    SequentialAnimation { id: flareAnim
        NumberAnimation { target: root; property: "flare"; to: 1; duration: 90 }
        NumberAnimation { target: root; property: "flare"; to: 0; duration: 380; easing.type: Easing.OutCubic }
    }
    Timer {
        interval: root.mood === "thinking" || root.mood === "working" ? 420 : 2800; running: root.alive && !root.asleep; repeat: true
        onTriggered: if (Math.random() < 0.7) flareAnim.restart()
    }
    onMoodChanged: {
        if (mood === "happy") hopNow();
        else if (mood === "confused") shake();
    }

    // ---- the rig: squash and stretch around the feet, a lean when it travels
    Item {
        id: rig
        width: 100 * root.unit; height: 112 * root.unit
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 2 * root.unit
        y: parent.height - height - 2 * root.unit - root.hop * 22 * root.unit + (root.asleep ? 5 * root.unit : 0)
        transform: [
            Scale {
                origin.x: rig.width / 2; origin.y: rig.height
                xScale: 1 + root.breath * 0.012 - root.hop * 0.05 + (root.asleep ? 0.03 : 0) + Math.abs(root.lean) * -0.04
                yScale: 1 + root.breath * 0.028 + root.hop * 0.09 - (root.asleep ? 0.05 : 0) + Math.abs(root.lean) * 0.03
            },
            Rotation { origin.x: rig.width / 2; origin.y: rig.height; angle: root.lean * 7 + root.wiggle * 5 + (root.mood === "confused" ? 7 : 0) + (root.asleep ? -5 : 0) }
        ]
        Behavior on y { enabled: false }

        // shadow
        Rectangle {
            x: rig.width / 2 - width / 2; y: rig.height - 5 * root.unit
            width: (64 - root.hop * 14) * root.unit; height: 9 * root.unit; radius: height / 2
            color: "#000000"; opacity: 0.22 - root.hop * 0.1
            transform: Translate { y: root.hop * 22 * root.unit }
        }
        // feet
        Repeater {
            model: 2
            Rectangle {
                required property int index
                width: 20 * root.unit; height: 10 * root.unit; radius: 5 * root.unit
                x: rig.width / 2 + (index === 0 ? -29 : 9) * root.unit
                y: rig.height - 14 * root.unit
                color: Qt.darker(Theme.accent, 1.9)
            }
        }
        // the ember on its stalk
        Rectangle { id: stalk
            width: 3 * root.unit; height: 15 * root.unit; radius: 1.5 * root.unit
            x: rig.width / 2 - width / 2 + 2 * root.unit + root.wiggle * 2; y: 2 * root.unit
            color: Qt.darker(Theme.accent, 1.5)
            transform: Rotation { origin.x: 1.5; origin.y: stalk.height; angle: 8 + root.breath * 3 - root.lean * 6 }
        }
        Item { id: emberTip
            x: stalk.x + 5 * root.unit; y: -4 * root.unit
            Rectangle { // glow
                width: 24 * root.unit; height: width; radius: width / 2; x: -width / 2; y: -height / 2 + 10 * root.unit
                color: root.ember; opacity: (root.emberGlow * 0.22 + root.flare * 0.2) * (1 + root.breath * 0.15)
            }
            Rectangle { // the flame itself
                width: (11 + root.flare * 3) * root.unit; height: width; radius: width / 2; x: -width / 2; y: -height / 2 + 10 * root.unit
                color: root.ember; opacity: 0.55 + root.emberGlow * 0.45
                Rectangle { anchors.centerIn: parent; width: parent.width * 0.45; height: width; radius: width / 2; color: "#fff6e8"; opacity: 0.8 * root.emberGlow }
            }
        }
        // the body
        Rectangle { id: shell
            width: 88 * root.unit; height: 78 * root.unit; radius: 32 * root.unit
            x: rig.width / 2 - width / 2; y: 18 * root.unit
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.lighter(Theme.accent, 1.18) }
                GradientStop { position: 1; color: Qt.darker(Theme.accent, 1.28) }
            }
            // the rim of light along the top
            Rectangle { x: 14 * root.unit; y: 5 * root.unit; width: 34 * root.unit; height: 8 * root.unit; radius: 4 * root.unit; color: "#ffffff"; opacity: 0.2; rotation: -8 }
            // seam: the plate the face sits in
            Rectangle {
                id: plate
                width: 66 * root.unit; height: 42 * root.unit; radius: 21 * root.unit
                x: parent.width / 2 - width / 2 + root.eyeX * 2 * root.unit; y: 12 * root.unit + root.eyeY * 1.5 * root.unit
                color: Qt.rgba(Theme.bg.r * 0.55, Theme.bg.g * 0.55, Theme.bg.b * 0.55, 0.94)
                // eyes
                Repeater {
                    model: 2
                    Item {
                        id: eye
                        required property int index
                        readonly property real wide: root.mood === "confused" ? (index === 0 ? 1.25 : 0.8) : 1
                        width: 11 * root.unit; height: 17 * root.unit
                        x: plate.width / 2 + (index === 0 ? -17 : 6) * root.unit + root.eyeX * 5 * root.unit
                        y: plate.height / 2 - height / 2 + root.eyeY * 4 * root.unit
                        Rectangle { // open eye
                            anchors.centerIn: parent
                            width: parent.width; height: Math.max(2.2 * root.unit, parent.height * root.eyeOpen * eye.wide * (1 - root.blink) * (1 - root.smileEyes))
                            radius: width / 2; color: "#fff1e2"; opacity: 1 - root.smileEyes
                            Rectangle { x: parent.width * 0.55; y: parent.height * 0.18; width: 3 * root.unit; height: width; radius: width / 2; color: "#ffffff"; opacity: 0.85; visible: parent.height > 8 * root.unit }
                        }
                        Shape { // happy eye: an arch
                            anchors.centerIn: parent; width: parent.width + 2; height: parent.height; opacity: root.smileEyes; visible: opacity > 0.01
                            ShapePath {
                                strokeColor: "#fff1e2"; strokeWidth: 3 * root.unit; fillColor: "transparent"; capStyle: ShapePath.RoundCap
                                startX: 1; startY: eye.height * 0.62
                                PathQuad { x: eye.width + 1; y: eye.height * 0.62; controlX: eye.width / 2 + 1; controlY: eye.height * 0.05 }
                            }
                        }
                    }
                }
                // mouth
                Shape {
                    id: mouth
                    x: plate.width / 2 - 8 * root.unit + root.eyeX * 3 * root.unit; y: plate.height - 15 * root.unit
                    width: 16 * root.unit; height: 10 * root.unit
                    readonly property real talk: root.speaking ? 0.5 + 0.5 * Math.abs(Math.sin(talkPhase)) : 0
                    property real talkPhase: 0
                    NumberAnimation on talkPhase { running: root.speaking; from: 0; to: 6.2832 * 3; duration: 900; loops: Animation.Infinite }
                    ShapePath {
                        strokeColor: "#fff1e2"; strokeWidth: 2.4 * root.unit; capStyle: ShapePath.RoundCap
                        fillColor: (root.mouthOpen + mouth.talk) > 0.2 ? Qt.rgba(0.35, 0.1, 0.06, 0.9) : "transparent"
                        startX: 1; startY: 3 * root.unit + (1 - root.mouthCurve) * 2 * root.unit
                        PathQuad {
                            x: mouth.width - 1; y: 3 * root.unit + (1 - root.mouthCurve) * 2 * root.unit
                            controlX: mouth.width / 2; controlY: 3 * root.unit + root.mouthCurve * 8 * root.unit + (root.mouthOpen + mouth.talk) * 6 * root.unit
                        }
                        PathQuad {
                            x: 1; y: 3 * root.unit + (1 - root.mouthCurve) * 2 * root.unit
                            controlX: mouth.width / 2; controlY: 3 * root.unit + (root.mouthOpen + mouth.talk) * 2 * root.unit + (root.mouthCurve > 0 ? 0 : root.mouthCurve * 3 * root.unit)
                        }
                    }
                }
            }
            // cheeks when happy
            Repeater {
                model: 2
                Rectangle {
                    required property int index
                    width: 10 * root.unit; height: 6 * root.unit; radius: 3 * root.unit
                    x: index === 0 ? 8 * root.unit : parent.width - 18 * root.unit; y: 54 * root.unit
                    color: "#ffb08a"; opacity: root.smileEyes * 0.55
                }
            }
            // the four Oxide tiles on the chest: they light up with the mood
            Grid {
                columns: 2; spacing: 2 * root.unit
                x: parent.width / 2 - width / 2; y: parent.height - 21 * root.unit
                Repeater {
                    model: 4
                    Rectangle {
                        required property int index
                        width: 5 * root.unit; height: 5 * root.unit; radius: 1.2 * root.unit
                        color: "#fff1e2"
                        opacity: root.asleep ? 0.18 : (root.mood === "working" || root.mood === "thinking" ? 0.35 + 0.65 * ((tilePhase + index) % 4 === 0 ? 1 : 0.15) : 0.5)
                        property int tilePhase: 0
                        Connections { target: tilesTick; function onTriggered() { parent.tilePhase = (parent.tilePhase + 1) % 4; } }
                    }
                }
            }
        }
    }
    // the tiles run round while it thinks or works (only then is there a timer)
    Timer { id: tilesTick; interval: root.mood === "working" ? 160 : 260; running: root.alive && (root.mood === "working" || root.mood === "thinking"); repeat: true }

    // ---- things around the body
    // thinking / working: three tiles orbit above the head
    Item {
        id: orbit
        visible: root.mood === "thinking" || root.mood === "working"
        x: root.width / 2; y: 20 * root.unit
        property real angle: 0
        NumberAnimation on angle { running: orbit.visible && root.alive; from: 0; to: 360; duration: root.mood === "working" ? 1100 : 2600; loops: Animation.Infinite }
        Repeater {
            model: 3
            Rectangle {
                required property int index
                readonly property real a: (orbit.angle + index * 120) * Math.PI / 180
                width: 6 * root.unit; height: width; radius: 1.5 * root.unit
                color: root.ember; opacity: 0.85
                x: Math.cos(a) * 30 * root.unit - width / 2 + 14 * root.unit; y: Math.sin(a) * 6 * root.unit - height / 2 - 4 * root.unit
                scale: 0.75 + 0.35 * Math.sin(a)
            }
        }
    }
    // listening: rings spread from the ember
    Repeater {
        model: 2
        Rectangle {
            id: ring
            required property int index
            visible: root.mood === "listening"
            width: 14 * root.unit; height: width; radius: width / 2; color: "transparent"
            border.color: Theme.blue; border.width: 1.6
            x: emberTip.x + rig.x + 6 * root.unit - width / 2; y: rig.y - 2 * root.unit - height / 2 + 14 * root.unit
            property real t: 0
            NumberAnimation on t { running: ring.visible && root.alive; from: 0; to: 1; duration: 1500; loops: Animation.Infinite; easing.type: Easing.OutCubic }
            opacity: (1 - t) * 0.8
            scale: 1 + t * 2.4 + index * 0.0
            Component.onCompleted: { if (index === 1) t = 0.5; }
        }
    }
    // sleeping: z z z drift up
    Repeater {
        model: 3
        Text {
            id: zed
            required property int index
            visible: root.asleep
            text: "z"; color: Theme.muted; font { family: Theme.sans; pixelSize: (11 + index * 3) * root.unit; weight: Font.DemiBold; italic: true }
            property real t: 0
            NumberAnimation on t { running: zed.visible && root.alive; from: 0; to: 1; duration: 3600; loops: Animation.Infinite }
            x: root.width * 0.66 + Math.sin((t + index / 3) * 6.28) * 5 * root.unit + ((t + index / 3) % 1) * 10 * root.unit
            y: root.height * 0.18 - ((t + index / 3) % 1) * 30 * root.unit
            opacity: Math.sin(((t + index / 3) % 1) * Math.PI) * 0.8
        }
    }
    // confused: a question mark
    Text {
        visible: root.mood === "confused"
        text: "?"; color: Theme.warn; font { family: Theme.sans; pixelSize: 22 * root.unit; weight: Font.Bold }
        x: root.width * 0.7; y: 0
        rotation: 12 + root.wiggle * 10
    }
    // happy: sparks
    Repeater {
        model: 4
        Rectangle {
            id: spark
            required property int index
            visible: root.mood === "happy" && t > 0 && t < 1
            width: 5 * root.unit; height: width; radius: 1.2 * root.unit; rotation: 45
            color: index % 2 ? Theme.good : Theme.accentSoft
            property real t: 0
            readonly property real dir: (index - 1.5) * 0.9
            x: root.width / 2 + Math.sin(dir) * (24 + t * 34) * root.unit; y: 34 * root.unit - Math.cos(dir * 0.6) * t * 40 * root.unit
            opacity: 1 - t
            Connections { target: root; function onMoodChanged() { if (root.mood === "happy") sparkAnim.restart(); } }
            NumberAnimation { id: sparkAnim; target: spark; property: "t"; from: 0.001; to: 1; duration: 700; easing.type: Easing.OutCubic }
        }
    }
}
