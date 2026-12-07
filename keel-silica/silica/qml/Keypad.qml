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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) Keypad.qml
// Modified by Shipwright for Qt 6: optional modules (QtFeedback, Nemo.Ngf, Nemo.Configuration) may be missing: their objects are made by Util._keelOptionalObject() (C++, one compiled component per engine), which returns null when they are.
// Modified by Shipwright for Qt 6: directory imports ("private", "..") import the module by name.
// Modified by Shipwright for Qt 6: `Screen.` qualified as `KeelSilica.Screen.` (2 places; Qt Quick's attached Screen shadows Silica's in Qt 6).
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id, functions typed `var` (unchanged behaviour).
// Modified by Shipwright for Qt 6: the `screen` context property read as Silica's Screen singleton, `KeelSilica.Screen.` (2 places; the same object type, typed for qmlcachegen).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless
import Sailfish.Silica.private 1.0 as Private
import Sailfish.Silica.private 1.0 // Modified by Shipwright for Qt 6: was import "private"
import Sailfish.Silica 1.0 as KeelSilica // Modified by Shipwright for Qt 6: see Screen below
import Sailfish.Silica.private 1.0 as KeelPrivate // Modified by Shipwright for Qt 6: Util._keelOptionalObject

SilicaControl {
    id: dialer

    property alias voiceMailIconSource: voiceMailIcon.source
    //% "pause"
    property var vanityDialNumbers: ["", "abc", "def", "ghi", "jkl", "mno", "pqrs", "tuv", "wxyz", qsTrId("components-bt-pause"), "+", ""]
    property bool vanityDialNumbersVisible: true
    property bool symbolsVisible: true
    property color textColor: palette.primaryColor
    property color pressedTextColor: palette.highlightColor
    property color secondaryTextColor: palette.secondaryColor
    property color pressedSecondaryTextColor: palette.secondaryHighlightColor
    property alias pressedButtonColor: pressedButtonBackground.color
    property bool preventStealing: true

    property string _numbers: "0123456789"
    property QtObject _feedbackEffect
    property int _buttonWidth: (3*Theme.itemSizeHuge - 4*Theme.paddingLarge) / 3
    property int _buttonHeight: KeelSilica.Screen.sizeCategory > KeelSilica.Screen.Medium ? Theme.itemSizeExtraLarge : Theme.itemSizeLarge // Modified by Shipwright for Qt 6: screen. read as KeelSilica.Screen.
    property int _horizontalSpacing: KeelSilica.Screen.sizeCategory > KeelSilica.Screen.Medium ? Theme.paddingLarge : 0 // Modified by Shipwright for Qt 6: screen. read as KeelSilica.Screen.
    property int _horizontalPadding: Math.max((width - column.implicitWidth) / 2, 0)
    // Modified by Marathon: keys are flat discs on an even grid: rows as far
    // apart as columns, the same gap between discs either way.
    property int _rowHeight: Math.max(_buttonHeight, _buttonWidth + _horizontalSpacing)
    property int _discSize: _buttonWidth + _horizontalSpacing - Theme.paddingLarge

    signal pressed(string number)
    signal released(string number)
    signal canceled(string number)
    signal clicked(string number)
    signal pressAndHold(string number, QtObject mouse)

    signal voiceMailCalled

    function _buttonPressed(item: var, number: var): void { // Modified by Shipwright for Qt 6: typed
        if (_feedbackEffect) {
            _feedbackEffect.play()
        }
        _centerPressedButtonBackgroundOnItem(item)
        pressedButtonBackground.opacity = 1
        pressedButtonBackground.visible = true
        dialer.pressed(number)
    }

    function _buttonReleased(number: var): void { // Modified by Shipwright for Qt 6: typed
        pressedButtonBackground.visible = false
        dialer.released(number)
    }

    function _buttonCanceled(number: var): void { // Modified by Shipwright for Qt 6: typed
        pressedButtonBackground.visible = false
        dialer.canceled(number)
    }

    function _buttonClicked(number: var): void { // Modified by Shipwright for Qt 6: typed
        dialer.clicked(number)
    }

    function _buttonEntered(): void { // Modified by Shipwright for Qt 6: typed
        pressedButtonBackground.opacity = 1
    }

    function _buttonExited(): void { // Modified by Shipwright for Qt 6: typed
        pressedButtonBackground.opacity = 0
    }

    function _centerPressedButtonBackgroundOnItem(item: var): void { // Modified by Shipwright for Qt 6: typed
        pressedButtonBackground.x = 0
        pressedButtonBackground.y = 0
        var itemCenter = pressedButtonBackground.mapFromItem(item, item.width/2, item.height/2)
        pressedButtonBackground.x = itemCenter.x - pressedButtonBackground.width/2
        pressedButtonBackground.y = itemCenter.y - pressedButtonBackground.height/2
    }

    width: parent ? parent.width : column.implicitWidth
    implicitHeight: column.implicitHeight

    Component.onCompleted: {
        // Avoid hard dependency to feedback
        // Modified by Shipwright for Qt 6: the optional module may be missing; fail quietly
        try {
            // Modified by Shipwright for Qt 6: made by Util._keelOptionalObject (C++), which compiles it once per engine
            _feedbackEffect = KeelPrivate.Util._keelOptionalObject("feedback-pressweak", "import QtFeedback 5.0",
                                                   "ThemeEffect { effect: ThemeEffect.PressWeak }", dialer)
        } catch (e) {
            _feedbackEffect = null
        }
    }

    Rectangle {
        id: pressedButtonBackground

        width: dialer._discSize // Modified by Marathon: the press tints the key's disc
        height: width
        visible: false
        radius: width / 2

        // same as BackgroundItem
        color: Theme.rgba(dialer.palette.highlightBackgroundColor, Theme.highlightBackgroundOpacity)
    }

    Column {
        id: column

        width: dialer.width
        height: dialer.height

        Row {
            x: dialer._horizontalPadding
            spacing: dialer._horizontalSpacing

            KeypadButton {
                key: Qt.Key_1
                text: dialer._numbers.charAt(1) // Modified by Shipwright for Qt 6: qualified
                secondaryText: dialer.vanityDialNumbers[0] // Modified by Shipwright for Qt 6: qualified
                onPressAndHold: dialer.voiceMailCalled()
                Image {
                    id: voiceMailIcon

                    anchors {
                        bottom: parent.bottom
                        horizontalCenter: parent.horizontalCenter
                    }
                }
            }
            KeypadButton {
                key: Qt.Key_2
                text: dialer._numbers.charAt(2) // Modified by Shipwright for Qt 6: qualified
                secondaryText: dialer.vanityDialNumbers[1] // Modified by Shipwright for Qt 6: qualified
            }
            KeypadButton {
                key: Qt.Key_3
                text: dialer._numbers.charAt(3) // Modified by Shipwright for Qt 6: qualified
                secondaryText: dialer.vanityDialNumbers[2] // Modified by Shipwright for Qt 6: qualified
            }
        }
        Row {
            x: dialer._horizontalPadding
            spacing: dialer._horizontalSpacing

            Repeater {
                model: 3
                KeypadButton {
                    key: Qt.Key_4 + index
                    text: _numbers.charAt(4 + index)
                    secondaryText: vanityDialNumbers[3 + index]
                }
            }
        }

        Row {
            x: dialer._horizontalPadding
            spacing: dialer._horizontalSpacing

            Repeater {
                model: 3
                KeypadButton {
                    key: Qt.Key_7 + index
                    text: _numbers.charAt(7 + index)
                    secondaryText: vanityDialNumbers[6 + index]
                }
            }
        }
        Row {
            x: dialer._horizontalPadding
            spacing: dialer._horizontalSpacing

            Item {
                width: asteriskButton.width
                height: asteriskButton.height

                KeypadButton {
                    id: asteriskButton

                    visible: dialer.symbolsVisible // Modified by Shipwright for Qt 6: qualified
                    key: Qt.Key_Asterisk
                    text: "*"
                    secondaryText: dialer.vanityDialNumbers[9] // Modified by Shipwright for Qt 6: qualified
                }
            }
            KeypadButton {
                key: Qt.Key_0
                text: "0"
                secondaryText: dialer.symbolsVisible ? dialer.vanityDialNumbers[10] : "" // Modified by Shipwright for Qt 6: qualified
            }
            Item {
                width: hashButton.width
                height: hashButton.height

                KeypadButton {
                    id: hashButton

                    visible: dialer.symbolsVisible // Modified by Shipwright for Qt 6: qualified
                    text: "#"
                    key: Qt.Key_NumberSign
                    secondaryText: dialer.vanityDialNumbers[11] // Modified by Shipwright for Qt 6: qualified
                }
            }
        }
    }
}
