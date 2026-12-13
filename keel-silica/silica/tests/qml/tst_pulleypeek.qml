// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT
//
// Marathon: a page with a pull-down menu shows it the first few times it
// becomes active (private/PulleyPeek.qml), then no more.
import QtQuick 2.6
import QtTest 1.0
import Sailfish.Silica 1.0
import Nemo.Configuration 1.0

ApplicationWindow {
    id: window
    width: 540
    height: 960
    cover: null

    ConfigurationValue {
        id: peeks
        key: "/desktop/marathon/hints/pulley_peek"
    }

    Component {
        id: menuPage
        Page {
            property alias menu: pulley
            SilicaFlickable {
                anchors.fill: parent
                contentHeight: parent.height * 2
                PullDownMenu {
                    id: pulley
                    MenuItem { text: "Refresh" }
                }
            }
        }
    }

    TestCase {
        name: "PulleyPeek"
        when: windowShown

        function test_peeksForNewcomersThenStops() {
            peeks.value = 0
            const first = window.pageStack.push(menuPage, {}, PageStackAction.Immediate)
            tryCompare(first, "status", PageStatus.Active)
            tryVerify(() => first.menu._hinting, 2000, "the menu peeks on a first visit")
            tryVerify(() => !first.menu._hinting && first.menu._atInitialPosition, 5000, "and settles back")
            compare(peeks.value, 1)

            peeks.value = 6
            const later = window.pageStack.push(menuPage, {}, PageStackAction.Immediate)
            tryCompare(later, "status", PageStatus.Active)
            wait(600)
            verify(!later.menu._hinting, "no peek once it has been shown enough")
        }
    }
}
