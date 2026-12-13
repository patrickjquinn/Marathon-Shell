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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) private/PageStackGlassIndicator.qml
// Modified by Shipwright for Qt 6: imports Sailfish.Silica.private for the module's native types.
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica 1.0
import Sailfish.Silica.private // Modified by Shipwright for Qt 6: native types of this module

// Marathon: a chevron of light pointing the way (-1 back, 1 forward) rather
// than the switch's dot. The item is centred on the screen edge; the chevron
// sits in the half that shows.
Item {
    id: chevron

    property int direction: -1
    property color color: palette.colorScheme === Theme.DarkOnLight ? palette.primaryColor : Theme.lightPrimaryColor

    anchors.centerIn: parent
    width: Theme.itemSizeSmall
    height: Theme.itemSizeSmall

    readonly property real arm: Theme.paddingLarge * 0.8
    // The tip just inside the screen edge, the arms reaching inwards.
    readonly property real tipX: width / 2 - direction * Theme.paddingSmall

    Repeater {
        model: 2

        GlassItem {
            required property int index
            readonly property int up: index === 0 ? -1 : 1

            width: chevron.arm + height
            height: Theme.paddingLarge
            x: chevron.tipX - chevron.direction * chevron.arm * 0.3536 - width / 2
            y: chevron.height / 2 + up * chevron.arm * 0.3536 - height / 2
            rotation: up * chevron.direction * -45
            ratio: 0.0
            color: chevron.color
            backgroundColor: palette.backgroundGlowColor
            radius: 0.2
            falloffRadius: palette.colorScheme === Theme.DarkOnLight ? 0.07 : 0.13
        }
    }
}
