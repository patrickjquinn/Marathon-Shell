// SPDX-FileCopyrightText: 2013-2020 Jolla Ltd
// SPDX-FileCopyrightText: 2019-2020 Open Mobile Platform LLC
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: BSD-3-Clause
/****************************************************************************************
**
** Copyright (C) 2013 - 2020 Jolla Ltd.
** Copyright (c) 2019 - 2020 Open Mobile Platform LLC.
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
// Upstream: sailfishsilica-qt5-1.2.156 (Sailfish OS 5.2.0.15) RemorseItem.qml
// Modified by Shipwright for Qt 6: signal handlers in Connections written as functions, and handlers that use signal parameters declare them (1 places).
// Modified by Shipwright for Qt 6: directory imports ("private", "..") import the module by name.
// Modified by Shipwright for Qt 6: `Screen.` qualified as `KeelSilica.Screen.` (1 places; Qt Quick's attached Screen shadows Silica's in Qt 6).
// Modified by Shipwright for Qt 6: compiled to C++ by qmlcachegen: names qualified with their object's id, functions typed `var` (unchanged behaviour).
// Modified by Shipwright for Qt 6: its own module imported without a version, so compiled lookups validate

import QtQuick 2.0
import Sailfish.Silica // Modified by Shipwright for Qt 6: versionless
import "private/RemorsePopup.js" as RemorseJs
import "private/RemorseItem.js" as RemorseItemJs
import "private/Util.js" as Util
import Sailfish.Silica.private 1.0 // Modified by Shipwright for Qt 6: was import "private"
import Sailfish.Silica 1.0 as KeelSilica // Modified by Shipwright for Qt 6: see Screen below

RemorseBase {
    id: remorseItem

    property Item _item

    function execute(item: var, text: var, callback: var, timeout: var): void { // Modified by Shipwright for Qt 6: typed
        if (text === undefined) {
            remorseItem.text = ""
        } else {
            remorseItem.text = text
        }

        RemorseJs.callback = callback

        _timeout = timeout === undefined ? 4000 : timeout
        _triggered = false
        _page = Util.findPage(remorseItem)
        parent = item.parent
        if ('__silica_remorse_item' in parent) {
            parent.__silica_remorse_item = remorseItem
        }
        _item = item
        state = "active"
        _countdown.restart()
        RemorseItemJs.remorseItemCancel(remorseItem)
        RemorseItemJs.remorseItemActivated(remorseItem)
    }

    function cancel(): void { // Modified by Shipwright for Qt 6: typed
        _close()
        if ('__silica_remorse_item' in parent) {
            parent.__silica_remorse_item = null
        }
        canceled()
        RemorseItemJs.remorseItemCancel(remorseItem)
    }

    function trigger(): var { // Modified by Shipwright for Qt 6: typed
        if (_countdown.running) {
            _countdown.stop()
            return _execute(false)
        }
        return false
    }

    function _trigger(): void { // Modified by Shipwright for Qt 6: typed
        remorseItem.state = "activePending"
        _execute(true)
    }

    function _close(): void { // Modified by Shipwright for Qt 6: typed
        _countdown.stop()
        state = ""
    }

    function _execute(closeAfterExecute: var): var { // Modified by Shipwright for Qt 6: typed
        if (!_triggered) {
            _triggered = true
            RemorseItemJs.remorseItemTrigger(remorseItem, RemorseJs.callback, closeAfterExecute)
            return true
        }
        return false
    }

    opacity: 0.0
    height: Theme.itemSizeSmall
    z: 2

    states: [
        State {
            name: "active"
            PropertyChanges {
                target: remorseItem
                anchors.fill: _item
                opacity: remorseItem.width > 0
                         ? 1 - Math.abs(remorseItem.contentItem.x / (_page ? _page.width : KeelSilica.Screen.width))
                         : 1
                visible: true
                _contentOpacity: 1
            }
            PropertyChanges {
                target: _item
                opacity: 0
            }
        },
        State {
            name: "activePending"
            extend: "active"
            PropertyChanges {
                target: remorseItem
                opacity: 0
            }
        },
        State {
            // Empty state to restore target item state without any transitions.
            name: "destroying"
        }
    ]

    transitions: [
        Transition {
            to: "active"
            SequentialAnimation {
                PropertyAction { target: remorseItem; properties: "anchors.fill,visible" }
                ParallelAnimation {
                    FadeAnimation {
                        target: remorseItem
                        duration: 200
                    }
                    SequentialAnimation {
                        PauseAnimation { duration: Theme.reduceMotion ? 0 : 150 } // Modified by Marathon: Theme.reduceMotion
                        PropertyAnimation {
                            target: remorseItem
                            property: "_contentOpacity"
                            duration: Theme.reduceMotion ? 0 : 150 // Modified by Marathon: Theme.reduceMotion
                        }
                    }
                }
            }
        },
        Transition {
            to: ""
            SequentialAnimation {
                FadeAnimation {
                    target: remorseItem
                    duration: 200
                }
                PropertyAction { target: remorseItem; property: "visible" }
                ScriptAction { script: { RemorseItemJs.remorseItemDeactivated(remorseItem) }}
                FadeAnimation {
                    target: remorseItem._item // Modified by Shipwright for Qt 6: qualified
                    duration: 100
                }
            }
        }
    ]

    Connections {
        target: remorseItem._page // Modified by Shipwright for Qt 6: qualified
        // Modified by Shipwright for Qt 6: Connections handler as a function
        function onStatusChanged() {
            if (remorseItem._page && remorseItem._page.status == PageStatus.Deactivating && _countdown.running) { // Modified by Shipwright for Qt 6: qualified
                // if the page is changed then execute immediately
                _execute(false)
            }
        }
    }

    Component.onDestruction: {
        if (_countdown.running) {
            _execute(false)
        }
        RemorseItemJs.remorseItemDeactivated(remorseItem)
        state = "destroying"
    }
}
