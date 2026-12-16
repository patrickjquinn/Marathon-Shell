// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

import QtQuick
import Sailfish.Silica 1.0

// Where the person tapped: a thin ring, white while the lens searches and lit
// once it has focused (or at once, for a camera without focus), with the
// exposure beside it, a sun on a track that a drag up or down moves.
Item {
    id: root

    property bool shown
    property bool focusing
    property bool focused
    property color color
    // Exposure compensation, in stops.
    property real exposure
    property bool showExposure
    property bool exposureAvailable: true
    property bool trackOnLeft
    // A millimetre on the panel, in pixels, and the sun's size.
    required property real unit
    required property real glyphSize

    // The ring lands: a little larger, then its size.
    function pulse() {
        landing.restart();
    }

    readonly property real _range: 2
    readonly property real _trackLength: unit * 14

    width: unit * 10
    height: width
    opacity: shown ? 1 : 0
    visible: opacity > 0
    Behavior on opacity {
        FadeAnimation {
            duration: 300
        }
    }

    Rectangle {
        id: circle

        anchors.fill: parent
        radius: width / 2
        color: "transparent"
        border.width: Math.max(1.5, root.unit * 0.2)
        border.color: root.focusing || !root.focused ? Theme.lightPrimaryColor : root.color
        Behavior on border.color {
            ColorAnimation {
                duration: Theme.reduceMotion ? 0 : 150
            }
        }

        // Breathes while the lens searches.
        SequentialAnimation on opacity {
            running: root.focusing && !Theme.reduceMotion
            loops: Animation.Infinite
            alwaysRunToEnd: true
            NumberAnimation {
                to: 0.45
                duration: Theme.reduceMotion ? 0 : 260
            }
            NumberAnimation {
                to: 1
                duration: Theme.reduceMotion ? 0 : 260
            }
        }
    }

    NumberAnimation {
        id: landing

        target: circle
        property: "scale"
        from: 1.3
        to: 1
        duration: Theme.reduceMotion ? 0 : 240
        easing.type: Easing.OutCubic
    }

    // The exposure: the track while it is changed, and the sun on it.
    Item {
        id: exposureMark

        x: root.trackOnLeft ? -root.unit * 2 - width : root.width + root.unit * 2
        anchors.verticalCenter: parent.verticalCenter
        width: sun.width
        height: root._trackLength
        visible: root.exposureAvailable

        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.max(1, Math.round(Theme.pixelRatio))
            height: parent.height
            color: root.color
            opacity: root.showExposure ? 0.6 : 0
            Behavior on opacity {
                FadeAnimation {}
            }
        }

        Icon {
            id: sun

            anchors.horizontalCenter: parent.horizontalCenter
            y: parent.height / 2 - height / 2 - Math.max(-1, Math.min(1, root.exposure / root._range)) * (parent.height / 2)
            width: root.glyphSize
            height: width
            source: "image://theme/icon-camera-wb-sunny"
            color: root.color
        }
    }
}
