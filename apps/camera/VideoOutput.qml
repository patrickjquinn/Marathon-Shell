// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

import QtQuick
import MarathonApp.Camera

// The viewfinder, as Qt 5's VideoOutput: shows `source`'s frames turned
// upright, mirrored for a front camera as a mirror would show the person.
//
// The turn and the mirror follow the camera whose frames are shown, not the
// one asked for, so a frame never shows turned as another camera's. While
// another camera starts, its last frame stays up and moves towards the new
// camera's view, and the new camera's first frames take over from it.
Item {
    id: root

    property Camera source
    // The picture's size as laid out: the view never shows beyond it, even
    // while it zooms from one camera to another.
    property size frameSize
    readonly property CameraController _controller: source ? source.controller : null
    readonly property var _shown: source ? source.availableCameras.find(c => c.deviceId === _controller.viewfinderCameraId) : undefined
    readonly property bool _front: !!_shown && _shown.position === Camera.FrontFace
    readonly property int _rotation: _controller ? (_front ? (360 - _controller.viewfinderRotation) % 360 : _controller.viewfinderRotation) : 0
    readonly property bool _square: source !== null && source.square

    // How much nearer the next camera's view is than the one shown (its zoom
    // over the shown zoom); 0 for the camera on the other side.
    property real _viewRatio: 1

    // Before another camera is asked for.
    function changeLens(viewRatio) {
        if (!_controller || !_controller.active)
            return;
        fadeOut.stop();
        settle.stop();
        frame.scale = 1;
        hold.scheduleUpdate();
        hold.scale = 1;
        hold.opacity = 1;
        hold.visible = true;
        _viewRatio = viewRatio;
        if (viewRatio > 1 || viewRatio === 0) {
            approach.to = viewRatio > 1 ? viewRatio : 0.94;
            approach.restart();
        }
        giveUp.restart();
    }

    function _takeOver() {
        approach.stop();
        giveUp.stop();
        // A wider view starts as near as the held one and widens.
        if (_viewRatio > 0 && _viewRatio < 1) {
            settle.from = 1 / _viewRatio;
            settle.restart();
        }
        fadeOut.restart();
    }

    onSourceChanged: {
        if (source)
            source.controller.videoSink = output;
    }

    Connections {
        target: root._controller

        function onViewfinderRestarted() {
            if (hold.visible)
                root._takeOver();
        }
    }

    Item {
        id: clipBox

        anchors.centerIn: parent
        width: root.frameSize.width > 0 ? root.frameSize.width : root.width
        height: root.frameSize.height > 0 ? root.frameSize.height : root.height
        clip: root.frameSize.width > 0

        Item {
            id: frame

            x: -clipBox.x
            y: -clipBox.y
            width: root.width
            height: root.height
            transform: Scale {
                origin.x: frame.width / 2
                xScale: root._front ? -1 : 1
            }

            SoftwareVideoOutput {
                id: output

                anchors.centerIn: parent
                width: root._square ? Math.min(root.width, root.height) : root._rotation % 180 === 0 ? root.width : root.height
                height: root._square ? width : root._rotation % 180 === 0 ? root.height : root.width
                rotation: root._rotation
                fillMode: root._square ? SoftwareVideoOutput.PreserveAspectCrop : SoftwareVideoOutput.PreserveAspectFit
                // A photo's frames are larger and slow: shown, they jumped the
                // viewfinder's shape and stuttered it.
                frozen: root.source !== null && root.source.controller.takingStill
            }
        }

        // The last frame of the camera being left, as it showed.
        ShaderEffectSource {
            id: hold

            x: -clipBox.x
            y: -clipBox.y
            width: root.width
            height: root.height
            sourceItem: frame
            live: false
            hideSource: false
            visible: false
        }
    }

    NumberAnimation {
        id: approach

        target: hold
        property: "scale"
        duration: 220
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: settle

        target: frame
        property: "scale"
        to: 1
        duration: 280
        easing.type: Easing.OutCubic
    }

    SequentialAnimation {
        id: fadeOut

        OpacityAnimator {
            target: hold
            to: 0
            duration: 160
            easing.type: Easing.OutQuad
        }
        PropertyAction {
            target: hold
            property: "visible"
            value: false
        }
    }

    // The camera did not start: what there is shows.
    Timer {
        id: giveUp

        interval: 2500
        onTriggered: root._takeOver()
    }
}
