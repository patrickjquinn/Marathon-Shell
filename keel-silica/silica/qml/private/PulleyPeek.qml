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

    function pageActivated(): void {
        if (counter.active && menu && menu.visible && menu.enabled && menu._atInitialPosition) {
            counter.increase()
            hint.peek()
        }
    }

    FirstTimeUseCounter {
        id: counter
        limit: 5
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
