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

    Component {
        id: laterMenuPage
        Page {
            property alias menu: loader.item
            property alias loader: loader
            SilicaFlickable {
                id: flickable
                anchors.fill: parent
                contentHeight: parent.height * 2
                Loader {
                    id: loader
                    active: false
                    sourceComponent: PullDownMenu {
                        flickable: flickable
                        MenuItem { text: "Refresh" }
                    }
                }
            }
        }
    }

    Component {
        id: counterComponent
        FirstTimeUseCounter {
            key: "/desktop/marathon/hints/pulley_peek"
            limit: 4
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

            peeks.value = 4
            const fifth = window.pageStack.push(menuPage, {}, PageStackAction.Immediate)
            tryCompare(fifth, "status", PageStatus.Active)
            tryVerify(() => fifth.menu._hinting, 2000, "the fifth visit peeks")
            tryVerify(() => !fifth.menu._hinting && fifth.menu._atInitialPosition, 5000)
            compare(peeks.value, 5)

            const later = window.pageStack.push(menuPage, {}, PageStackAction.Immediate)
            tryCompare(later, "status", PageStatus.Active)
            wait(600)
            verify(!later.menu._hinting, "no peek once it has been shown five times")
        }

        // Every menu counts from the one shared value, not from what it read when made.
        function test_countersShareTheCount() {
            peeks.value = 0
            const a = createTemporaryObject(counterComponent, window)
            const b = createTemporaryObject(counterComponent, window)
            a.increase()
            compare(b.count, 1)
            b.increase()
            compare(a.count, 2)
            compare(peeks.value, 2)
            peeks.value = 5
            verify(!a.active && !b.active)
        }

        // A menu made after its page became active still peeks.
        function test_menuMadeOnAnActivePage() {
            peeks.value = 0
            const page = window.pageStack.push(laterMenuPage, {}, PageStackAction.Immediate)
            tryCompare(page, "status", PageStatus.Active)
            page.loader.active = true
            tryVerify(() => page.menu && page.menu._hinting, 2000, "the late menu peeks")
            tryVerify(() => !page.menu._hinting && page.menu._atInitialPosition, 5000)
            compare(peeks.value, 1)
        }
    }
}
