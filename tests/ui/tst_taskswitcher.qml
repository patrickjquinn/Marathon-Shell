pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica
import "../../shell/qml/components"

TestCase {
    id: tc

    name: "TaskSwitcher"
    when: windowShown
    width: 1920
    height: 1140

    property var switcher: null
    property var grid: null

    Component {
        id: switcherComponent

        MarathonTaskSwitcher {
            height: tc.height
        }
    }

    function open(width, tasks) {
        Tasks.clear();
        for (let i = 0; i < tasks; ++i)
            Tasks.append({
                taskId: "task" + i,
                appId: "app" + i,
                title: "App " + i,
                icon: "",
                type: "marathon",
                surfaceId: -1
            });
        switcher = createTemporaryObject(switcherComponent, tc, {
            width: width * Silica.Theme.pixelRatio
        });
        grid = findChild(switcher, "taskGrid");
        tryCompare(grid, "count", tasks);
        waitForRendering(switcher);
    }

    function firstShown() {
        return Math.round((grid.contentY - grid.originY) / grid.pageHeight) * grid.perPage;
    }

    function test_aPhoneShowsTwoColumns() {
        open(540, 6);
        compare(grid.columns, 2);
        compare(grid.cellWidth, Math.floor(grid.width / 2));
    }

    function test_aWideScreenShowsMoreColumns() {
        open(1600, 6);
        compare(grid.columns, 4);
        compare(grid.cellWidth, Math.floor(grid.width / 4));
    }

    function test_theViewedTaskStaysInViewWhenTheLayoutChanges() {
        open(540, 20);
        const perPhonePage = grid.perPage;
        grid.showPage(3);
        tryCompare(grid, "contentY", grid.originY + 3 * grid.pageHeight);
        const viewed = 3 * perPhonePage;
        switcher.width = 1600 * Silica.Theme.pixelRatio;
        tryCompare(grid, "columns", 4);
        waitForRendering(switcher);
        const first = firstShown();
        verify(viewed >= first && viewed < first + grid.perPage, viewed + " not in " + first);
        switcher.width = 540 * Silica.Theme.pixelRatio;
        tryCompare(grid, "columns", 2);
        waitForRendering(switcher);
        compare(firstShown(), viewed);
    }

    // Opening one app must not rebuild the others' cards.
    function test_aChangeKeepsTheOtherCards() {
        open(540, 5);
        const cards = [0, 1, 2, 3, 4].map(i => grid.itemAtIndex(i));
        Tasks.insert(0, {
            taskId: "new",
            appId: "new",
            title: "New",
            icon: "",
            type: "marathon",
            surfaceId: -1
        });
        tryCompare(grid, "count", 6);
        waitForRendering(switcher);
        for (let i = 0; i < 5; ++i)
            compare(grid.itemAtIndex(i + 1), cards[i]);
        Tasks.move(3, 0, 1);
        waitForRendering(switcher);
        compare(grid.itemAtIndex(0), cards[2]);
        tryCompare(grid.itemAtIndex(0), "opacity", 1);
        compare(firstShown(), 0);
    }

    // The list's own fades leave a card unseen, or a closed one behind, when
    // another change comes while one runs: the cards do their own.
    function test_theListFadesNoCard() {
        open(540, 2);
        verify(!grid.add && !grid.remove);
    }

    function test_arrowsMoveAcrossTheRow() {
        open(1600, 10);
        switcher.selected = 0;
        compare(switcher.trackpadStep(1, 0), 0);
        compare(switcher.selected, 1);
        switcher.trackpadStep(1, 0);
        switcher.trackpadStep(1, 0);
        compare(switcher.selected, 3);
        compare(switcher.trackpadStep(1, 0), 1);
        switcher.trackpadStep(0, 1);
        compare(switcher.selected, 7);
    }
}
