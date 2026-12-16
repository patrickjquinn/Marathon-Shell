// SPDX-FileCopyrightText: 2018 Jolla Ltd
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: BSD-3-Clause
/****************************************************************************************
**
** Copyright (C) 2018 Jolla Ltd.
** All rights reserved.
**
** This file is part of Sailfish Silica UI component package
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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) private/DismissAnimation.qml
// Modified by Shipwright for Qt 6: imports Sailfish.Silica.private for the module's native types.
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id, functions typed `var` (unchanged behaviour).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica 1.0
import Sailfish.Silica.private // Modified by Shipwright for Qt 6: native types of this module

SequentialAnimation {
    id: root

    property real startX
    property real distance
    signal completed

    function dismiss(target: var, distance: var): void { // Modified by Shipwright for Qt 6: typed
        slideAnimation.target = target
        root.distance = distance
        slideAnimation.duration = Theme.reduceMotion ? 0 : 200 // Modified by Marathon: Theme.reduceMotion
        slideAnimation.to = -distance
        slideAnimation.easing.type = Easing.InOutQuad
        start()
    }

    function animate(target: var, startX: var, distance: var, force: var): var { // Modified by Shipwright for Qt 6: typed
        var active = false
        slideAnimation.target = target
        root.startX = startX
        root.distance = distance

        var delta = target.x - startX
        var progress = Math.abs(delta)

        if (progress > Theme.itemSizeMedium || force) {
            slideAnimation.duration = Theme.reduceMotion ? 0 : 300 * (distance - progress) / distance // Modified by Marathon: Theme.reduceMotion
            if (delta > 0) {
                slideAnimation.to = distance
            } else {
                slideAnimation.to = -distance
            }
            slideAnimation.easing.type = Easing.Linear
            active = true
        } else {
            // play cancel animation
            slideAnimation.duration = Theme.reduceMotion ? 0 : 100 // Modified by Marathon: Theme.reduceMotion
            slideAnimation.to = startX
            slideAnimation.easing.type = Easing.InOutQuad
        }
        start()
        return active
    }

    function reset(): void { // Modified by Shipwright for Qt 6: typed
        if (slideAnimation.target) {
            slideAnimation.target.x = startX
        }
    }

    NumberAnimation {
        id: slideAnimation
        property: "x"
    }
    ScriptAction {
        script: if (Math.abs(slideAnimation.to) === root.distance) completed() // Modified by Shipwright for Qt 6: qualified
    }
}
