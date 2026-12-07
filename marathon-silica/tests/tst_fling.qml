import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import "../Marathon/Silica/Fling.js" as Fling
import "../Marathon/Silica/Velocity.js" as Velocity

TestCase {
    id: testCase

    name: "Fling"
    when: windowShown
    visible: true
    width: 540
    height: 960

    readonly property var wallClock: Velocity.now

    function cleanup() {
        Velocity.now = wallClock;
    }

    Component {
        id: flickable

        SilicaFlickable {
            width: 540
            height: 960
            contentHeight: 10000
        }
    }

    Component {
        id: list

        SilicaListView {
            width: 540
            height: 960
            model: 120
            delegate: Item {
                width: 540
                height: 80
            }
        }
    }

    Component {
        id: pressList

        SilicaListView {
            property bool rowHighlighted: false
            property bool rowClicked: false
            readonly property Item row: itemAtIndex(7)

            width: 540
            height: 960
            model: 120
            delegate: ListItem {
                width: 540
                contentHeight: 80
                onHighlightedChanged: if (highlighted)
                    ListView.view.rowHighlighted = true
                onClicked: ListView.view.rowClicked = true
            }
        }
    }

    Component {
        id: pressGrid

        SilicaGridView {
            property bool cellClicked: false

            width: 540
            height: 960
            cellWidth: 270
            cellHeight: 300
            model: 60
            delegate: GridItem {
                width: 270
                contentHeight: 300
                onClicked: GridView.view.cellClicked = true
            }
        }
    }

    Component {
        id: grid

        SilicaGridView {
            width: 540
            height: 960
            cellWidth: 270
            cellHeight: 80
            model: 240
            delegate: Item {
                width: 270
                height: 80
            }
        }
    }

    function views_data() {
        return [
            {
                tag: "flickable",
                view: flickable
            },
            {
                tag: "list",
                view: list
            },
            {
                tag: "grid",
                view: grid
            }
        ];
    }

    function test_androidPhysics_data() {
        return views_data();
    }

    function test_androidPhysics(data) {
        const v = createTemporaryObject(data.view, testCase);
        compare(v.flickDeceleration, Fling.deceleration * Theme.pixelRatio);
        compare(v.maximumFlickVelocity, Fling.maxVelocity * Theme.pixelRatio);
    }

    function test_pressStopsAFling_data() {
        return views_data();
    }

    function test_pressStopsAFling(data) {
        const v = createTemporaryObject(data.view, testCase);
        v.flick(0, -6000);
        tryVerify(() => v.flicking);
        wait(50);
        mousePress(v, 270, 480);
        verify(!v.flicking);
        const y = v.contentY;
        wait(100);
        compare(v.contentY, y);
        mouseRelease(v, 270, 480);
    }

    function test_flingStopsAtTheEnd_data() {
        return views_data();
    }

    function test_flingStopsAtTheEnd(data) {
        const v = createTemporaryObject(data.view, testCase);
        v.flick(0, -Fling.maxVelocity * Theme.pixelRatio);
        tryVerify(() => !v.moving, 10000);
        verify(v.atYEnd);
        compare(v.contentY, v.originY + v.contentHeight - v.height);
        v.flick(0, Fling.maxVelocity * Theme.pixelRatio);
        tryVerify(() => !v.moving, 10000);
        verify(v.atYBeginning);
        compare(v.contentY, v.originY);
    }

    function test_scrollingNeverHighlightsARow() {
        const v = createTemporaryObject(pressList, testCase);
        // A finger rests a moment before it starts to move.
        mousePress(v, 270, 600);
        wait(60);
        for (let y = 590; y >= 400; y -= 10)
            mouseMove(v, 270, y, 8);
        mouseRelease(v, 270, 400);
        tryVerify(() => !v.moving);
        verify(!v.rowHighlighted);
    }

    function test_aHeldPressHighlights() {
        const v = createTemporaryObject(pressList, testCase);
        mousePress(v, 270, 600);
        wait(Fling.tapTimeout / 2);
        verify(!v.rowHighlighted);
        tryVerify(() => v.rowHighlighted, Fling.tapTimeout * 3);
        mouseRelease(v, 270, 600);
    }

    function test_aQuickTapClicksAndFlashes() {
        const v = createTemporaryObject(pressList, testCase);
        mouseClick(v, 270, 600);
        verify(v.rowClicked);
        const row = v.itemAt(270, 600 + v.contentY);
        verify(row._showPress);
    }

    function test_aFlingLeavesAtTheFingersSpeed_data() {
        return views_data();
    }

    // 20 px every 16 ms is 1250 px/s.
    function test_aFlingLeavesAtTheFingersSpeed(data) {
        const v = createTemporaryObject(data.view, testCase);
        let speed = 0;
        v.flickStarted.connect(() => Qt.callLater(() => speed = Math.abs(v.verticalVelocity)));
        mousePress(v, 270, 900);
        for (let y = 880; y >= 600; y -= 20)
            mouseMove(v, 270, y, 16);
        mouseRelease(v, 270, 600, Qt.LeftButton, Qt.NoModifier, 1);
        tryVerify(() => speed > 0);
        verify(speed > 1250 * 0.85 && speed < 1250 * 1.25, "left at " + speed + " px/s");
    }

    // A press that stops a moving view only stops it. Flickable filters a
    // press while it moves (Qt 6.8 and later); FlingStopper's own part is the
    // moment after the fling ends, tested below.
    function test_aPressThatStopsAFlingDoesNotClick() {
        const v = createTemporaryObject(pressList, testCase);
        v.flick(0, -600);
        verify(v.moving);
        touchEvent(v).press(0, v, 270, 480).commit();
        wait(50);
        touchEvent(v).release(0, v, 270, 480).commit();
        verify(!v.rowClicked);
        wait(Fling.tapTimeout * 2);
        verify(!v.rowHighlighted);
        tryVerify(() => !v.moving);
        touchEvent(v).press(0, v, 270, 480).commit();
        touchEvent(v).release(0, v, 270, 480).commit();
        verify(v.rowClicked);
    }

    // Nor while it springs back from past its end.
    function test_aPressDuringTheReboundDoesNotClick() {
        const v = createTemporaryObject(pressList, testCase, {
            boundsBehavior: Flickable.DragAndOvershootBounds
        });
        v.flick(0, 4000);
        tryVerify(() => v.verticalOvershoot < 0);
        tryVerify(() => v.verticalOvershoot > -2 && v.moving, 3000, "rebounding");
        touchEvent(v).press(0, v, 270, 480).commit();
        wait(50);
        touchEvent(v).release(0, v, 270, 480).commit();
        verify(!v.rowClicked);
    }

    // And as the fling dies away below Qt's own threshold.
    function test_aPressAtTheEndOfAFlingDoesNotClick() {
        const v = createTemporaryObject(pressList, testCase);
        v.flick(0, -1500);
        tryVerify(() => v.moving && Math.abs(v.verticalVelocity) < 80, 3000);
        touchEvent(v).press(0, v, 270, 480).commit();
        wait(50);
        touchEvent(v).release(0, v, 270, 480).commit();
        verify(!v.rowClicked);
    }

    // A press that lands as the fling ends was aimed at moving content: the
    // finger came down a frame or two before the view saw it.
    function test_aPressAsTheFlingEndsDoesNotClick() {
        const v = createTemporaryObject(pressList, testCase);
        let ended = false;
        v.movementEnded.connect(() => {
            ended = true;
            touchEvent(v).press(0, v, 270, 480).commit();
            touchEvent(v).release(0, v, 270, 480).commit();
        });
        v.flick(0, -1500);
        tryVerify(() => ended, 5000);
        verify(!v.rowClicked);
        wait(Fling.flingTapGuard * 3);
        touchEvent(v).press(0, v, 270, 480).commit();
        touchEvent(v).release(0, v, 270, 480).commit();
        verify(v.rowClicked);
    }

    // The ambience picker's grid: a press as its fling ends picks nothing.
    function test_aPressAsAGridFlingEndsPicksNothing() {
        const v = createTemporaryObject(pressGrid, testCase);
        let ended = false;
        v.movementEnded.connect(() => {
            ended = true;
            touchEvent(v).press(0, v, 135, 480).commit();
            touchEvent(v).release(0, v, 135, 480).commit();
        });
        v.flick(0, -1500);
        tryVerify(() => ended, 5000);
        verify(!v.cellClicked);
        wait(Fling.flingTapGuard * 3);
        touchEvent(v).press(0, v, 135, 480).commit();
        touchEvent(v).release(0, v, 135, 480).commit();
        verify(v.cellClicked);
    }

    Component {
        id: pulleyFlickable

        SilicaFlickable {
            width: 540
            height: 960
            contentHeight: height

            PullDownMenu {
                objectName: "pullDown"

                MenuItem {
                    text: "A"
                }
            }
            PushUpMenu {
                objectName: "pushUp"

                MenuItem {
                    text: "B"
                }
            }
        }
    }

    Component {
        id: pulleyList

        SilicaListView {
            width: 540
            height: 960
            model: 30
            delegate: ListItem {
                width: 540
                contentHeight: 80
            }

            PullDownMenu {
                objectName: "pullDown"

                MenuItem {
                    text: "A"
                }
            }
            PushUpMenu {
                objectName: "pushUp"

                MenuItem {
                    text: "B"
                }
            }
        }
    }

    Component {
        id: pulleyGrid

        SilicaGridView {
            width: 540
            height: 960
            cellWidth: 270
            cellHeight: 80
            model: 60
            delegate: GridItem {
                width: 270
                contentHeight: 80
            }

            PullDownMenu {
                objectName: "pullDown"

                MenuItem {
                    text: "A"
                }
            }
            PushUpMenu {
                objectName: "pushUp"

                MenuItem {
                    text: "B"
                }
            }
        }
    }

    // As the photo viewer: a horizontal slideshow in a vertical page.
    Component {
        id: pulleyAroundSlides

        SilicaFlickable {
            width: 540
            height: 960
            contentHeight: height

            PullDownMenu {
                objectName: "pullDown"

                MenuItem {
                    text: "A"
                }
            }

            SilicaListView {
                anchors.fill: parent
                orientation: ListView.Horizontal
                snapMode: ListView.SnapOneItem
                model: 3
                delegate: Item {
                    width: 540
                    height: 960
                }
            }
        }
    }

    // A drag keeps the finger's point under it, not the drag distance behind.
    function test_aDragFollowsTheFinger() {
        const v = createTemporaryObject(list, testCase);
        mousePress(v, 270, 600);
        for (let y = 590; y >= 400; y -= 10)
            mouseMove(v, 270, y, 16);
        compare(v.contentY, 200);
        mouseRelease(v, 270, 400, Qt.LeftButton, Qt.NoModifier, 200);
    }

    // ...and pulley menus still open, at either end, in every view.
    function test_aPulleyMenuOpens_data() {
        return [
            {
                tag: "flickable",
                view: pulleyFlickable
            },
            {
                tag: "list",
                view: pulleyList
            },
            {
                tag: "grid",
                view: pulleyGrid
            },
            {
                tag: "around a horizontal view",
                view: pulleyAroundSlides
            }
        ];
    }

    function test_aPulleyMenuOpens(data) {
        const v = createTemporaryObject(data.view, testCase);
        const down = findChild(v, "pullDown");
        mousePress(v, 270, 200);
        for (let y = 220; y <= 600; y += 40)
            mouseMove(v, 270, y, 16);
        verify(down.active, "pull-down");
        mouseRelease(v, 270, 600);
        tryVerify(() => !v.moving, 3000);
        const up = findChild(v, "pushUp");
        if (!up)
            return;
        down.close(true);
        v.contentY = v.contentHeight - v.height + v.originY;
        tryVerify(() => v.atYEnd && !down.active);
        mousePress(v, 270, 760);
        for (let y = 740; y >= 360; y -= 40)
            mouseMove(v, 270, y, 16);
        verify(up.active, "push-up");
        mouseRelease(v, 270, 360);
    }

    // Pacific's carry: a fling caught and flung again the same way adds the
    // speed it was caught at.
    function test_aRepeatedFlingSpeedsUp() {
        const v = createTemporaryObject(list, testCase, {
            model: 2000
        });
        // The tracker's clock moves only with the finger, so a loaded
        // machine's timers change neither a fling's speed nor its catch.
        let ms = 0;
        Velocity.now = () => ms;
        // The speed a fling leaves at, on its first frame.
        let left = 0;
        v.contentYChanged.connect(() => {
            if (v.flicking && !left)
                left = v.verticalVelocity;
        });
        // 20 px every 2.5 ms is 8000 px/s.
        function swipe() {
            touchEvent(v).press(0, v, 270, 900).commit();
            for (let y = 880; y >= 600; y -= 20) {
                wait(16);
                ms += 2.5;
                touchEvent(v).move(0, v, 270, y).commit();
            }
            left = 0;
            touchEvent(v).release(0, v, 270, 600).commit();
            tryVerify(() => left > 0);
            return left;
        }
        const first = swipe();
        const second = swipe();
        verify(second > first * 1.5, "second fling " + second + " after " + first);
    }

    // A finger that stops before it lifts doesn't fling.
    function test_aPauseBeforeTheLiftDoesNotFling() {
        const v = createTemporaryObject(list, testCase);
        touchEvent(v).press(0, v, 270, 900).commit();
        for (let y = 880; y >= 600; y -= 20) {
            wait(16);
            touchEvent(v).move(0, v, 270, y).commit();
        }
        wait(80);
        touchEvent(v).release(0, v, 270, 600).commit();
        wait(50);
        verify(!v.flicking);
    }
}
