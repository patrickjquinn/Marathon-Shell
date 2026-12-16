// SPDX-FileCopyrightText: 2015 Jolla Ltd
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: BSD-3-Clause
/****************************************************************************************
**
** Copyright (C) 2015 Jolla Ltd.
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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) ExpandingSectionGroup.qml
// Modified by Shipwright for Qt 6: signal handlers in Connections written as functions, and handlers that use signal parameters declare them (1 places).
// Modified by Shipwright for Qt 6: directory imports ("private", "..") import the module by name.
// Modified by Shipwright for Qt 6: `Screen.` qualified as `KeelSilica.Screen.` (1 places; Qt Quick's attached Screen shadows Silica's in Qt 6).
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id, functions typed `var` (unchanged behaviour).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless
import Sailfish.Silica.private 1.0 // Modified by Shipwright for Qt 6: was import "private"
import "private/Util.js" as Util
import Sailfish.Silica 1.0 as KeelSilica // Modified by Shipwright for Qt 6: see Screen below

/*
If this is made into public API, consider removing this type entirely and embedding the
auto-open/close functionality into ExpandingSection, because:
a) We don't have a "group" container type requirement elsewhere e.g. for list items with menus
b) It makes it look a section group can't have non-section items, and that expanding sections
   have to be more or less consecutive items within a page
*/
Column {
    id: root

    property int currentIndex: -1
    readonly property Item currentSection: _currentSection

    // don't use default of horizontalPageMargin, as arrow icons should be closer to the edge of the screen
    property real leftMargin: Theme.paddingMedium
    property real rightMargin: Theme.paddingMedium

    property int animationDuration: 200
    property bool animateToExpandedSection: true

    property bool _updating
    property bool _initialized
    property bool _retriedInitialize
    property Item _currentSection
    property Item _flickable
    property bool _revertFlickableContentY
    property real _flickableContentYAtOpen
    property int __silica_expandingsectiongroup

    function indexOfSection(section: var): var { // Modified by Shipwright for Qt 6: typed
        if (!section) {
            return -1
        }
        var sectionIdx = 0
        for (var i=0; i<children.length; i++) {
            var child = _findSection(children[i])
            if (child) {
                if (child === section) {
                    return sectionIdx
                }
                ++sectionIdx
            }
        }
        return -1
    }

    function _findSection(item: var): var { // Modified by Shipwright for Qt 6: typed
        if (!item) {
            return null
        }
        if (item.hasOwnProperty("__silica_expandingsection")) {
            return item
        }
        for (var i=0; i<item.children.length; ++i) {
            var child = _findSection(item.children[i])
            if (child) {
                return child
            }
        }
        return null
    }

    function _updateActiveSection(): void { // Modified by Shipwright for Qt 6: typed
        if (_updating) {
            return
        }
        _updating = true
        var newCurrentSection = null
        var sectionIdx = 0
        for (var i=0; i<children.length; i++) {
            var section = _findSection(children[i])
            if (section) {
                _initialized = true
                section.expanded = (sectionIdx == currentIndex)
                if (section.expanded) {
                    newCurrentSection = section
                }
                ++sectionIdx
            }
        }
        if (!_initialized && !newCurrentSection) {
            // couldn't find a current section on initialization; maybe the sections are e.g. in
            // a Repeater that has not laid out its children yet
            _currentSection = null
            if (!_retriedInitialize) {
                _retriedInitialize = true
                delayedInitialize.start()
            }
        } else {
            if (animateToExpandedSection) {
                _updateFlickableContentY(_currentSection, newCurrentSection)
            }
            _currentSection = newCurrentSection
        }
        _updating = false
    }

    function _updateFlickableContentY(oldSection: var, newSection: var): void { // Modified by Shipwright for Qt 6: typed
        if (!_flickable) {
            _flickable = Util.findFlickable(root)
        }
        if (!_flickable) {
            return
        }
        var newContentY
        if (newSection) {
            // Opening a new section: show as much of it as possible, while also showing as much
            // of the previous sections' titles as possible, as a contextual cue.
            var oldSectionIndex = indexOfSection(oldSection)
            var removedSectionAbove = oldSectionIndex >= 0 && oldSectionIndex < currentIndex ? oldSection.content.height : 0
            var newSectionY = newSection.mapToItem(_flickable.contentItem, 0, newSection.content.y).y
                    + newSection.buttonHeight + newSection.content.height
                    - _flickable.height - removedSectionAbove
            var top = root.mapToItem(_flickable.contentItem, 0, 0).y
            newContentY = Math.max(newSectionY, Math.min(top, _flickable.contentY))
            _flickableContentYAtOpen = _flickable.contentY
            _revertFlickableContentY = true
        } else if (_revertFlickableContentY) {
            // Section was opened then closed without any flicking/moving: revert to the contentY
            // at the time of opening.
            newContentY = _flickableContentYAtOpen
            _revertFlickableContentY = false
        } else if (oldSection) {
            // Closing a section without moving to a new section: animate to the max contentY so
            // that this animates concurrently with the section height change.
            var maxContentY = (_flickable.contentHeight - oldSection.content.height) - _flickable.height
            if (_flickable.contentY > maxContentY) {
                newContentY = maxContentY
            }
        }

        if (newContentY !== undefined && _initialized) {
            contentYAnimation.to = newContentY
            contentYAnimation.restart()
        }
    }

    function _initializeActiveSection(): void { // Modified by Shipwright for Qt 6: typed
        if (!_initialized && currentIndex >= 0 && currentIndex < children.length) {
            _updateActiveSection()
        }
    }

    width: parent ? parent.width : KeelSilica.Screen.width

    onChildrenChanged: {
        // If _currentSection has disappeared and is no longer in this group, ensure the current index is reset
        if (_currentSection && indexOfSection(_currentSection) < 0) {
            _initialized = false
        }
        if (!_initialized) {
            _retriedInitialize = false
            _initializeActiveSection()
        }
    }

    onCurrentIndexChanged: {
        if (children.length > 0) {
            _updateActiveSection()
        }
    }

    Timer {
        id: delayedInitialize

        interval: 0
        onTriggered: {
            _initializeActiveSection()
        }
    }

    NumberAnimation {
        id: contentYAnimation

        target: root._flickable // Modified by Shipwright for Qt 6: qualified
        property: "contentY"
        duration: Theme.reduceMotion ? 0 : root.animationDuration // Modified by Marathon: Theme.reduceMotion
    }

    Connections {
        target: root._flickable // Modified by Shipwright for Qt 6: qualified
        // Modified by Shipwright for Qt 6: Connections handler as a function
        function onMovingChanged() {
            if (root._flickable.moving) { // Modified by Shipwright for Qt 6: qualified
                root._revertFlickableContentY = false
            }
        }
    }
}
