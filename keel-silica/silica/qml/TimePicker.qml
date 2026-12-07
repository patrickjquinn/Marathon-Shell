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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) TimePicker.qml
// Modified by Shipwright for Qt 6: directory imports ("private", "..") import the module by name.
// Modified by Shipwright for Qt 6: `Screen.` qualified as `KeelSilica.Screen.` (1 places; Qt Quick's attached Screen shadows Silica's in Qt 6).
// Modified by Shipwright for Qt 6: the inline GLSL is a compiled Qt 6 shader (qml/shaders/timepickerring.frag).
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id, functions typed `var` (unchanged behaviour).
// Modified by Shipwright for Qt 6: the `screen` context property read as Silica's Screen singleton, `KeelSilica.Screen.` (1 places; the same object type, typed for qmlcachegen).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless
import Sailfish.Silica.private 1.0
import Sailfish.Silica.private 1.0 // Modified by Shipwright for Qt 6: was import "private"
import Sailfish.Silica 1.0 as KeelSilica // Modified by Shipwright for Qt 6: see Screen below

// TODO: Investigate using one quarter of the image mirrored in two directions
// TODO: Investigate using a scaled down version of the image

SilicaItem {
    id: timePicker

    property int hour
    property int minute
    property int _second

    property int hourMode: DateTime.DefaultHours

    property date time: new Date(0,0,0, hour, minute, _second)
    property string timeText: _formatTime(hour, minute, _second)
    property real _trackWidth: Theme.itemSizeExtraSmall

    property int _mode: TimePickerMode.HoursAndMinutes
    readonly property bool _hoursAndMinutes: _mode === TimePickerMode.HoursAndMinutes

    width: KeelSilica.Screen.sizeCategory > KeelSilica.Screen.Medium ? Theme.itemSizeLarge*4 : Theme.itemSizeMedium*4 // Modified by Shipwright for Qt 6: screen. read as KeelSilica.Screen.
    height: width

    onHourChanged: {
        hour = (hour < 0 ? 0 : (hour > 23 ? 23 : hour))
        _updateHourIndicator()
    }
    onMinuteChanged: {
        minute = (minute < 0 ? 0 : (minute > 59 ? 59 : minute))
        _updateMinuteIndicator()
    }
    on_SecondChanged: {
        _second = (_second < 0 ? 0 : (_second > 59 ? 59 : _second))
        _updateSecondIndicator()
    }

    on_HoursAndMinutesChanged: {
        if (_hoursAndMinutes) {
            _updateHourIndicator()
            _updateMinuteIndicator()
        } else {
            _updateMinuteIndicator()
            _updateSecondIndicator()
        }
    }

    function _updateHourIndicator(): void { // Modified by Shipwright for Qt 6: typed
        if (mouse.changingProperty == 0 && _hoursAndMinutes) {
            var delta = (hour - innerIndicator.value) % 24
            if ((delta > 12) || (delta < -12)) {
                // We don't want to animate for more than a full cycle
                innerIndicator.animationEnabled = false

                innerIndicator.value += (delta > 0 ? 12 : -12)
                delta = (hour - innerIndicator.value) % 12

                innerIndicator.animationEnabled = true
            }

            innerIndicator.value += delta
        }
    }

    function _updateMinuteIndicator(): void { // Modified by Shipwright for Qt 6: typed
        if (mouse.changingProperty == 0) {
            var delta
            if (_hoursAndMinutes) {
                delta = (minute - outerIndicator.value)
                outerIndicator.value += (delta % 60)
            } else {
                delta = (minute - innerIndicator.value)
                innerIndicator.value += (delta % 60)
            }
        }
    }

    function _updateSecondIndicator(): void { // Modified by Shipwright for Qt 6: typed
        if (mouse.changingProperty == 0 && !_hoursAndMinutes) {
            var delta = (_second - outerIndicator.value)
            outerIndicator.value += (delta % 60)
        }
    }

    function _formatTime(hour: var, minute: var, _second: var): var { // Modified by Shipwright for Qt 6: typed
        if (_hoursAndMinutes) {
            var date = new Date()
            date.setSeconds(_second)
            date.setHours(hour)
            date.setMinutes(minute)
            var format
            // DefaultHours: Formatter.TimeValue, which follows the phone's
            // 24-hour clock setting (dconf /sailfish/i18n/lc_timeformat24h),
            // else the locale (keel/silica/plugin/cpp/format.cpp).
            format = (hourMode == DateTime.DefaultHours
                      ? Formatter.TimeValue
                      : (hourMode == DateTime.TwentyFourHours ? Formatter.TimeValueTwentyFourHours
                                                              : Formatter.TimeValueTwelveHours))
            return Format.formatDate(date, format)
        } else {
            // minutes and seconds mode
            return Format.formatDuration(minute * 60 + _second)
        }
    }

    ShaderEffect {
        anchors.fill: parent
        property size size: Qt.size(width, height)
        property real border: timePicker._trackWidth / width // Modified by Shipwright for Qt 6: qualified
        property color color: timePicker.palette.primaryColor
        // Modified by Shipwright for Qt 6: Qt 6 takes a compiled shader (qml/shaders/timepickerring.frag)
        fragmentShader: "qrc:/qt/qml/Sailfish/Silica/shaders/timepickerring.frag.qsb"
    }

    TimePickerGlassItem {
        id: innerIndicator

        stepCount: timePicker._hoursAndMinutes ? 12 : 60 // Modified by Shipwright for Qt 6: qualified
        rotationRadius: (timePicker.width - 3 * timePicker._trackWidth) / 2 // Modified by Shipwright for Qt 6: qualified
        velocity: timePicker._hoursAndMinutes ? 30 : 80 // Modified by Shipwright for Qt 6: qualified
        highlighted: mouse.changingProperty == 1
        moving: !justPressedTimer.running && !mouse.isLagging
        anchors.centerIn: parent
    }

    TimePickerGlassItem {
        id: outerIndicator

        stepCount: 60
        rotationRadius: (timePicker.width - timePicker._trackWidth) / 2 // Modified by Shipwright for Qt 6: qualified
        velocity: 80
        highlighted: mouse.changingProperty == 2
        moving: !justPressedTimer.running && !mouse.isLagging
        anchors.centerIn: parent
    }

    MouseArea {
        id: mouse

        property int changingProperty
        property bool isLagging

        anchors.fill: parent
        preventStealing: true

        function radiusForCoord(x: var, y: var): var { // Modified by Shipwright for Qt 6: typed
            // Return the distance from the mouse position to the center
            return Math.sqrt(Math.pow(x, 2) + Math.pow(y, 2))
        }

        function angleForCoord(x: var, y: var): var { // Modified by Shipwright for Qt 6: typed
            // Return the angular position in degrees, rising anticlockwise from the positive X-axis
            var result = Math.atan(y / x) / (Math.PI * 2) * 360

            // Adjust for various quadrants
            if (x < 0)  {
                result += 180
            } else if (y < 0) {
                result += 360
            }
            return result
        }

        function remapAngle(value: var, bound: var): var { // Modified by Shipwright for Qt 6: typed
            // Return the angle in degrees mapped to the adjusted range 0 - (bound-1) and
            // translated to the clockwise from positive Y-axis orientation
            return Math.round(bound - (((value - 90) / 360) * bound)) % bound
        }

        function remapMouse(mouseX: var, mouseY: var): var { // Modified by Shipwright for Qt 6: typed
            // Return the mouse coordinates in cartesian coords relative to the circle center
            return { x: mouseX - (width / 2), y: 0 - (mouseY - (height / 2)) }
        }

        function propertyForRadius(radius: var): var { // Modified by Shipwright for Qt 6: typed
            // Return the property associated with clicking at radius distance from the center
            if (radius < width/2 - timePicker._trackWidth) { // Modified by Shipwright for Qt 6: qualified
                return 1 // Hours
            } else if (radius < width / 2) {
                return 2 // Minutes
            }
            return 0
        }

        function updateForAngle(angle: var): void { // Modified by Shipwright for Qt 6: typed
            // Update the selected property for the specified angular position
            var indicator = changingProperty == 1 ? innerIndicator : outerIndicator
            var stepCount = indicator.stepCount
            var value = remapAngle(angle, stepCount)

            // Round single touch to the nearest 5 min/second mark
            if (stepCount > 12 && justPressedTimer.running) {
                value = (Math.round(value / 5) * 5) % stepCount
            }
            var delta = (value - indicator.value) % stepCount

            // It is not possible to make jumps of more than 6 hours - reverse the direction
            if (delta > stepCount / 2) {
                delta -= stepCount
            } else if (delta < -stepCount / 2) {
                delta += stepCount
            }
            if (!justPressedTimer.running && isLagging) {
                if (Math.abs(delta) < 0.5) {
                    isLagging = false
                }
            }

            var target = (indicator.value + delta)
            indicator.value += delta

            if (changingProperty == 1 && timePicker._hoursAndMinutes) { // Modified by Shipwright for Qt 6: qualified
                if (target < 0) {
                    var multiple = Math.ceil(target / 24)
                    target += ((-multiple + 1) * 24)
                }
                timePicker.hour = (target % 24)
            } else if (changingProperty == 2 && !timePicker._hoursAndMinutes) { // Modified by Shipwright for Qt 6: qualified
                timePicker._second = value
            } else {
                timePicker.minute = value
            }
        }

        onPressed: {
            justPressedTimer.start()

            var coords = remapMouse(mouseX, mouseY)
            var radius = radiusForCoord(coords.x, coords.y)

            changingProperty = propertyForRadius(radius)
            if (changingProperty != 0) {
                preventStealing = true
                var angle = angleForCoord(coords.x, coords.y)

                isLagging = true
                updateForAngle(angle)
            } else {
                // Outside the minutes band - allow pass through to underlying component
                preventStealing = false
            }
        }
        onPositionChanged: {
            if (changingProperty > 0) {
                var coords = remapMouse(mouseX, mouseY)
                var angle = angleForCoord(coords.x, coords.y)

                updateForAngle(angle)
            }
        }
        onReleased: {
            changingProperty = 0
            isLagging = false
            justPressedTimer.stop()
        }

        // on quick tap potentially try doing some rounding
        Timer {
            id: justPressedTimer

            interval: 100
        }
    }
}
