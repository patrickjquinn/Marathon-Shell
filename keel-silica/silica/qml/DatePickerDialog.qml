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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) DatePickerDialog.qml
// Modified by Shipwright for Qt 6: signal handlers in Connections written as functions, and handlers that use signal parameters declare them (2 places).
// Modified by Shipwright for Qt 6: directory imports ("private", "..") import the module by name.
// Modified by Shipwright for Qt 6: `Screen.` qualified as `KeelSilica.Screen.` (2 places; Qt Quick's attached Screen shadows Silica's in Qt 6).
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id, `pragma ComponentBehavior: Bound` (its inner components are made only in this file), functions typed `var` (unchanged behaviour).
// Modified by Shipwright for Qt 6: the `screen` context property read as Silica's Screen singleton, `KeelSilica.Screen.` (1 places; the same object type, typed for qmlcachegen).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

pragma ComponentBehavior: Bound // Modified by Shipwright for Qt 6: ids of outer objects used in inner components
import QtQuick 2.0
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless
import Sailfish.Silica.private 1.0
import Sailfish.Silica.private 1.0 // Modified by Shipwright for Qt 6: was import "private"
import Sailfish.Silica 1.0 as KeelSilica // Modified by Shipwright for Qt 6: see Screen below

Dialog {
    id: datePickerDialog

    // Items from the Harmattan component interface

    readonly property int year: date.getFullYear()
    readonly property int month: date.getMonth()+1
    readonly property int day: date.getDate()
    readonly property date selectedDate: !_showYearSelectionFirst && datePickerLoader.item
                                         ? datePickerLoader.item.selectedDate
                                         : new Date("")

    //property string acceptButtonText      // not supported
    //property string rejectButtonText      // not supported
    //property string titleText             // not supported
    //property int minimumYear              // not supported
    //property int maximumYear              // not supported

    property string dateText
    property date date

    property bool _showYearSelectionFirst: _invalidDate
    property bool _invalidDate: date.toString() === "Invalid Date"
    property Page _yearSelectionPage
    property date _initialDate: date
    property bool _initialDateSet
    property QtObject _revealAnim
    property bool _delayedLoadNonVisibleGrids
    property bool _largeScreen: KeelSilica.Screen.sizeCategory > KeelSilica.Screen.Medium // Modified by Shipwright for Qt 6: screen. read as KeelSilica.Screen.

    canAccept: !isNaN(selectedDate.getTime())
    forwardNavigation: _showYearSelectionFirst ? false : !_belowTop
    allowedOrientations: Orientation.All

    Loader {
        id: initialYearSelectionLoader

        width: parent.width
        height: parent.height
        sourceComponent: datePickerDialog._showYearSelectionFirst ? yearSelectionViewComponent : undefined // Modified by Shipwright for Qt 6: qualified
    }

    Loader {
        id: datePickerLoader

        x: datePickerDialog._showYearSelectionFirst ? parent.width : 0 // Modified by Shipwright for Qt 6: qualified
        width: parent.width
        height: parent.height
        asynchronous: datePickerDialog._showYearSelectionFirst // Modified by Shipwright for Qt 6: qualified
        sourceComponent: datePickerComponent
        onLoaded: {
            if (datePickerDialog._delayedLoadNonVisibleGrids) { // Modified by Shipwright for Qt 6: qualified
                datePickerDialog._delayedLoadNonVisibleGrids = false // Modified by Shipwright for Qt 6: qualified
                item.loadNonVisibleGrids()
            }
        }
    }

    onStatusChanged: {
        if (!_showYearSelectionFirst && status == PageStatus.Active) {
            if (datePickerLoader.status == Loader.Ready) {
                datePickerLoader.item.loadNonVisibleGrids()
            } else {
                _delayedLoadNonVisibleGrids = true
            }
        }
    }

    Component {
        id: revealAnimComponent

        SequentialAnimation {
            ParallelAnimation {
                NumberAnimation {
                    target: initialYearSelectionLoader
                    property: "x"
                    to: -datePickerDialog.width
                    duration: 500
                    easing.type: Easing.OutQuad
                }
                NumberAnimation {
                    target: datePickerLoader
                    property: "x"
                    to: 0
                    duration: 500
                    easing.type: Easing.OutQuad
                }
            }
            ScriptAction {
                script: {
                    datePickerDialog._showYearSelectionFirst = false
                    datePickerLoader.item.loadNonVisibleGrids()
                }
            }
        }
    }

    // This is shown when showYearSelectionFirst=true and this view needs to be shown first
    Component {
        id: yearSelectionViewComponent

        YearMonthMenu {
            anchors.fill: parent
            currentYear: datePickerDialog._invalidDate ? new Date().getFullYear() : date.getFullYear() // Modified by Shipwright for Qt 6: qualified
            // Modified by Shipwright for Qt 6: signal parameter declared
            onMonthActivated: function(month, year) {
                _initialDate = new Date(year, month - 1, 1, 12, 0, 0)
                _initialDateSet = true
                if (_revealAnim == null) {
                    _revealAnim = revealAnimComponent.createObject(datePickerDialog)
                }
                _revealAnim.start()
            }
        }
    }

    // This is shown when the 'Year' ValueButton is clicked
    Component {
        id: yearSelectionPageComponent

        Page {
            property alias currentYear: menu.currentYear
            signal monthActivated(int month, int year)

            allowedOrientations: datePickerDialog.allowedOrientations

            YearMonthMenu {
                id: menu

                // Modified by Shipwright for Qt 6: signal parameter declared
                onMonthActivated: function(month, year) { parent.monthActivated(month, year) }
            }
        }
    }

    Component {
        id: datePickerComponent

        SilicaFlickable {
            id: contentFlickable

            anchors.fill: parent
            pressDelay: 0
            contentHeight: Math.max(yearPicker.y + yearPicker.height + Theme.paddingLarge, height)

            property alias selectedDate: datePicker.date
            property alias selectedDateText: datePicker.dateText
            property bool dateAboveGrid: datePickerDialog._largeScreen || datePickerDialog.isPortrait // Modified by Shipwright for Qt 6: qualified

            function loadNonVisibleGrids(): void { // Modified by Shipwright for Qt 6: typed
                datePicker._loadNonVisibleGrids()
            }

            VerticalScrollDecorator {}

            DialogHeader {
                id: header

                dialog: datePickerDialog
                spacing: !datePickerDialog._largeScreen && datePickerDialog.isLandscape ? 0 : Theme.paddingLarge // Modified by Shipwright for Qt 6: qualified
            }

            BackgroundItem {
                id: yearPicker

                anchors {
                    top: header.bottom
                    left: contentFlickable.dateAboveGrid ? parent.left : datePicker.right // Modified by Shipwright for Qt 6: qualified
                    right: parent.right
                }
                height: dateLabel.height + 2*Theme.paddingSmall

                onClicked: {
                    if (datePickerDialog._yearSelectionPage == null) { // Modified by Shipwright for Qt 6: qualified
                        _yearSelectionPage = yearSelectionPageComponent.createObject(datePickerDialog,
                                {"currentYear": datePicker.year})
                        _yearSelectionPage.monthActivated.connect(function(month, year) {
                            datePicker.showMonth(month, year)
                            pageStack.pop()
                        })
                    } else {
                        _yearSelectionPage.currentYear = datePicker.year
                    }
                    pageStack.animatorPush(_yearSelectionPage)
                }

                Label {
                    id: dateLabel

                    anchors {
                        left: parent.left
                        right: parent.right
                        leftMargin: contentFlickable.dateAboveGrid ? Theme.horizontalPageMargin : Theme.paddingMedium // Modified by Shipwright for Qt 6: qualified
                        rightMargin: Theme.horizontalPageMargin
                        verticalCenter: parent.verticalCenter
                    }
                    font.pixelSize: datePickerDialog._largeScreen ? Theme.fontSizeExtraLarge : Theme.fontSizeLarge // Modified by Shipwright for Qt 6: qualified
                    text: Format.formatDate(datePicker.date, Format.DateLong)
                    wrapMode: Text.Wrap
                    horizontalAlignment: contentFlickable.dateAboveGrid ? Text.AlignHCenter : Text.AlignRight // Modified by Shipwright for Qt 6: qualified
                }
            }

            DatePicker {
                id: datePicker

                anchors {
                    top: contentFlickable.dateAboveGrid ? yearPicker.bottom : header.bottom // Modified by Shipwright for Qt 6: qualified
                    topMargin: contentFlickable.dateAboveGrid ? Theme.paddingLarge : 0 // Modified by Shipwright for Qt 6: qualified
                    horizontalCenter: contentFlickable.dateAboveGrid ? parent.horizontalCenter : undefined // Modified by Shipwright for Qt 6: qualified
                    left: contentFlickable.dateAboveGrid ? undefined : parent.left // Modified by Shipwright for Qt 6: qualified
                }
                // Show week column on larger displays or smaller displays in landscape.
                weeksVisible: datePickerDialog._largeScreen || datePickerDialog.isLandscape // Modified by Shipwright for Qt 6: qualified
                daysVisible: true
                monthYearVisible: false
                width: Math.min(parent.width, KeelSilica.Screen.width + (datePickerDialog._largeScreen // Modified by Shipwright for Qt 6: qualified
                                                              ? (datePickerDialog.isLandscape ? -Theme.horizontalPageMargin*2 : 0) // Modified by Shipwright for Qt 6: qualified
                                                              : (datePickerDialog.isLandscape ? weekColumnWidth : 0))) // Modified by Shipwright for Qt 6: qualified
                cellHeight: !datePickerDialog._largeScreen && datePickerDialog.isLandscape ? Theme.itemSizeExtraSmall : cellWidth // Modified by Shipwright for Qt 6: qualified
                leftMargin: datePickerDialog.isLandscape ? Theme.horizontalPageMargin : (datePickerDialog._largeScreen ? Theme.horizontalPageMargin*2 : 0) // Modified by Shipwright for Qt 6: qualified
                rightMargin: datePickerDialog.isLandscape ? Theme.horizontalPageMargin : (datePickerDialog._largeScreen ? Theme.horizontalPageMargin*2 : 0) // Modified by Shipwright for Qt 6: qualified
                date: datePickerDialog._initialDateSet // Modified by Shipwright for Qt 6: qualified
                      ? datePickerDialog._initialDate
                      : (datePickerDialog.date.toString() !== "Invalid Date") ? datePickerDialog.date : new Date()

                // Don't want the datepicker to scroll to the set date because we are already
                // animating the datepicker into view
                _changeWithoutAnimation: datePickerDialog._showYearSelectionFirst

                // Avoid stuttering when the dialog transitions into view
                _loadNonVisibleGridsImmediately: false
            }

            MouseArea {
                anchors {
                    top: contentFlickable.dateAboveGrid ? datePicker.bottom : yearPicker.bottom // Modified by Shipwright for Qt 6: qualified
                    left: contentFlickable.dateAboveGrid ? parent.left : yearPicker.left // Modified by Shipwright for Qt 6: qualified
                    right: parent.right
                    bottom: parent.bottom
                }
                onClicked: {
                    flickHintAnim.start()
                }
            }
            SequentialAnimation {
                id: flickHintAnim

                NumberAnimation {
                    target: contentFlickable
                    property: "contentX"
                    to: 30
                    duration: 300
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: contentFlickable
                    property: "contentX"
                    to: 0
                    duration: 300
                    easing.type: Easing.OutCubic
                }
            }
        }
    }

    onDone: {
        if (result == DialogResult.Accepted) {
            date = datePickerLoader.item.selectedDate
            dateText = datePickerLoader.item.selectedDateText
        }
    }
}
