// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

import QtQuick
import Sailfish.Silica 1.0

// One of the toggles above the viewfinder: a glyph or a short text, lit in
// the highlight while it is on, with a note (the timer's delay) at its foot.
// A tap moves it to its next setting.
MouseArea {
    id: root

    property alias source: glyph.source
    property alias text: label.text
    property string note
    property bool lit
    property real glyphRotation
    property color highlightColor

    readonly property color _color: pressed ? Qt.rgba(highlightColor.r, highlightColor.g, highlightColor.b, 0.6) : lit ? highlightColor : Theme.lightPrimaryColor

    Item {
        anchors.centerIn: parent
        width: Theme.iconSizeSmall
        height: width
        rotation: root.glyphRotation
        Behavior on rotation {
            RotationAnimation {
                direction: RotationAnimation.Shortest
                duration: 250
            }
        }

        Icon {
            id: glyph

            anchors.fill: parent
            visible: source.toString() !== ""
            color: root._color
        }

        Label {
            id: label

            anchors.centerIn: parent
            visible: text !== ""
            color: root._color
            font.pixelSize: Theme.fontSizeExtraSmall
        }

        Label {
            anchors.left: parent.right
            anchors.leftMargin: -Theme.paddingSmall
            anchors.bottom: parent.bottom
            anchors.bottomMargin: -Theme.paddingSmall
            text: root.note
            color: root._color
            font.pixelSize: Theme.fontSizeTiny
        }
    }
}
