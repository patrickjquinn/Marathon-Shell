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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) SilicaListView.qml
// Modified by Shipwright for Qt 6: directory imports ("private", "..") import the module by name.
// Modified by Shipwright for Qt 6: without a highlight component, the highlight moves and resizes at once (Qt 6 animates an invisible highlight item).
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: functions typed `var` (unchanged behaviour).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.5
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless
import Sailfish.Silica.private 1.0
import Sailfish.Silica.private 1.0 // Modified by Shipwright for Qt 6: was import "private"
import "private/FastScrollAnimation.js" as FastScroll

ListView {
    id: listView

    // Property quickScrollEnabled deprecated. Use quickScroll instead.
    property alias quickScrollEnabled: quickScrollItem.quickScroll
    property alias quickScroll: quickScrollItem.quickScroll
    property alias quickScrollAnimating : quickScrollItem.quickScrollAnimating
    property alias quickScrollVisible: quickScrollItem.quickScrollVisible
    property Item pullDownMenu
    property Item pushUpMenu
    property QtObject _scrollAnimation
    property bool _pulleyDimmerActive: pullDownMenu && pullDownMenu._activeDimmer
                                       || pushUpMenu && pushUpMenu._activeDimmer
    property alias _quickScrollItem: quickScrollItem
    property Item __silica_contextmenu_instance

    function scrollToTop(): void { // Modified by Shipwright for Qt 6: typed
        FastScroll.scrollToTop(listView, quickScrollItem)
    }
    function scrollToBottom(): void { // Modified by Shipwright for Qt 6: typed
        FastScroll.scrollToBottom(listView, quickScrollItem)
    }
    // Modified by Shipwright for Qt 6: positionViewAt*() go through Util, which
    // defers them while the header or footer is being created (a call from the
    // header's own handlers otherwise corrupts Qt 6's header creation and
    // crashes when the view is destroyed; see Keel's private/misc.cpp).
    function positionViewAtBeginning(): void { // Modified by Shipwright for Qt 6: typed
        Util._keelPositionView(listView, "positionViewAtBeginning")
    }
    function positionViewAtEnd(): void { // Modified by Shipwright for Qt 6: typed
        Util._keelPositionView(listView, "positionViewAtEnd")
    }
    function positionViewAtIndex(index: var, mode: var): void { // Modified by Shipwright for Qt 6: typed
        Util._keelPositionView(listView, "positionViewAtIndex", index, mode)
    }

    pixelAligned: true
    flickDeceleration: Theme.flickDeceleration
    maximumFlickVelocity: Theme.maximumFlickVelocity
    cacheBuffer: Theme.itemSizeMedium * 8
    boundsBehavior: (pullDownMenu && pullDownMenu._activationPermitted)
                    || (pushUpMenu && pushUpMenu._activationPermitted)
                    ? Flickable.DragOverBounds : Flickable.StopAtBounds

    // On touch devices highlightMoveDuration is not in use, but with strict highlight range mode
    // the highlight move transition may be triggered by ListView, so better to have sane
    // value here to avoid super slow default transition velocity
    highlightMoveDuration: highlight ? 300 : 0
    // Modified by Shipwright for Qt 6: without a highlight component ListView still
    // makes a plain highlight item and animates its size to the current
    // item's at 400 px/s. Nothing shows it, yet every window frame is drawn
    // until it ends: on the Jolla Phone a page pop left a list redrawing at
    // 90 Hz for a second. Instant when there is nothing to see.
    highlightResizeDuration: highlight ? -1 : 0

    BoundsBehavior { flickable: listView }
    // Modified by Shipwright: a list too long for its view pages on e-paper (Theme.pagedScrolling).
    interactive: !pagedScrolling.enabled
    PagedScrolling { id: pagedScrolling; flickable: listView }

    QuickScroll {
        id: quickScrollItem

        flickable: listView
    }
}
