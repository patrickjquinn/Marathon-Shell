// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT
//
// Marathon: the first few times a page with a pull-down menu becomes active,
// the menu peeks out and back, so people who have never used Sailfish learn
// that pages have one. Loaded by PullDownMenu; without Nemo.Configuration it
// fails to load and the menu works as before.
import QtQuick 2.0
import Sailfish.Silica 1.0

Item {
    id: root

    property Item menu

    property bool _shown

    // Once per page, the first time it shows, after it has settled; never
    // while the person is already scrolling, so nothing moves under a tap.
    function pageActivated(): void {
        if (!_shown && counter.active)
            delay.restart()
    }

    Timer {
        id: delay
        interval: 500
        onTriggered: {
            const flickable = root.menu ? root.menu.flickable : null
            if (root._shown || !flickable || !root.menu._pageActive || flickable.moving || flickable.dragging
                    || !root.menu.visible || !root.menu.enabled || !root.menu._atInitialPosition)
                return
            root._shown = true
            counter.increase()
            hint.peek()
        }
    }

    FirstTimeUseCounter {
        id: counter
        // Active while count <= limit: five peeks.
        limit: 4
        key: "/desktop/marathon/hints/pulley_peek"
        ignoreSystemHints: true
    }
    PulleyAnimationHint {
        id: hint
        flickable: root.menu ? root.menu.flickable : null
        width: 0
        height: 0
    }
}
