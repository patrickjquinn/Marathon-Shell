// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0

// A ruler of zoom levels that slides under a fixed mark, on a log scale so
// each doubling is the same distance. The lenses' own levels are the long
// ticks; crossing one gives a tick of feedback.
Item {
    id: root

    property real minimum: 1
    property real maximum: 5
    property real value: 1
    // The lenses' zoom levels.
    property var stops: []
    property string label
    property color highlightColor
    property real labelRotation
    property bool open
    // A millimetre on the panel, in pixels.
    required property real unit

    signal moved(real value)
    signal detent

    readonly property real _perDoubling: width / 3.2
    property real _dragStart: 1
    property real _lastValue: 1
    property bool _dragging

    function show() {
        open = true;
        hideTimer.restart();
    }

    function beginDrag() {
        _dragStart = value;
        _lastValue = value;
        _dragging = true;
        show();
    }

    // dx: how far the finger has gone since beginDrag(); right is wider.
    function dragTo(dx) {
        const next = Math.max(minimum, Math.min(maximum, _dragStart * Math.pow(2, -dx / _perDoubling)));
        for (const s of stops) {
            if ((_lastValue - s) * (next - s) < 0 || (next === s && _lastValue !== s))
                detent();
        }
        _lastValue = next;
        moved(next);
        hideTimer.restart();
    }

    function endDrag() {
        _dragging = false;
        hideTimer.restart();
    }

    // Tick levels: tenths to 2, halves to 5, wholes beyond.
    readonly property var _ticks: {
        const ticks = [];
        for (let t = Math.round(minimum * 10) / 10; t <= maximum + 0.001; t += t < 2 ? 0.1 : t < 5 ? 0.5 : 1)
            ticks.push(Math.round(t * 10) / 10);
        return ticks;
    }

    function _x(level) {
        return width / 2 + (Math.log(level) - Math.log(value)) / Math.LN2 * _perDoubling;
    }

    height: unit * 8
    visible: opacity > 0
    opacity: open ? 1 : 0
    Behavior on opacity {
        FadeAnimation {}
    }

    Timer {
        id: hideTimer

        interval: 1600
        onTriggered: {
            if (!root._dragging && !area.pressed)
                root.open = false;
        }
    }

    Repeater {
        model: root._ticks

        Rectangle {
            required property real modelData
            readonly property bool stop: root.stops.some(s => Math.abs(s - modelData) < 0.001)
            readonly property bool whole: Math.abs(modelData - Math.round(modelData)) < 0.001

            x: Math.round(root._x(modelData))
            y: root.height - height - root.unit * 0.8
            width: Math.max(1, Math.round(Theme.pixelRatio))
            height: (stop ? 2.6 : whole ? 1.9 : 1.2) * root.unit
            color: stop ? root.highlightColor : Qt.rgba(1, 1, 1, 0.6)
            visible: x >= 0 && x <= root.width
        }
    }

    // The fixed mark, and the level above it.
    Rectangle {
        x: Math.round(root.width / 2 - width / 2)
        y: root.height - height - root.unit * 0.3
        width: Math.max(2, Math.round(Theme.pixelRatio * 1.5))
        height: root.unit * 3.5
        color: root.highlightColor
    }

    Label {
        anchors.horizontalCenter: parent.horizontalCenter
        y: 0
        rotation: root.labelRotation
        text: root.label
        color: root.highlightColor
        font.pixelSize: Math.round(root.unit * 2.8)
        font.weight: Font.DemiBold
    }

    MouseArea {
        id: area

        property real pressX

        anchors.fill: parent
        enabled: root.open
        preventStealing: true
        onPressed: function (mouse) {
            pressX = mouse.x;
            root.beginDrag();
        }
        onPositionChanged: function (mouse) {
            root.dragTo(mouse.x - pressX);
        }
        onReleased: root.endDrag()
        onCanceled: root.endDrag()
    }
}
