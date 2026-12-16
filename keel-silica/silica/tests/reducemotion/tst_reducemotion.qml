// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT
//
// Theme.reduceMotion (Marathon's Reduce motion, always on on e-paper):
// transitions and animations are cuts, so a navigation is one frame.
import QtQuick 2.6
import QtTest 1.0
import Sailfish.Silica 1.0
import Sailfish.Silica.private 1.0 as Private

Item {
    id: root

    width: 540
    height: 960
    property alias pageStack: win.pageStack
    property alias __silica_applicationwindow_instance: win
    property int frames: 0

    Connections {
        target: root.Window.window
        function onFrameSwapped() { root.frames++ }
    }

    Component {
        id: richPage

        Page {
            SilicaListView {
                anchors.fill: parent
                header: PageHeader { title: "Sub-page" }
                model: 20
                delegate: ListItem {
                    Label { text: "Row " + index; x: Theme.horizontalPageMargin }
                }
                PullDownMenu {
                    MenuItem { text: "Refresh" }
                }
                ViewPlaceholder { enabled: false; text: "Empty" }
            }
            BusyIndicator { id: busy; objectName: "busy"; running: true; anchors.centerIn: parent }
        }
    }

    ApplicationWindow {
        id: win
        anchors.fill: parent
        initialPage: Component { Page { objectName: "first" } }
    }

    Rectangle {
        id: faded
        opacity: 1
        Behavior on opacity { FadeAnimation { duration: 300 } }
    }

    Rectangle {
        id: fadedByAnimator
        opacity: 1
        Behavior on opacity { FadeAnimator { duration: 300 } }
    }

    TextField {
        id: field
        y: Theme.itemSizeLarge
        width: parent.width
    }

    TapInteractionHint {
        id: tapHint
    }

    TouchInteractionHint {
        id: swipeHint
        direction: TouchInteraction.Left
    }

    DockedPanel {
        id: panel
        width: parent.width
        height: Theme.itemSizeLarge
        dock: Dock.Bottom
    }

    TestCase {
        name: "ReduceMotion"
        when: windowShown

        function init() {
            // Animated pushes stay animated unless Theme.reduceMotion says otherwise.
            Private.Config._keelImmediatePageTransitions = false
        }

        function test_themeFollowsTheAmbience() {
            verify(Theme.reduceMotion)
        }

        function test_navigationIsOneFrame() {
            wait(200)
            let before = root.frames
            const page = win.pageStack.push(richPage)
            verify(!win.pageStack.busy)
            compare(win.pageStack.currentPage, page)
            compare(page.status, PageStatus.Active)
            wait(500)
            // A 300 ms slide draws a frame a vsync; a cut draws the page and
            // whatever its first layout settles.
            verify(root.frames - before <= 3, "push drew " + (root.frames - before) + " frames")

            before = root.frames
            win.pageStack.pop()
            verify(!win.pageStack.busy)
            compare(win.pageStack.depth, 1)
            wait(500)
            verify(root.frames - before <= 3, "pop drew " + (root.frames - before) + " frames")
        }

        function test_fadesAreCuts() {
            faded.opacity = 0
            compare(faded.opacity, 0)
            faded.opacity = 1
            compare(faded.opacity, 1)
            // An animator cannot run for 0 ms; it lands on the next frame.
            fadedByAnimator.opacity = 0
            tryCompare(fadedByAnimator, "opacity", 0, 100)
            fadedByAnimator.opacity = 1
            tryCompare(fadedByAnimator, "opacity", 1, 100)
        }

        function test_spinnersStandStill() {
            const page = win.pageStack.push(richPage)
            const busy = findChild(page, "busy")
            verify(busy)
            wait(300)
            for (let i = 0; i < busy.children.length; ++i)
                compare(busy.children[i].rotation, 0)
            win.pageStack.pop()
        }

        function test_panelsOpenAtOnce() {
            panel.open = true
            verify(!panel.moving)
            panel.open = false
            verify(!panel.moving)
        }

        function test_caretStaysOn() {
            field.forceActiveFocus()
            verify(field.activeFocus)
            wait(100)
            const frames = root.frames
            wait(2000)
            verify(root.frames - frames <= 1, "the caret drew " + (root.frames - frames) + " frames")
            field.focus = false
        }

        function test_hintsStandStill() {
            tapHint.start()
            compare(tapHint.opacity, 1)
            verify(!tapHint.running)
            tapHint.stop()
            compare(tapHint.opacity, 0)
            swipeHint.start()
            verify(!swipeHint.running)
        }
    }
}
