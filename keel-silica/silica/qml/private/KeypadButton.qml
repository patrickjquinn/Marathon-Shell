// SPDX-FileCopyrightText: 2014 Jolla Ltd
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: BSD-3-Clause
/****************************************************************************************
**
** Copyright (C) 2014 Jolla Ltd.
** All rights reserved.
**
** This file is part of Sailfish Silica UI component package.
**
** You may use this file under the terms of BSD license as follows:
**
** Redistribution and use in source and binary forms, with or without
** modification, are permitted provided that the following conditions are met:
**     * Redistributions of source code must retain the above copyright
**       notice, this list of conditions and the following disclaimer.
**     * Redistributions in binary form must reproduce the above copyright
**       notice, this list of conditions and the following disclaimer in the
**       documentation and/or other materials provided with the distribution.
**     * Neither the name of the Jolla Ltd nor the
**       names of its contributors may be used to endorse or promote products
**       derived from this software without specific prior written permission.
**
** THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
** ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
** WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
** DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDERS OR CONTRIBUTORS BE LIABLE FOR
** ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
** (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
** LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
** ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
** (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
** SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
**
****************************************************************************************/
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) private/KeypadButton.qml
// Modified by Shipwright for Qt 6: signal handlers in Connections written as functions, and handlers that use signal parameters declare them (2 places).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica 1.0
import Sailfish.Silica.private // Modified by Shipwright for Qt 6: versionless

MouseArea {
    id: dialerButton

    property int key
    property string text
    property string secondaryText
    property bool down: pressed && containsMouse

    onClicked: dialer._buttonClicked(text)
    // Modified by Shipwright for Qt 6: signal parameter declared
    onPressed: function(mouse) {
        dialerButton.DragFilter.begin(mouse.x, mouse.y)
        dialer._buttonPressed(dialerButton, text)
    }
    onReleased: dialer._buttonReleased(text)
    onCanceled: {
        dialerButton.DragFilter.end()
        dialer._buttonCanceled(text)
    }
    // Modified by Shipwright for Qt 6: signal parameter declared
    onPressAndHold: function(mouse) {
        mouse.accepted = false
        dialer.pressAndHold(text, mouse)
    }

    onEntered: dialer._buttonEntered()
    onExited: dialer._buttonExited()

    width: dialer._buttonWidth
    height: dialer._rowHeight // Modified by Marathon: square cells

    // Modified by Marathon: each key is a named button for screen readers
    Accessible.role: Accessible.Button
    Accessible.name: text
    Accessible.onPressAction: dialer._buttonClicked(text)

    preventStealing: down && dialer.preventStealing
    onPreventStealingChanged: if (preventStealing) dialerButton.DragFilter.end()

    // Modified by Marathon: a flat disc, as Button's fill
    Rectangle {
        anchors.centerIn: parent
        width: dialer._discSize
        height: width
        radius: width / 2
        color: Theme.rgba(Theme.primaryColor, 0.08)
    }

    // Modified by Marathon: the digit and its letters centred together on the
    // disc, a digit without letters on its own
    Column {
        anchors.centerIn: parent
        spacing: -Theme.paddingSmall

        Label {
            id: numberLabel

            anchors.horizontalCenter: parent.horizontalCenter
            font.pixelSize: Theme.fontSizeExtraLarge
            color: dialerButton.down ? dialer.pressedTextColor : dialer.textColor
            text: dialerButton.text
        }

        Label {
            id: vanityLabel

            anchors.horizontalCenter: parent.horizontalCenter
            font.pixelSize: Theme.fontSizeExtraSmall
            visible: dialer.vanityDialNumbersVisible && text !== ""
            color: dialerButton.down ? dialer.pressedSecondaryTextColor : dialer.secondaryTextColor
            text: dialerButton.secondaryText
        }
    }
}
