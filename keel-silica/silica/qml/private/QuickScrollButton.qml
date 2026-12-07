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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) private/QuickScrollButton.qml
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id.
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica 1.0
import Sailfish.Silica.private // Modified by Shipwright for Qt 6: versionless

QuickScrollButtonBase {
    id: button

    property bool active
    property bool invert: direction === QuickScrollDirection.Down
    property alias source: image.source
    property alias icon: image
    property int direction: QuickScrollDirection.Up
    property int directionsEnabled: QuickScrollDirection.UpAndDown

    onClicked: pressTimer.start()

    flickable: root.flickable
    enabled: directionsEnabled & direction
    width: parent.width
    height: {
        if (directionsEnabled === direction) {
            return parent.height
        } else if (directionsEnabled === QuickScrollDirection.UpAndDown) {
            return parent.height/2
        }
        return 0
    }

    Icon {
        id: image

        y: {
            if (button.directionsEnabled === button.direction) { // Modified by Shipwright for Qt 6: qualified
                return parent.height/2 - height/2
            } else if (button.direction === QuickScrollDirection.Up) { // Modified by Shipwright for Qt 6: qualified
                return parent.height - height - Theme.itemSizeExtraSmall/2
            } else if (button.directionsEnabled === QuickScrollDirection.UpAndDown) { // Modified by Shipwright for Qt 6: qualified
                return Theme.itemSizeExtraSmall/2
            }
        }

        anchors.horizontalCenter: parent.horizontalCenter
        Behavior on opacity { FadeAnimator {} }
        opacity: button.active && enabled ? 1.0 : 0.0 // Modified by Shipwright for Qt 6: qualified
    }

    Timer {
        id: pressTimer
        interval: 300
    }
}
