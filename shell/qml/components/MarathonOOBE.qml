pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import QtQuick.Effects
import QtQuick.Shapes
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica
import "oobe"

// First-run setup: one beat at a time over the wallpaper, driven by the
// real nav bar. Back asks the beat first, then goes one beat back.
Item {
    id: oobeRoot

    // 0 Hello, 1 Get online, 2 Keep it private, 3 Unlock with a touch,
    // 4 Make it yours, 5 Easy to read, 6 Your Hub, 7 Off you go.
    property int beat: 0
    readonly property var beats: [hello, online, passcode, fingerprint, look, size, hub, finishBeat]
    readonly property bool lastBeat: beat === beats.length - 1
    // False when a PIN predates this run, e.g. after a restart mid-setup.
    property bool asksPasscode: true
    readonly property bool asksOnline: Network.wifiAvailable
    // Enrolment needs the PIN this run sets.
    readonly property bool asksFingerprint: asksPasscode && Security.hasFingerprintReader
    // E-paper shows paper, not the wallpaper.
    readonly property bool asksLook: !MColors.eink
    property bool leaving: false
    property real exitShrink: 0
    // 0 full screen, 1 at 45 %: the flick on the last beat, then the way out.
    readonly property real shrink: leaving ? exitShrink : (lastBeat && !MMotion.reduceMotion ? navBar.gestureProgress : 0)

    signal setupComplete

    // Get online only with Wi-Fi to join; Keep it private only while no PIN
    // exists: the first-run setter won't replace one. Unlock with a touch
    // only with a reader, and only until it has been left forwards.
    function skips(b) {
        return (b === online && !asksOnline) || (b === passcode && Security.hasQuickPIN) || (b === look && !asksLook) || (b === fingerprint && (!asksFingerprint || fingerprint.pin === ""));
    }

    function step(by) {
        let to = beat + by;
        while (skips(beats[to]))
            to += by;
        if (to >= 0 && to < beats.length)
            beat = to;
    }

    function advance() {
        step(1);
    }

    function next(from) {
        if (beats[beat] === from)
            advance();
    }

    function back() {
        if (leaving)
            return;
        const current = beats[beat];
        if (typeof current.handleBack === "function" && current.handleBack())
            return;
        step(-1);
    }

    function begin() {
        if (beat !== 0)
            return;
        HapticManager.light();
        advance();
    }

    // The home screen builds in behind setup as it goes; firstRunComplete,
    // set once it has gone, unloads it.
    function finish() {
        if (leaving)
            return;
        HapticManager.medium();
        exitShrink = shrink;
        leaving = true;
        setupComplete();
        exit.start();
    }

    // A tap on the bar: begins on Hello, goes home on the last beat.
    function pressBar() {
        if (lastBeat)
            finish();
        else
            begin();
    }

    anchors.fill: parent
    visible: !SettingsManagerCpp.firstRunComplete
    Component.onCompleted: asksPasscode = !Security.hasQuickPIN
    z: Constants.zIndexModalOverlay

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        preventStealing: true
        onPressed: function (mouse) {
            mouse.accepted = true;
        }
        onWheel: function (wheel) {
            wheel.accepted = true;
        }
    }

    // Everything but the bar, which stays under the finger.
    Item {
        id: surface

        objectName: "oobeSurface"
        width: parent.width
        height: parent.height
        y: -oobeRoot.shrink * height / 4
        scale: 1 - 0.55 * oobeRoot.shrink
        transformOrigin: Item.Bottom
        layer.enabled: oobeRoot.shrink > 0
        layer.effect: MultiEffect {
            maskEnabled: true
            maskSource: corners
            maskThresholdMin: 0.5
            maskSpreadAtMin: 1
        }

        WallpaperReveal {
            id: backdrop

            objectName: "oobeBackdrop"
            anchors.fill: parent
            visible: !MColors.eink
            // Detached from the setting: Make it yours drives it through reveal().
            Component.onCompleted: current = SettingsManagerCpp.wallpaperPath
        }

        Rectangle {
            objectName: "oobeScrim"
            anchors.fill: parent
            color: MColors.eink ? MColors.background : AmbienceService.light ? "white" : "black"
            opacity: MColors.eink ? 1 : AmbienceService.light ? 0.45 : 0.62
        }

        Shape {
            id: glow

            objectName: "oobeGlow"
            width: parent.width * 1.4
            height: width
            anchors.centerIn: parent
            anchors.verticalCenterOffset: -parent.height / 8
            visible: !MColors.eink
            opacity: 0.6
            // Software rendering repaints this large gradient for every opacity tick.
            // Keep its resting appearance without a perpetual CPU paint workload.
            readonly property bool motionEnabled: GraphicsInfo.api !== GraphicsInfo.Software && !MMotion.reduceMotion

            SequentialAnimation on opacity {
                running: glow.motionEnabled && MMotion.gate(oobeRoot.visible && oobeRoot.beat === 0 && !MMotion.reduceMotion)
                loops: Animation.Infinite
                onRunningChanged: {
                    if (running)
                        glowSettle.stop();
                    else
                        glowSettle.start();
                }

                NumberAnimation {
                    to: 1
                    duration: MMotion.ms(4000)
                    easing.type: Easing.InOutSine
                }
                NumberAnimation {
                    to: 0.6
                    duration: MMotion.ms(4000)
                    easing.type: Easing.InOutSine
                }
            }

            NumberAnimation {
                id: glowSettle

                target: glow
                property: "opacity"
                to: 0.6
                duration: glow.motionEnabled ? MMotion.durationFor("hero") : 0
                easing.type: Easing.InOutSine
            }

            ShapePath {
                strokeWidth: -1
                startX: 0
                startY: 0

                fillGradient: RadialGradient {
                    centerX: glow.width / 2
                    centerY: glow.height / 2
                    centerRadius: glow.width / 2
                    focalX: centerX
                    focalY: centerY

                    GradientStop {
                        position: 0
                        color: Silica.Theme.rgba(Silica.Theme.highlightColor, 0.5)
                    }
                    GradientStop {
                        position: 1
                        color: "transparent"
                    }
                }

                PathLine {
                    x: glow.width
                    y: 0
                }
                PathLine {
                    x: glow.width
                    y: glow.height
                }
                PathLine {
                    x: 0
                    y: glow.height
                }
                PathLine {
                    x: 0
                    y: 0
                }
            }
        }

        MarathonStatusBar {
            id: statusBar

            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            // Over the Hub's peek, which opens in this surface.
            z: 1
        }

        OobeProgress {
            id: progress

            objectName: "oobeProgress"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: statusBar.bottom
            height: implicitHeight
            visible: oobeRoot.beat >= 1 && oobeRoot.beat <= 6
            count: 6 - (oobeRoot.asksOnline ? 0 : 1) - (oobeRoot.asksPasscode ? 0 : 1) - (oobeRoot.asksFingerprint ? 0 : 1) - (oobeRoot.asksLook ? 0 : 1)
            current: oobeRoot.beat - (!oobeRoot.asksOnline && oobeRoot.beat > 1 ? 1 : 0) - (!oobeRoot.asksPasscode && oobeRoot.beat > 2 ? 1 : 0) - (!oobeRoot.asksFingerprint && oobeRoot.beat > 3 ? 1 : 0) - (!oobeRoot.asksLook && oobeRoot.beat > 4 ? 1 : 0)
        }

        Item {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: progress.bottom
            anchors.bottom: parent.bottom
            anchors.bottomMargin: navBar.height

            OobeHello {
                id: hello

                objectName: "oobeHello"
                anchors.fill: parent
                visible: oobeRoot.beat === 0
                onDone: oobeRoot.begin()
            }

            OobeOnline {
                id: online

                objectName: "oobeOnline"
                anchors.fill: parent
                visible: oobeRoot.beat === 1
                onDone: oobeRoot.next(online)
            }

            OobePasscode {
                id: passcode

                objectName: "oobePasscode"
                anchors.fill: parent
                visible: oobeRoot.beat === 2
                onDone: {
                    fingerprint.pin = passcode.enteredPin;
                    oobeRoot.next(passcode);
                }
            }

            OobeFingerprint {
                id: fingerprint

                objectName: "oobeFingerprint"
                anchors.fill: parent
                visible: oobeRoot.beat === 3
                onDone: oobeRoot.next(fingerprint)
            }

            OobeLook {
                id: look

                objectName: "oobeLook"
                anchors.fill: parent
                visible: oobeRoot.beat === 4
                onDone: oobeRoot.next(look)
                onWallpaperChosen: (previous, chosen, scenePos) => {
                    const p = backdrop.mapFromItem(null, scenePos.x, scenePos.y);
                    backdrop.reveal(previous, chosen, p.x, p.y);
                }
            }

            OobeSize {
                id: size

                objectName: "oobeSize"
                anchors.fill: parent
                visible: oobeRoot.beat === 5
                onDone: oobeRoot.next(size)
            }

            OobeHub {
                id: hub

                objectName: "oobeHub"
                anchors.fill: parent
                peekLayer: surface
                visible: oobeRoot.beat === 6
                onDone: oobeRoot.next(hub)
            }

            OobeFinish {
                id: finishBeat

                objectName: "oobeFinish"
                anchors.fill: parent
                visible: oobeRoot.beat === 7
                onDone: {
                    if (oobeRoot.lastBeat)
                        oobeRoot.finish();
                }
            }
        }
    }

    // The switcher card's corners, in the shrinking surface's pixels.
    Rectangle {
        id: corners

        width: surface.width
        height: surface.height
        radius: Silica.Theme.paddingMedium * oobeRoot.shrink / surface.scale
        visible: false
        layer.enabled: surface.layer.enabled
    }

    MarathonNavBar {
        id: navBar

        objectName: "oobeNavBar"
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        setupMode: true
        pillAction: {
            if (oobeRoot.beat === 0)
                //: Screen reader name of the bar on the first setup screen
                return qsTr("Begin setup");
            if (oobeRoot.lastBeat)
                //: Screen reader name of the bar on the last setup screen
                return qsTr("Go home");
            return "";
        }
        onShortSwipeUp: oobeRoot.begin()
        onLongSwipeUp: oobeRoot.begin()
        onMinimizeApp: {
            if (oobeRoot.lastBeat)
                oobeRoot.finish();
        }
        onMinimizeCancelled: {
            if (oobeRoot.beat === 0)
                ++hello.failedTries;
            else if (oobeRoot.lastBeat)
                ++finishBeat.failedTries;
        }
        onPillTapped: oobeRoot.pressBar()
        onSwipeLeft: oobeRoot.back()
    }

    // Reduce motion: a cross-fade, the surface left at full size.
    ParallelAnimation {
        id: exit

        readonly property int length: MMotion.reduceMotion ? MMotion.normal : MMotion.moderate

        onFinished: SettingsManagerCpp.firstRunComplete = true

        NumberAnimation {
            target: oobeRoot
            property: "exitShrink"
            to: MMotion.reduceMotion ? 0 : 1
            duration: MMotion.ms(exit.length)
            easing.type: Easing.OutCubic
        }
        NumberAnimation {
            target: oobeRoot
            property: "opacity"
            to: 0
            duration: MMotion.ms(exit.length)
            easing.type: Easing.OutCubic
        }
    }
}
