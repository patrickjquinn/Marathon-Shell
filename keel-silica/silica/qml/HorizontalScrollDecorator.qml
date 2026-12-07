// SPDX-FileCopyrightText: 2013 Jolla Ltd
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: BSD-3-Clause
/****************************************************************************************
**
** Copyright (C) 2013 Jolla Ltd.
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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) HorizontalScrollDecorator.qml
// Modified by Shipwright for Qt 6: `flickable` is bound to the nearest flickable so that bindings do not read null at creation.
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id.
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless
import Sailfish.Silica.private 1.0 as Private
import "private/Util.js" as Util

Private.SilicaRectangle {
    id: horizontalScrollDecorator

    // Modified by Shipwright for Qt 6: found at creation, not only in Component.onCompleted (bindings below read it first)
    property Flickable flickable: Private.Util._keelFindFlickable(horizontalScrollDecorator)
    property real _sizeRatio: flickable.width / flickable.contentWidth

    // If we were declared in a Flickable then our parent is contentItem rather than the Flickable itself
    onFlickableChanged: parent = flickable

    height: Math.round(Theme.paddingSmall/2)
    width: _sizeRatio * flickable.width
    anchors.bottom: parent ? parent.bottom : undefined
    color: palette.primaryColor
    opacity: timer.moving || timer.running ? 1.0 : 0.0
    visible: flickable.contentWidth > flickable.width
    Behavior on opacity { FadeAnimation { duration: 400 } }
    x: Math.max(0, Math.min(
                    ((flickable.contentX - flickable.originX) * _sizeRatio),
                    (flickable.width - width)))

    Component.onCompleted: {
        if (!flickable) {
            flickable = Util.findFlickable(horizontalScrollDecorator)
        }
    }

    Timer {
        id: timer

        property bool moving: horizontalScrollDecorator.flickable.movingHorizontally // Modified by Shipwright for Qt 6: qualified
        onMovingChanged: if (!moving) restart()
        interval: 300
    }
}
