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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) private/QuickScrollArea.qml
// Modified by Shipwright for Qt 6: signal handlers in Connections written as functions, and handlers that use signal parameters declare them (1 places).
// Modified by Shipwright for Qt 6: `Screen.` qualified as `KeelSilica.Screen.` (1 places; Qt Quick's attached Screen shadows Silica's in Qt 6).
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id.
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica 1.0
import Sailfish.Silica.private // Modified by Shipwright for Qt 6: versionless
import Sailfish.Silica 1.0 as KeelSilica // Modified by Shipwright for Qt 6: see Screen below

Rectangle {
    id: root

    property Flickable flickable
    property bool flicking
    property bool inBounds: (!flickable.pullDownMenu || !flickable.pullDownMenu.active)
                            && (!flickable.pushUpMenu || !flickable.pushUpMenu.active)
    property bool pressed: scrollUpButton.pressed || scrollDownButton.pressed
    property bool active: visibilityTimer.running || !clicked && (pressed || (flicking && inBounds))
    property bool clicked
    property int directionsEnabled: QuickScrollDirection.UpAndDown

    onFlickingChanged: {
        if (flicking) {
            clicked = false
        } else {
            if (inBounds) {
                visibilityTimer.restart()
            }
        }
    }

    enabled: opacity > 0.0
    anchors.right: parent.right

    height: flickable.height
    width: Theme.itemSizeExtraLarge
    gradient: Gradient {
        GradientStop { position: 0.0; color: "transparent" }
        GradientStop { position: 0.5; color: Theme.rgba(scrollUpButton.palette.highlightBackgroundColor, 0.3) }
        GradientStop { position: 1.0; color: "transparent" }
    }

    opacity: active ? 1.0 : 0.0
    Behavior on opacity { FadeAnimation { duration: 400 } }

    Timer {
        id: visibilityTimer
        interval: 200
    }
    Connections {
        target: root.flickable // Modified by Shipwright for Qt 6: qualified
        // Modified by Shipwright for Qt 6: Connections handler as a function
        function onFlickingVerticallyChanged() {
            flicking = root.flickable.flickingVertically // Modified by Shipwright for Qt 6: qualified
                                     && Math.abs(root.flickable.verticalVelocity) > KeelSilica.Screen.height // Modified by Shipwright for Qt 6: qualified
        }
    }

    Column {
        anchors.fill: parent
        QuickScrollButton {
            id: scrollUpButton

            active: !flickable.atYBeginning
            direction: QuickScrollDirection.Up
            directionsEnabled: root.directionsEnabled
            source: "image://theme/icon-m-page-up"
            flickable: root.flickable
            onClicked: {
                if (active) {
                    flickable.scrollToTop()
                    root.clicked = true
                }
            }
        }
        QuickScrollButton {
            id: scrollDownButton

            direction: QuickScrollDirection.Down
            directionsEnabled: root.directionsEnabled
            active: !flickable.atYEnd

            source: "image://theme/icon-m-page-down"
            flickable: root.flickable
            onClicked: {
                if (active) {
                    flickable.scrollToBottom()
                    root.clicked = true
                }
            }
        }
    }
}
