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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) SearchField.qml
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id.
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless

TextField {
    id: searchField

    property bool canHide
    property bool active: true
    property int transitionDuration: 200

    property bool _initialized

    signal hideClicked()

    implicitHeight: Math.max(Theme.itemSizeMedium,
                             _editor.height + Theme.paddingMedium + Theme.paddingSmall)
                    + (labelVisible ? _labelItem.height : 0)

    textMargin: Theme.horizontalPageMargin - Theme.paddingSmall
    focusOutBehavior: FocusBehavior.ClearPageFocus
    font {
        pixelSize: Theme.fontSizeLarge
        family: Theme.fontFamilyHeading
    }

    textTopMargin: height/2 - _editor.implicitHeight/2
    labelVisible: false

    //: Placeholder text of SearchField
    //% "Search"
    placeholderText: qsTrId("components-ph-search")
    onFocusChanged: if (focus) cursorPosition = text.length

    inputMethodHints: Qt.ImhNoPredictiveText
    background: null

    Component.onCompleted: {
        _initialized = true
    }

    leftItem: Icon {
        source: "image://theme/icon-m-search"
    }

    rightItem: IconButton {
        icon.source: searchField.canHide && searchField.text.length === 0
                     ? "image://theme/icon-m-input-remove"
                     : "image://theme/icon-m-clear"

        enabled: searchField.canHide || searchField.text.length > 0

        opacity: enabled ? 1.0 : 0.0
        Behavior on opacity { FadeAnimation {} }

        onClicked: {
            if (searchField.canHide && searchField.text.length === 0) { // Modified by Shipwright for Qt 6: qualified
                searchField.hideClicked()
            } else {
                searchField.text = ""
            }
        }
    }

    states: State {
        name: "inactive"
        when: !searchField.active

        PropertyChanges { target: searchField; height: 0; opacity: 0; clip: true }
        PropertyChanges { target: searchField._editor; focus: false }
    }

    transitions: [
        Transition {
            from: ""; to: "inactive"
            enabled: searchField._initialized

            SequentialAnimation {
                NumberAnimation { duration: Theme.reduceMotion ? 0 : searchField.transitionDuration; easing.type: Easing.InOutQuad; properties: "opacity,height" }
                PropertyAction { target: searchField; property: "visible"; value: false }
                PropertyAction { target: searchField; property: "text"; value: "" }
            }
        },

        Transition {
            from: "inactive"; to: ""
            enabled: searchField._initialized

            SequentialAnimation {
                PropertyAction { target: searchField; property: "visible"; value: true }
                NumberAnimation { duration: Theme.reduceMotion ? 0 : searchField.transitionDuration; easing.type: Easing.InOutQuad; properties: "opacity,height" }
            }
        }
    ]
}
