pragma ComponentBehavior: Bound

import MarathonOS.Shell
import QtQuick

// Turns the scene with the phone without showing an app's old buffer in the
// new frame: the shell's last frame is frozen, held upright over the turned
// scene until the foreground app has drawn at its new size, then turned into
// place as the live scene turns with it and shows through.
// Lives in the window's content item, which the compositor turns.
Item {
    id: root

    // The shell: captured, and turned with the frozen frame.
    property Item source: null
    property var compositor: null
    // The foreground has drawn at the turned size.
    property bool ready: true
    // The live scene's turn while the frame turns away; 0 at rest. With
    // reduced motion the frame only fades.
    readonly property real liveAngle: _phase === "hold" ? -_delta : _phase === "turn" && !MMotion.reduceMotion ? -_delta * (1 - _progress) : 0
    readonly property real _frameAngle: _phase === "hold" || (_phase === "turn" && MMotion.reduceMotion) ? -_delta : _phase === "turn" ? -_delta * (1 - _progress) : 0

    property string _applied: "portrait"
    property string _pending: ""
    property string _phase: ""
    property real _delta: 0
    property real _progress: 0
    property size _frameSize: Qt.size(0, 0)
    // Frames swapped in this phase. The first may have been synced before
    // it began, so the second is the first known to hold its change.
    property int _frames: 0

    function _degrees(orientation) {
        return {
            "landscape": 90,
            "portrait-inverted": 180,
            "landscape-inverted": 270
        }[orientation] || 0;
    }

    function turn(orientation) {
        if (_phase === "capture") {
            _pending = orientation;
            return;
        }
        _finish();
        if (orientation === _applied)
            return;
        if (MMotion.instant || !source || !source.visible || source.width <= 0) {
            _apply(orientation);
            return;
        }
        _pending = orientation;
        _frameSize = Qt.size(source.width, source.height);
        _frames = 0;
        _phase = "capture";
        limit.interval = 150;
        limit.restart();
    }

    function _apply(orientation) {
        _applied = orientation;
        if (compositor)
            compositor.setOutputOrientation(orientation);
    }

    // The frame is captured: turn the scene under it.
    function _hold() {
        const delta = (_degrees(_pending) - _degrees(_applied) + 540) % 360 - 180;
        _delta = delta === -180 ? 180 : delta;
        _phase = "hold";
        _apply(_pending);
        _pending = "";
        _frames = 0;
        limit.interval = 500;
        limit.restart();
    }

    function _start() {
        limit.stop();
        _phase = "turn";
        turning.restart();
    }

    function _finish() {
        limit.stop();
        turning.stop();
        _phase = "";
        _progress = 0;
    }

    anchors.fill: parent
    z: 1e6
    visible: _phase !== ""

    Connections {
        function onFrameSwapped() {
            if (++root._frames < 2) {
                root.Window.window.update();
                return;
            }
            if (root._phase === "capture")
                root._hold();
            else if (root.ready)
                root._start();
        }

        target: root.Window.window
        enabled: root._phase === "capture" || root._phase === "hold"
    }

    onReadyChanged: {
        if (ready && _phase === "hold" && _frames >= 2)
            _start();
    }

    // Nothing draws (the screen went off): turn without the frame. A client
    // that is slow or never redraws does not keep the frame up.
    Timer {
        id: limit

        onTriggered: {
            if (root._phase === "capture") {
                const orientation = root._pending;
                root._finish();
                root._apply(orientation);
            } else {
                root._start();
            }
        }
    }

    NumberAnimation {
        id: turning

        target: root
        property: "_progress"
        from: 0
        to: 1
        duration: MMotion.durationFor("hero")
        easing.type: MMotion.easingFor("hero")
        easing.bezierCurve: MMotion.easingCurveFor("hero")
        onFinished: root._finish()
    }

    Loader {
        active: root._phase !== ""
        x: (root.width - root._frameSize.width) / 2
        y: (root.height - root._frameSize.height) / 2
        width: root._frameSize.width
        height: root._frameSize.height
        rotation: root._frameAngle
        opacity: 1 - root._progress

        sourceComponent: ShaderEffectSource {
            sourceItem: root.source
            live: false
            hideSource: false
        }
    }
}
