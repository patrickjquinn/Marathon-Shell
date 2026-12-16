// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

// Silica's Screen is qualified (S.Screen): which import an unqualified
// `Screen` names depends on the Qt version.
pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Sailfish.Silica 1.0 as S
import Marathon.Platform 1.0 as Platform
import MarathonApp.Camera 1.0

// The camera's controls over the viewfinder. On a tall screen they lie in
// bands above and below the 4:3 frame: one-tap toggles on top; the lenses
// on the frame's lower edge; photo and video, then the last capture, the
// shutter and the camera flip below it. On a wide window the bands are
// columns either side. The layout keeps still when the phone turns; the
// glyphs turn with it.
PinchArea {
    id: root

    property var captureView
    property var camera
    property Item focusArea
    property bool orientationTransitionRunning

    // What CaptureView and the app ask of an overlay.
    readonly property bool inButtonLayout: false
    readonly property bool topMenuOpen: zoomDial.open
    readonly property real settingsOpacity: 0
    function closeMenus() {
        zoomDial.open = false;
    }

    property int _recordingDuration: clock.enabled ? ((clock.time - _startTime) / 1000) : 0
    property int _recSecsRemaining: {
        const totalBitRate = (camera.videoRecorder.videoBitRate + camera.videoRecorder.audioBitRate) * 1.05;
        return Settings.storageMaxFileSize * 8 / totalBitRate - _recordingDuration;
    }
    property var _startTime: new Date()

    readonly property bool _photo: camera.captureMode === Camera.CaptureStillImage
    readonly property bool _recording: captureView.recording
    readonly property color _highlight: Theme.colorScheme == Theme.LightOnDark ? Theme.highlightColor : Theme.highlightFromColor(Theme.highlightColor, Theme.LightOnDark)
    readonly property color _discFill: Qt.rgba(0, 0, 0, 0.42)
    readonly property color _controlFill: Qt.rgba(1, 1, 1, 0.08)

    // How the phone is held: the glyphs turn by this, counter to it.
    readonly property int deviceOrientation: __silica_applicationwindow_instance.deviceOrientation
    readonly property int glyphRotation: {
        switch (deviceOrientation) {
        case Orientation.Landscape:
            return 90;
        case Orientation.LandscapeInverted:
            return -90;
        default:
            return 0;
        }
    }
    // Clockwise degrees the picture turns to stand as the phone is held.
    readonly property int pictureRotation: {
        switch (deviceOrientation) {
        case Orientation.Landscape:
            return 90;
        case Orientation.PortraitInverted:
            return 180;
        case Orientation.LandscapeInverted:
            return 270;
        default:
            return 0;
        }
    }

    function writeMetaData() {
        // The back camera's picture turns by the sensor's turn less the
        // phone's, the mirrored front camera's by their sum.
        captureView.captureOrientation = camera.position === Camera.FrontFace ? (720 + camera.orientation + pictureRotation) % 360 : (720 + camera.orientation - pictureRotation) % 360;
        camera.metaData.date = new Date();
        camera.metaData.gpsLatitude = undefined;
        camera.metaData.gpsLongitude = undefined;
        camera.metaData.gpsAltitude = undefined;
    }

    // Geometry. The frame is the viewfinder's picture, as CaptureView places it.
    readonly property bool wide: width > height * 1.3
    readonly property rect frame: captureView.frameRect
    readonly property real unit: captureView.unit
    readonly property real barSize: captureView.barSize
    // Below a 4:3 frame on a tall screen, so the shutter keeps still from
    // photo to video; a video's taller frame runs under it.
    readonly property real deckTop: wide ? 0 : Math.min(height - captureView.deckSize, barSize + width * 4 / 3)
    readonly property real shutterSize: captureView.shutterSize
    readonly property real sideSize: captureView.sideSize
    // The shutter's row, under photo and video; the last capture and the
    // flip halfway between it and the edges.
    readonly property point shutterCentre: wide ? Qt.point(width - barSize / 2 - unit * 2, height / 2) : Qt.point(width / 2, (deckTop + captureView.modeRowSize + height) / 2)
    readonly property real _sideX: (width - shutterSize) / 4
    readonly property rect thumbnailRect: wide ? Qt.rect(shutterCentre.x - sideSize / 2, height - unit * 3 - sideSize, sideSize, sideSize) : Qt.rect(_sideX - sideSize / 2, shutterCentre.y - sideSize / 2, sideSize, sideSize)

    width: captureView.width
    height: captureView.height
    opacity: 0

    // Toggles, lenses and modes go while a video records.
    property real _idleOpacity: _recording ? 0 : 1
    Behavior on _idleOpacity {
        FadeAnimation {}
    }

    // -- Pinch to zoom, across the lenses ------------------------------------

    // The back lenses by how near they see ([{deviceId, zoom}], widest first),
    // from their labels.
    readonly property var lenses: {
        const cameras = camera.backFacingCameras || [];
        const labels = Settings.backCameraLabels(cameras);
        const list = [];
        for (let i = 0; i < cameras.length && i < labels.length; ++i) {
            const zoom = parseFloat(labels[i]);
            if (zoom > 0)
                list.push({
                    deviceId: cameras[i].deviceId,
                    zoom: zoom
                });
        }
        return list.sort((a, b) => a.zoom - b.zoom);
    }
    readonly property var _lens: lenses.find(l => l.deviceId === camera.deviceId)
    readonly property bool lensesShown: lenses.length > 1 && !!_lens
    // The zoom shown, as the lens labels count it: 0.6 is the wide lens.
    readonly property real zoom: (_lens ? _lens.zoom : 1) * camera.digitalZoom
    readonly property real _minZoom: lensesShown ? lenses[0].zoom : 1
    readonly property real _maxZoom: (lensesShown ? lenses[lenses.length - 1].zoom : (_lens ? _lens.zoom : 1)) * camera.maximumDigitalZoom

    // Goes to a zoom, changing lens where another sees nearer without zooming.
    function zoomTo(target, animate) {
        target = Math.max(_minZoom, Math.min(_maxZoom, target));
        let lens = _lens;
        if (lensesShown) {
            lens = lenses[0];
            for (const l of lenses) {
                if (target >= l.zoom - 0.005)
                    lens = l;
            }
        }
        const base = lens ? lens.zoom : 1;
        if (lens && lens.deviceId !== camera.deviceId)
            selectLens(lens, target / base);
        else if (animate)
            zoomAnimation.start(target / base);
        else
            camera.digitalZoom = target / base;
    }

    function selectLens(lens, digital) {
        if (!captureView.viewfinder)
            return;
        const ratio = (lens.zoom * digital) / zoom;
        captureView.viewfinder.changeLens(ratio);
        captureView.pressFeedback();
        Settings.deviceId = lens.deviceId;
        camera.digitalZoom = digital;
    }

    property real _pinchStart: 1
    pinch.dragAxis: Pinch.NoDrag
    onPinchStarted: {
        _pinchStart = zoom;
        zoomDial.show();
    }
    onPinchUpdated: function (pinch) {
        if (!captureView.viewfinder.lensChanging)
            zoomTo(_pinchStart * pinch.scale, false);
        zoomDial.show();
    }

    NumberAnimation {
        id: zoomAnimation

        function start(to) {
            stop();
            zoomAnimation.to = to;
            restart();
        }
        target: root.camera
        property: "digitalZoom"
        duration: Theme.reduceMotion ? 0 : 220
        easing.type: Easing.OutCubic
    }

    Level {
        id: level

        active: Settings.global.viewfinderGrid !== "none" && root.captureView.effectiveActive
    }

    // A light tick under the finger, where the phone can give one.
    function haptic() {
        captureView.pressFeedback();
    }

    // -- Tap: focus and exposure; hold: lock them ----------------------------

    readonly property bool _focusable: captureView.cameraAllowed && camera.cameraStatus === Camera.ActiveStatus
    property point _ringAt
    property bool _ringShown
    property bool locked
    // Exposure compensation while a drag changes it.
    property real _evAtPress

    function _frameUv(x, y) {
        return Qt.point((x - frame.x) / frame.width, (y - frame.y) / frame.height);
    }

    function focusAt(x, y, lock) {
        const uv = _frameUv(x, y);
        if (uv.x < 0 || uv.x > 1 || uv.y < 0 || uv.y > 1)
            return;
        const p = camera.frameAt(uv.x, uv.y);
        _ringAt = Qt.point(x, y);
        _ringShown = true;
        ring.pulse();
        // Held by the tap: a photo no longer hands focus back to the whole frame.
        captureView.tapFocusActive = true;
        camera.controller.exposureCompensation = 0;
        camera.controller.exposureLocked = false;
        if (camera.controller.exposureSupported)
            camera.controller.meterAt(p.x, p.y);
        if (camera.controller.focusSupported) {
            camera.focus.customFocusPoint = p;
            camera.controller.focusOnPoint(p.x, p.y);
        }
        locked = lock;
        if (lock) {
            captureView.pressFeedback();
            lockTimer.restart();
            ringTimer.stop();
        } else {
            lockTimer.stop();
            ringTimer.restart();
        }
    }

    function resetFocus() {
        lockTimer.stop();
        ringTimer.stop();
        _ringShown = false;
        locked = false;
        captureView.tapFocusActive = false;
        camera.controller.exposureLocked = false;
        camera.controller.exposureCompensation = 0;
        camera.controller.meterWholeFrame();
        camera.controller.unlockFocus();
    }

    // The metering settles, then the exposure holds.
    Timer {
        id: lockTimer

        interval: 900
        onTriggered: {
            if (root.camera.controller.exposureLockSupported)
                root.camera.controller.exposureLocked = true;
        }
    }
    // Back to the whole frame after a while, as the scene will have changed.
    Timer {
        id: ringTimer

        interval: 6000
        onTriggered: root.resetFocus()
    }

    Connections {
        target: root.camera.controller
        function onViewfinderCameraIdChanged() {
            root.resetFocus();
        }
    }
    Connections {
        target: root.captureView
        function onEffectiveActiveChanged() {
            if (!root.captureView.effectiveActive) {
                root.resetFocus();
                root.closeMenus();
            }
        }
    }

    MouseArea {
        id: viewfinderArea

        property real pressY
        property bool adjusting

        anchors.fill: parent
        enabled: !root._recording || root._focusable
        pressAndHoldInterval: 550

        onPressed: function (mouse) {
            pressY = mouse.y;
            adjusting = false;
            root._evAtPress = root.camera.controller.exposureCompensation;
        }
        onPositionChanged: function (mouse) {
            // Up and down after a tap: brighter and darker.
            if (!root._ringShown || !root.camera.controller.exposureSupported)
                return;
            if (!adjusting && Math.abs(mouse.y - pressY) > Theme.startDragDistance) {
                adjusting = true;
                ringTimer.stop();
            }
            if (adjusting)
                root.camera.controller.exposureCompensation = root._evAtPress - (mouse.y - pressY) / (root.frame.height / 3);
        }
        onReleased: {
            if (adjusting && !root.locked)
                ringTimer.restart();
        }
        onClicked: function (mouse) {
            if (adjusting)
                return;
            if (zoomDial.open) {
                zoomDial.open = false;
                return;
            }
            if (root._focusable)
                root.focusAt(mouse.x, mouse.y, false);
        }
        onPressAndHold: function (mouse) {
            if (!adjusting && root._focusable)
                root.focusAt(mouse.x, mouse.y, true);
        }
    }

    // -- On the frame ---------------------------------------------------------

    Item {
        id: frameItem

        x: root.frame.x
        y: root.frame.y
        width: root.frame.width
        height: root.frame.height

        // Thirds.
        Repeater {
            model: Settings.global.viewfinderGrid !== "none" && root.camera.cameraStatus === Camera.ActiveStatus ? 4 : 0
            Rectangle {
                required property int index
                readonly property bool across: index < 2
                x: across ? 0 : Math.round(frameItem.width * (index - 1) / 3)
                y: across ? Math.round(frameItem.height * (index + 1) / 3) : 0
                width: across ? frameItem.width : Math.max(1, Math.round(Theme.pixelRatio))
                height: across ? Math.max(1, Math.round(Theme.pixelRatio)) : frameItem.height
                color: Qt.rgba(1, 1, 1, 0.35)
            }
        }

        // The horizon, with the grid, near level: the middle of the line
        // leans as the phone does, and lights when it is level.
        Item {
            id: horizon

            // The lean from how the phone is held, -180..180.
            readonly property real lean: ((level.roll + root.glyphRotation + 540) % 360) - 180
            readonly property bool atLevel: Math.abs(lean) < 1
            readonly property color tint: atLevel ? root._highlight : Theme.lightPrimaryColor

            anchors.centerIn: parent
            width: root.unit * 14
            height: Math.max(2, Math.round(root.unit * 0.2))
            rotation: root.glyphRotation
            visible: level.active && level.available && !level.flat && Math.abs(lean) < 12 && root.camera.cameraStatus === Camera.ActiveStatus
            onAtLevelChanged: {
                if (atLevel && visible)
                    root.haptic();
            }

            Rectangle {
                width: parent.width * 0.22
                height: parent.height
                color: horizon.tint
            }
            Rectangle {
                anchors.right: parent.right
                width: parent.width * 0.22
                height: parent.height
                color: horizon.tint
            }
            Rectangle {
                anchors.centerIn: parent
                width: parent.width * 0.44
                height: parent.height
                color: horizon.tint
                rotation: -horizon.lean
            }
        }

        // AE/AF lock, at the top of the frame.
        Rectangle {
            objectName: "lockTag"

            anchors.horizontalCenter: parent.horizontalCenter
            y: root.unit * 2
            width: lockLabel.implicitWidth + root.unit * 2
            height: lockLabel.implicitHeight + root.unit * 0.6
            radius: root.unit * 0.3
            color: root._highlight
            opacity: root.locked ? 1 : 0
            visible: opacity > 0
            rotation: root.glyphRotation
            Behavior on opacity {
                FadeAnimation {}
            }

            Label {
                id: lockLabel

                anchors.centerIn: parent
                //: The exposure and focus are held where they are
                text: root.camera.controller.focusSupported ? qsTr("AE/AF LOCK") : qsTr("AE LOCK")
                color: "black"
                font.pixelSize: root.captureView.labelSize
                font.letterSpacing: root.unit * 0.2
            }
        }

        // A Wi-Fi join code in view: Settings offers to join its network.
        Rectangle {
            objectName: "wifiCodeChip"

            anchors.horizontalCenter: parent.horizontalCenter
            // Under the lock tag, and under the top band where the frame runs beneath it.
            y: Math.max(0, (root.wide ? 0 : root.barSize) - root.frame.y) + root.unit * 7
            width: Math.min(wifiLabel.implicitWidth, (root.glyphRotation === 0 ? parent.width : parent.height) - root.unit * 8) + root.unit * 4
            height: Math.max(root.unit * 6, wifiLabel.implicitHeight + root.unit * 2)
            radius: height / 2
            color: wifiArea.pressed ? Qt.darker(root._highlight, 1.2) : root._highlight
            opacity: wifiCode.ssid !== "" && !root._recording ? 1 : 0
            visible: opacity > 0
            rotation: root.glyphRotation
            Behavior on opacity {
                FadeAnimation {}
            }

            Platform.WifiCode {
                id: wifiCode

                text: root.camera.controller.wifiCode
            }

            Label {
                id: wifiLabel

                anchors.centerIn: parent
                width: parent.width - root.unit * 4
                //: %1 is the network's name, read from a QR code
                text: qsTr("Join Wi-Fi network “%1”").arg(wifiCode.ssid)
                truncationMode: TruncationMode.Fade
                horizontalAlignment: Text.AlignHCenter
                color: "black"
                font.pixelSize: root.captureView.labelSize
            }

            MouseArea {
                id: wifiArea

                anchors.fill: parent
                onClicked: Platform.Navigation.launchAppWithRoute("settings", "wifi", JSON.stringify({
                    code: root.camera.controller.wifiCode
                }))
            }
        }

        // Lenses, on the frame's lower edge.
        Row {
            id: lensRow

            objectName: "lensSwitch"
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.min(parent.height, root.deckTop - root.frame.y) - height - root.unit * 2
            visible: root.lensesShown
            // Under the dial while it shows; still there, so a drag that
            // opened the dial keeps going.
            opacity: zoomDial.open ? 0 : root._idleOpacity

            Repeater {
                model: root.lensesShown ? root.lenses : []

                Item {
                    id: lens

                    required property var modelData
                    readonly property bool current: modelData.deviceId === root.camera.deviceId
                    readonly property real side: current ? root.unit * 7 : root.unit * 6

                    width: root.unit * 8
                    height: root.unit * 8

                    Rectangle {
                        anchors.centerIn: parent
                        width: lens.side
                        height: width
                        radius: width / 2
                        color: root._discFill
                        Behavior on width {
                            NumberAnimation {
                                duration: Theme.reduceMotion ? 0 : 160
                                easing.type: Easing.OutCubic
                            }
                        }
                    }

                    Label {
                        anchors.centerIn: parent
                        rotation: root.glyphRotation
                        text: lens.current ? root.multiplier(root.zoom) : root.number(lens.modelData.zoom)
                        color: lens.current || lensArea.pressed ? root._highlight : Theme.lightPrimaryColor
                        font.pixelSize: lens.current ? Math.round(root.unit * 2.8) : root.captureView.labelSize
                        font.weight: Font.DemiBold
                        Behavior on rotation {
                            RotationAnimation {
                                direction: RotationAnimation.Shortest
                                duration: Theme.reduceMotion ? 0 : 250
                            }
                        }
                    }

                    MouseArea {
                        id: lensArea

                        anchors.fill: parent
                        enabled: root.camera.cameraStatus === Camera.ActiveStatus
                        // A sideways drag here zooms; the pager keeps off it.
                        preventStealing: true
                        // A drag along the lenses turns the dial.
                        property real pressX
                        property bool dragging
                        onPressed: function (mouse) {
                            pressX = mouse.x;
                            dragging = false;
                        }
                        onPositionChanged: function (mouse) {
                            if (!dragging && Math.abs(mouse.x - pressX) > Theme.startDragDistance) {
                                dragging = true;
                                pressX = mouse.x;
                                zoomDial.beginDrag();
                            }
                            if (dragging)
                                zoomDial.dragTo(mouse.x - pressX);
                        }
                        onReleased: {
                            if (dragging)
                                zoomDial.endDrag();
                        }
                        onCanceled: {
                            if (dragging)
                                zoomDial.endDrag();
                        }
                        onClicked: {
                            if (dragging)
                                return;
                            if (!lens.current)
                                root.selectLens(lens.modelData, 1);
                            else if (root.camera.digitalZoom > 1.01)
                                zoomAnimation.start(1);
                        }
                        onPressAndHold: {
                            if (!dragging)
                                zoomDial.show();
                        }
                    }
                }
            }
        }

        ZoomDial {
            id: zoomDial

            anchors.left: parent.left
            anchors.right: parent.right
            y: lensRow.y + lensRow.height - height
            unit: root.unit
            minimum: root._minZoom
            maximum: root._maxZoom
            value: root.zoom
            stops: root.lenses.map(l => l.zoom)
            highlightColor: root._highlight
            labelRotation: root.glyphRotation
            label: root.multiplier(root.zoom)
            onMoved: function (value) {
                root.zoomTo(value, false);
            }
            onDetent: root.captureView.pressFeedback()
        }
    }

    // The focus ring, and the exposure track beside it.
    FocusRing {
        id: ring

        x: root._ringAt.x - width / 2
        y: root._ringAt.y - height / 2
        shown: root._ringShown
        focusing: root.camera.controller.focusState === CameraController.FocusSearching
        // Without a focus motor, lit at once: the exposure is all it sets.
        focused: !root.camera.controller.focusSupported || root.camera.controller.focusState === CameraController.FocusLocked || root.locked
        unit: root.unit
        glyphSize: root.captureView.glyphSize
        color: root._highlight
        exposure: root.camera.controller.exposureCompensation
        exposureAvailable: root.camera.controller.exposureSupported
        showExposure: viewfinderArea.adjusting || root.camera.controller.exposureCompensation !== 0
        // The track goes on the side with room.
        trackOnLeft: root._ringAt.x > root.width - root.unit * 13
    }

    // Flat shade under the bands where the picture runs beneath them (a
    // video's taller frame, or a screen too short for bands of their own).
    Rectangle {
        z: -1
        visible: !root.wide && root.frame.y < root.barSize - 1
        width: root.width
        height: root.barSize
        color: Qt.rgba(0, 0, 0, 0.35)
        opacity: root._idleOpacity
    }
    Rectangle {
        z: -1
        visible: !root.wide && root.frame.y + root.frame.height > root.deckTop + 1
        y: root.deckTop
        width: root.width
        height: root.height - y
        color: Qt.rgba(0, 0, 0, 0.35)
    }

    // -- Above the frame ------------------------------------------------------

    Item {
        id: topBar

        width: root.wide ? root.barSize : root.width
        height: root.wide ? root.height : root.barSize
        opacity: root._idleOpacity
        visible: opacity > 0

        Grid {
            // The flash only where there is one.
            readonly property bool flash: CameraConfigs.supportedFlashModes.length > 1
            readonly property int count: flash ? 4 : 3
            readonly property real cell: root.wide ? (parent.height - 4 * root.unit) / count : (parent.width - 2 * Theme.horizontalPageMargin) / count

            anchors.centerIn: parent
            columns: root.wide ? 1 : count
            rows: root.wide ? count : 1

            ToggleGlyph {
                objectName: "flashToggle"
                width: root.wide ? root.barSize : parent.cell
                height: root.wide ? parent.cell : root.barSize
                visible: parent.flash
                source: Settings.flashIcon(Settings.mode.flash)
                lit: Settings.mode.flash === Camera.FlashOn || Settings.mode.flash === Camera.FlashTorch
                glyphRotation: root.glyphRotation
                glyphSize: root.captureView.glyphSize
                highlightColor: root._highlight
                onClicked: {
                    const modes = CameraConfigs.supportedFlashModes;
                    Settings.mode.flash = modes[(modes.indexOf(Settings.mode.flash) + 1) % modes.length];
                }
            }

            ToggleGlyph {
                objectName: "timerToggle"
                width: root.wide ? root.barSize : parent.cell
                height: root.wide ? parent.cell : root.barSize
                source: Settings.timerIcon(Settings.mode.timer)
                lit: Settings.mode.timer > 0
                //: A timer delay in seconds, short
                note: Settings.mode.timer > 0 ? qsTr("%1s").arg(Settings.mode.timer) : ""
                glyphRotation: root.glyphRotation
                glyphSize: root.captureView.glyphSize
                highlightColor: root._highlight
                onClicked: {
                    const delays = [0, 3, 10];
                    Settings.mode.timer = delays[(delays.indexOf(Settings.mode.timer) + 1) % delays.length];
                }
            }

            ToggleGlyph {
                objectName: "ratioToggle"
                width: root.wide ? root.barSize : parent.cell
                height: root.wide ? parent.cell : root.barSize
                // Photos only: video takes the camera's shape.
                enabled: root._photo
                opacity: enabled ? 1 : 0.35
                //: Photo aspect ratios, short
                text: Settings.aspectRatio === CameraConfigs.AspectRatio_1_1 ? qsTr("1:1") : Settings.aspectRatio === CameraConfigs.AspectRatio_16_9 ? qsTr("16:9") : qsTr("4:3")
                glyphRotation: root.glyphRotation
                glyphSize: root.captureView.glyphSize
                highlightColor: root._highlight
                onClicked: Settings.mode.aspectRatio = Settings.aspectRatio === CameraConfigs.AspectRatio_1_1 ? CameraConfigs.AspectRatio_4_3 : CameraConfigs.AspectRatio_1_1
            }

            ToggleGlyph {
                objectName: "gridToggle"
                width: root.wide ? root.barSize : parent.cell
                height: root.wide ? parent.cell : root.barSize
                source: "image://theme/icon-camera-grid-thirds"
                lit: Settings.global.viewfinderGrid !== "none"
                glyphRotation: root.glyphRotation
                glyphSize: root.captureView.glyphSize
                highlightColor: root._highlight
                onClicked: Settings.global.viewfinderGrid = Settings.global.viewfinderGrid === "none" ? "thirds" : "none"
            }
        }
    }

    // How long the video runs: a red dot and digits that keep their width.
    Row {
        id: timerLabel

        anchors.horizontalCenter: root.wide ? undefined : parent.horizontalCenter
        x: root.wide ? root.unit * 2 : 0
        y: (root.barSize - height) / 2
        spacing: root.unit
        opacity: root._recording ? 1 : 0
        visible: opacity > 0
        Behavior on opacity {
            FadeAnimator {}
        }

        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: Math.round(root.unit * 1.2)
            height: width
            radius: width / 2
            color: Theme.errorColor

            SequentialAnimation on opacity {
                running: root._recording && !Theme.reduceMotion
                loops: Animation.Infinite
                alwaysRunToEnd: true
                NumberAnimation {
                    to: 0.25
                    duration: Theme.reduceMotion ? 0 : 600
                    easing.type: Easing.InOutSine
                }
                NumberAnimation {
                    to: 1
                    duration: Theme.reduceMotion ? 0 : 600
                    easing.type: Easing.InOutSine
                }
            }
        }

        Label {
            text: Format.formatDuration(root._recordingDuration, root._recordingDuration >= 3600 ? Formatter.DurationLong : Formatter.DurationShort)
            font.pixelSize: Math.round(root.unit * 3.2)
            font.features: {
                "tnum": 1
            }
            color: Theme.lightPrimaryColor
        }
    }

    Label {
        anchors.horizontalCenter: timerLabel.horizontalCenter
        anchors.top: timerLabel.bottom
        visible: opacity > 0
        opacity: {
            if (root._recording)
                return root._recSecsRemaining < 300 || (root._recordingDuration > 120 && root._recSecsRemaining < 3600) ? 1 : 0;
            return !root._photo && root._recSecsRemaining < 300 ? 1 : 0;
        }
        text: {
            if (root._recording)
                return root._recSecsRemaining >= 60 ? qsTr("Recording stops in %n min", "", Math.floor(root._recSecsRemaining / 60)) : qsTr("Recording stops in %n sec", "", root._recSecsRemaining);
            return root._recSecsRemaining <= 0 ? qsTr("Storage full") : qsTr("%n min estimated recording time left", "", Math.floor(root._recSecsRemaining / 60));
        }
        font.pixelSize: root.captureView.labelSize
        color: Theme.lightPrimaryColor
    }

    // Nemo.Time's WallClock is not on Keel; a one-second timer does here.
    Timer {
        id: clock

        property bool enabled: root.camera.videoRecorder.recorderState == CameraRecorder.RecordingState
        property date time: new Date()

        interval: 1000
        repeat: true
        running: enabled
        onTriggered: time = new Date()
        onEnabledChanged: {
            if (enabled) {
                time = new Date();
                root._startTime = time;
            }
        }
        onTimeChanged: {
            if (enabled && root._recSecsRemaining <= 0)
                root.camera.videoRecorder.stop();
        }
    }

    // The timed photo's countdown, large in the middle of the frame.
    Label {
        anchors.centerIn: frameItem
        visible: root.captureView.countingDown
        text: Math.floor(root.captureView._captureCountdown + 1)
        opacity: root.captureView._captureCountdown % 1
        rotation: root.glyphRotation
        color: Theme.lightPrimaryColor
        font.pixelSize: Math.round(root.unit * 16)
        font.weight: Font.ExtraLight
    }

    // -- Below the frame ------------------------------------------------------

    // Photo and video, in small spaced capitals; a tap or a sideways swipe
    // switches.
    Item {
        id: modeRow

        x: root.wide ? root.shutterCentre.x - width / 2 : 0
        y: root.wide ? root.shutterCentre.y - root.shutterSize / 2 - height - root.unit * 2 : root.deckTop
        width: root.wide ? modes.width : root.width
        height: root.wide ? modes.height : root.captureView.modeRowSize
        opacity: root._idleOpacity
        visible: opacity > 0 && CameraConfigs.supportedVideoResolutions.length > 0

        Grid {
            id: modes

            anchors.centerIn: parent
            columns: root.wide ? 1 : 2
            columnSpacing: root.unit
            horizontalItemAlignment: Grid.AlignHCenter

            Repeater {
                model: ["image", "video"]

                Label {
                    id: modeLabel

                    required property string modelData

                    objectName: modelData + "Mode"
                    readonly property bool current: Settings.global.captureMode === modelData
                    //: Capture modes, as small capitals under the viewfinder
                    text: modelData === "image" ? qsTr("PHOTO") : qsTr("VIDEO")
                    // The whole row's height takes the tap.
                    height: root.captureView.modeRowSize
                    leftPadding: root.unit * 1.5
                    rightPadding: root.unit * 1.5
                    color: current ? root._highlight : Theme.secondaryColor
                    font.pixelSize: root.captureView.labelSize
                    font.letterSpacing: root.unit * 0.3
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter

                    MouseArea {
                        anchors.fill: parent
                        enabled: !root._recording && !root.captureView.captureBusy
                        onClicked: root.setMode(modeLabel.modelData)
                    }
                }
            }
        }

        MouseArea {
            anchors.fill: parent
            z: -1
            enabled: !root._recording && !root.wide
            property real pressX
            onPressed: function (mouse) {
                pressX = mouse.x;
            }
            onReleased: function (mouse) {
                if (Math.abs(mouse.x - pressX) > Theme.startDragDistance * 2)
                    root.setMode(mouse.x < pressX ? "video" : "image");
            }
        }
    }

    function setMode(mode) {
        if (Settings.global.captureMode === mode || captureView.captureBusy)
            return;
        captureView.viewfinder.changeLens(1);
        captureView.pressFeedback();
        Settings.global.captureMode = mode;
    }

    // The last capture: a tap opens the gallery.
    Item {
        id: thumbnail

        objectName: "cameraRoll"
        x: root.thumbnailRect.x
        y: root.thumbnailRect.y
        width: root.thumbnailRect.width
        height: root.thumbnailRect.height
        opacity: root._idleOpacity
        visible: opacity > 0

        Rectangle {
            anchors.fill: parent
            radius: root.unit * 0.5
            color: root._controlFill
        }

        Image {
            id: thumbnailImage

            anchors.fill: parent
            rotation: root.glyphRotation
            source: root.captureView.lastCapture
            sourceSize.width: width
            sourceSize.height: height
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            cache: false
            Behavior on rotation {
                RotationAnimation {
                    direction: RotationAnimation.Shortest
                    duration: Theme.reduceMotion ? 0 : 250
                }
            }
        }

        // A new capture lands with a small bounce.
        SequentialAnimation {
            id: land

            NumberAnimation {
                target: thumbnail
                property: "scale"
                to: 0.86
                duration: Theme.reduceMotion ? 0 : 90
                easing.type: Easing.OutQuad
            }
            NumberAnimation {
                target: thumbnail
                property: "scale"
                to: 1
                duration: Theme.reduceMotion ? 0 : 220
                easing.type: Easing.OutBack
            }
        }
        Connections {
            target: root.captureView
            function onLastCaptureChanged() {
                land.restart();
            }
        }

        MouseArea {
            anchors.fill: parent
            enabled: !root._recording
            onClicked: root.captureView.galleryRequested()
        }
    }

    // The shutter: a white disc in a ring; red for video, a red square while
    // recording.
    MouseArea {
        id: captureButton

        objectName: "shutter"
        readonly property bool canStopVideo: root.captureView._recordStarting || root.camera.videoRecorder.recorderState == CameraRecorder.RecordingState

        x: root.shutterCentre.x - width / 2
        y: root.shutterCentre.y - height / 2
        width: root.shutterSize
        height: root.shutterSize
        enabled: root.captureView._canCapture && !root.captureView._captureOnFocus

        onPressed: {
            root.captureView.pressFeedback();
            root.camera.lockAutoFocus();
        }
        onReleased: {
            if (containsMouse)
                root.captureView._triggerCapture();
            else
                root.camera.unlockAutoFocus();
        }
        onCanceled: root.camera.unlockAutoFocus()

        Rectangle {
            anchors.fill: parent
            radius: width / 2
            color: "transparent"
            border.width: Math.max(2, Math.round(root.unit * 0.35))
            border.color: Theme.lightPrimaryColor
            opacity: captureButton.enabled || captureButton.canStopVideo ? 1 : 0.5
        }

        Rectangle {
            id: shutterFace

            readonly property bool square: captureButton.canStopVideo
            anchors.centerIn: parent
            width: square ? parent.width * 0.38 : parent.width - root.unit * 1.8
            height: width
            radius: square ? root.unit * 0.5 : width / 2
            color: root._photo ? Theme.lightPrimaryColor : Theme.errorColor
            scale: captureButton.pressed && captureButton.containsMouse ? 0.88 : 1
            opacity: root.captureView.countingDown ? 0.4 : 1
            Behavior on width {
                NumberAnimation {
                    duration: Theme.reduceMotion ? 0 : 180
                    easing.type: Easing.OutCubic
                }
            }
            Behavior on radius {
                NumberAnimation {
                    duration: Theme.reduceMotion ? 0 : 180
                    easing.type: Easing.OutCubic
                }
            }
            Behavior on scale {
                NumberAnimation {
                    duration: Theme.reduceMotion ? 0 : (captureButton.pressed ? 70 : 160)
                    easing.type: Easing.OutQuad
                }
            }
            Behavior on color {
                ColorAnimation {
                    duration: Theme.reduceMotion ? 0 : 180
                }
            }
        }
    }

    // The camera on the other side.
    MouseArea {
        id: flip

        objectName: "cameraSwitch"
        x: root.wide ? root.shutterCentre.x - width / 2 : root.width - root._sideX - width / 2
        y: root.wide ? root.unit * 3 : root.shutterCentre.y - height / 2
        width: root.sideSize
        height: root.sideSize
        visible: root.camera.hasCameraOnBothSides && opacity > 0
        opacity: root._idleOpacity
        enabled: !root.captureView.captureBusy && root.camera.cameraStatus === Camera.ActiveStatus

        Rectangle {
            anchors.fill: parent
            radius: width / 2
            color: flip.pressed ? Qt.rgba(1, 1, 1, 0.2) : root._controlFill
        }

        Icon {
            id: flipIcon

            anchors.centerIn: parent
            width: root.unit * 5
            height: root.unit * 5
            source: "image://theme/icon-camera-switch"
            color: Theme.lightPrimaryColor
            rotation: root.glyphRotation
            Behavior on rotation {
                RotationAnimation {
                    direction: RotationAnimation.Shortest
                    duration: Theme.reduceMotion ? 0 : 250
                }
            }
        }

        RotationAnimation {
            id: spin

            target: flipIcon
            property: "rotation"
            from: root.glyphRotation - 180
            to: root.glyphRotation
            duration: Theme.reduceMotion ? 0 : 300
            easing.type: Easing.InOutCubic
            onStopped: flipIcon.rotation = Qt.binding(() => root.glyphRotation)
        }

        onClicked: {
            spin.restart();
            root.captureView.viewfinder.changeLens(0);
            root.captureView.pressFeedback();
            if (Settings.global.position === Camera.BackFace)
                Settings.deviceId = Settings.global.frontFacingDeviceId;
            else
                Settings.deviceId = Settings.global.previousBackFacingDeviceId;
            root.camera.digitalZoom = 1.0;
        }
    }

    function number(value) {
        const rounded = Math.round(value * 10) / 10;
        return rounded.toLocaleString(Qt.locale(), "f", rounded % 1 === 0 ? 0 : 1);
    }

    function multiplier(value) {
        return number(value) + "×";
    }
}
