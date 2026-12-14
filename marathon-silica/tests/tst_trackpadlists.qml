import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import "../Marathon/Silica/TrackpadLists.js" as TrackpadLists

// The trackpad in a list: the app's runner sends its steps as arrow keys while a
// list is on screen; the first shows the selection, the next move it a row.
TestCase {
    id: testCase
    name: "TrackpadLists"
    when: windowShown
    visible: true
    width: 540
    height: 960

    // Stands in for the app runner's MarathonTrackpad.
    QtObject {
        id: runner
        property bool selecting: false
    }

    Component {
        id: listApp
        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Page {
                    SilicaListView {
                        objectName: "list"
                        anchors.fill: parent
                        model: 40
                        delegate: ListItem {
                            required property int index
                            objectName: "row" + index
                            onClicked: parent.parent.opened = index
                            Label {
                                text: "Row " + parent.index
                            }
                        }
                        property int opened: -1
                    }
                }
            }
        }
    }

    Component {
        id: plainListApp
        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Page {
                    SilicaListView {
                        objectName: "list"
                        anchors.fill: parent
                        model: 10
                        delegate: Label {
                            text: "Bubble"
                        }
                    }
                }
            }
        }
    }

    Component {
        id: gridApp
        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Page {
                    SilicaGridView {
                        objectName: "grid"
                        anchors.fill: parent
                        cellWidth: 180
                        cellHeight: 180
                        model: 90
                        delegate: BackgroundItem {
                            required property int index
                            objectName: "cell" + index
                            width: 180
                            height: 180
                            onClicked: parent.parent.opened = index
                            Label {
                                text: "Cell"
                            }
                        }
                        property int opened: -1
                    }
                }
            }
        }
    }

    Component {
        id: settingsApp
        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Page {
                    SilicaFlickable {
                        objectName: "flick"
                        anchors.fill: parent
                        contentHeight: column.height
                        trackpadSelects: true
                        focus: true
                        Column {
                            id: column
                            width: parent.width
                            TextSwitch {
                                objectName: "switch"
                                text: "Wi-Fi"
                            }
                            ComboBox {
                                objectName: "combo"
                                width: parent.width
                                label: "Theme"
                                currentIndex: 0
                                menu: ContextMenu {
                                    MenuItem {
                                        text: "Light"
                                    }
                                    MenuItem {
                                        text: "Dark"
                                    }
                                }
                            }
                            Slider {
                                objectName: "slider"
                                width: parent.width
                                label: "Volume"
                                minimumValue: 0
                                maximumValue: 10
                                stepSize: 1
                                value: 5
                            }
                            Button {
                                objectName: "button"
                                text: "Reset"
                                property int presses: 0
                                onClicked: presses++
                            }
                            Label {
                                width: parent.width
                                height: 1500
                                text: "Long print below the last control"
                            }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: dialogApp
        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Dialog {
                    property int accepts: 0
                    onAccepted: accepts++
                    SilicaFlickable {
                        objectName: "flick"
                        anchors.fill: parent
                        contentHeight: column.height
                        trackpadSelects: true
                        Column {
                            id: column
                            width: parent.width
                            DialogHeader {}
                            Repeater {
                                model: 7
                                BackgroundItem {
                                    required property int index
                                    objectName: "day" + index
                                    width: parent.width
                                    height: 100
                                    property bool picked: false
                                    onClicked: picked = !picked
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: headerOnlyApp
        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Page {
                    SilicaListView {
                        id: categories
                        objectName: "list"
                        anchors.fill: parent
                        model: 0
                        property int opened: -1
                        header: Column {
                            width: categories.width
                            PageHeader {
                                title: "Music"
                            }
                            Repeater {
                                model: 4
                                ListItem {
                                    required property int index
                                    objectName: "category" + index
                                    onClicked: categories.opened = index
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: headerAndRowsApp
        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Page {
                    SilicaListView {
                        id: rows
                        objectName: "list"
                        anchors.fill: parent
                        model: 20
                        header: Column {
                            width: rows.width
                            TextSwitch {
                                objectName: "switch0"
                                text: "All apps"
                            }
                            TextSwitch {
                                objectName: "switch1"
                                text: "New apps"
                            }
                        }
                        delegate: ListItem {
                            required property int index
                            objectName: "row" + index
                        }
                    }
                }
            }
        }
    }

    Component {
        id: controlsApp
        ApplicationWindow {
            width: 540
            height: 600
            initialPage: Component {
                Page {
                    SilicaFlickable {
                        objectName: "flick"
                        anchors.fill: parent
                        contentHeight: column.height
                        trackpadSelects: true
                        focus: true
                        Column {
                            id: column
                            width: parent.width
                            SearchField {
                                objectName: "search"
                                width: parent.width
                            }
                            Repeater {
                                model: 12
                                ListItem {
                                    required property int index
                                    objectName: "entry" + index
                                    contentHeight: 120
                                    Label {
                                        text: "Entry " + parent.index
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    function open(component) {
        const a = createTemporaryObject(component, testCase);
        tryVerify(() => a.pageStack.currentPage !== null);
        tryCompare(a.pageStack.currentPage, "status", PageStatus.Active);
        tryVerify(() => a.pageStack.currentPage.activeFocus || a.activeFocusItem !== null);
        return a;
    }

    function test_aListOnScreenIsAStepList() {
        const a = open(listApp);
        const list = findChild(a.pageStack.currentPage, "list");
        tryVerify(() => list._trackpadList);
        compare(TrackpadLists.current(), list);
        // The runner's flag says whether any view takes the steps.
        TrackpadLists.want(list, false, runner);
        verify(!runner.selecting);
        TrackpadLists.want(list, true, runner);
        verify(runner.selecting);
        TrackpadLists.want(list, false, runner);
        verify(!runner.selecting);
    }

    function test_rowsThatTakeNoSelectionAreNot() {
        const a = open(plainListApp);
        const list = findChild(a.pageStack.currentPage, "list");
        verify(!list._trackpadList);
    }

    function test_firstStepShowsTheSelectionThenStepsMoveIt() {
        const a = open(listApp);
        const page = a.pageStack.currentPage;
        const list = findChild(page, "list");
        tryVerify(() => list._trackpadList);
        page.forceActiveFocus();
        list.contentY = 600;
        keyClick(Qt.Key_Down);
        const top = list.indexAt(10, list.contentY + 1);
        compare(list.currentIndex, top, "the top row in view, not the first row");
        verify(list.currentItem.activeFocus);
        keyClick(Qt.Key_Down);
        compare(list.currentIndex, top + 1);
        keyClick(Qt.Key_Return);
        compare(list.opened, top + 1);
    }

    function test_aTouchScrollPutsTheSelectionAway() {
        const a = open(listApp);
        const page = a.pageStack.currentPage;
        const list = findChild(page, "list");
        tryVerify(() => list._trackpadList);
        list._trackpadReveal();
        verify(list.currentItem.activeFocus);
        list.movementStarted();
        verify(!list.currentItem.activeFocus);
        verify(page.activeFocus);
    }

    function test_controlsStepOverTheSearchField() {
        const a = open(controlsApp);
        const flick = findChild(a.pageStack.currentPage, "flick");
        tryVerify(() => flick._trackpadList);
        flick.forceActiveFocus();
        keyClick(Qt.Key_Down);
        verify(findChild(flick, "entry0").activeFocus, "the first entry, past the search field");
        keyClick(Qt.Key_Down);
        verify(findChild(flick, "entry1").activeFocus);
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Up);
        verify(findChild(flick, "entry0").activeFocus, "the first stays first");
        for (let i = 0; i < 8; ++i)
            keyClick(Qt.Key_Down);
        const entry = findChild(flick, "entry8");
        verify(entry.activeFocus);
        tryVerify(() => {
            const y = entry.mapToItem(flick.contentItem, 0, 0).y;
            return y >= flick.contentY && y + entry.height <= flick.contentY + flick.height;
        }, 2000, "scrolled into view");
    }

    function test_aListCanKeepScrolling() {
        const a = open(listApp);
        const list = findChild(a.pageStack.currentPage, "list");
        tryVerify(() => list._trackpadList);
        list.trackpadSelects = false;
        verify(!list._trackpadList);
        verify(TrackpadLists.current() !== list);
    }

    function test_aListDoesNotStepSideways() {
        const a = open(listApp);
        const page = a.pageStack.currentPage;
        const list = findChild(page, "list");
        tryVerify(() => list._trackpadList);
        page.forceActiveFocus();
        keyClick(Qt.Key_Right);
        verify(!list.currentItem.activeFocus);
        verify(page.activeFocus);
    }

    function test_aGridOnScreenIsAStepList() {
        const a = open(gridApp);
        const grid = findChild(a.pageStack.currentPage, "grid");
        tryVerify(() => grid._trackpadList);
        compare(TrackpadLists.current(), grid);
    }

    function test_gridFirstStepShowsTheTopLeftCellThenStepsMoveIt() {
        const a = open(gridApp);
        const page = a.pageStack.currentPage;
        const grid = findChild(page, "grid");
        tryVerify(() => grid._trackpadList);
        page.forceActiveFocus();
        grid.contentY = 950;
        const columns = Math.floor(grid.width / grid.cellWidth);
        const top = grid.indexAt(grid.contentX + grid.cellWidth / 2, grid.contentY + 1);
        verify(top > 0);
        keyClick(Qt.Key_Right);
        compare(grid.currentIndex, top, "the top-left cell in view, not the first cell");
        verify(grid.currentItem.activeFocus);
        keyClick(Qt.Key_Right);
        compare(grid.currentIndex, top + 1);
        keyClick(Qt.Key_Down);
        compare(grid.currentIndex, top + 1 + columns);
        keyClick(Qt.Key_Left);
        compare(grid.currentIndex, top + columns);
        keyClick(Qt.Key_Up);
        compare(grid.currentIndex, top);
        keyClick(Qt.Key_Return);
        compare(grid.opened, top);
    }

    function test_aTouchScrollPutsTheGridSelectionAway() {
        const a = open(gridApp);
        const page = a.pageStack.currentPage;
        const grid = findChild(page, "grid");
        tryVerify(() => grid._trackpadList);
        grid._trackpadReveal();
        verify(grid.currentItem.activeFocus);
        grid.movementStarted();
        verify(!grid.currentItem.activeFocus);
        verify(page.activeFocus);
    }

    // Up and Down step on past a combo box or slider; Left and Right still
    // move the slider, and the click works each control.
    function test_controlsTakeTheClickAndLeaveTheSteps() {
        const a = open(settingsApp);
        const flick = findChild(a.pageStack.currentPage, "flick");
        const toggle = findChild(flick, "switch");
        const combo = findChild(flick, "combo");
        const slider = findChild(flick, "slider");
        const button = findChild(flick, "button");
        tryVerify(() => flick._trackpadList);
        flick.forceActiveFocus();
        keyClick(Qt.Key_Down);
        verify(toggle.activeFocus);
        keyClick(Qt.Key_Return);
        verify(toggle.checked);
        keyClick(Qt.Key_Down);
        verify(combo.activeFocus);
        keyClick(Qt.Key_Down);
        verify(slider.activeFocus);
        compare(combo.currentIndex, 0);
        keyClick(Qt.Key_Right);
        compare(slider.value, 6);
        keyClick(Qt.Key_Down);
        verify(button.activeFocus);
        compare(slider.value, 6);
        keyClick(Qt.Key_Return);
        compare(button.presses, 1);
        // Past the last control the page scrolls on to what is below it.
        const before = flick.contentY;
        keyClick(Qt.Key_Down);
        verify(button.activeFocus);
        verify(flick.contentY > before, "scrolled on past the last control");
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Up);
        verify(combo.activeFocus);
        compare(slider.value, 6);
        keyClick(Qt.Key_Return);
        tryVerify(() => combo.menu.active);
    }

    function test_aDialogShowsTheSelectionToo() {
        const a = open(dialogApp);
        const dialog = a.pageStack.currentPage;
        const flick = findChild(dialog, "flick");
        tryVerify(() => flick._trackpadList);
        dialog.forceActiveFocus();
        keyClick(Qt.Key_Down);
        const day = findChild(flick, "day0");
        verify(day.activeFocus);
        keyClick(Qt.Key_Return);
        verify(day.picked);
        compare(dialog.accepts, 0, "the click works the selection, not the dialog");
    }

    function test_aHeaderOfRowsIsTheList() {
        const a = open(headerOnlyApp);
        const page = a.pageStack.currentPage;
        const list = findChild(page, "list");
        tryVerify(() => list._trackpadList);
        page.forceActiveFocus();
        keyClick(Qt.Key_Down);
        verify(findChild(list, "category0").activeFocus);
        keyClick(Qt.Key_Down);
        verify(findChild(list, "category1").activeFocus);
        keyClick(Qt.Key_Return);
        compare(list.opened, 1);
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Up);
        verify(findChild(list, "category0").activeFocus, "the first stays first");
        for (let i = 0; i < 5; ++i)
            keyClick(Qt.Key_Down);
        verify(findChild(list, "category3").activeFocus, "the last stays last");
    }

    function test_headerControlsStepIntoTheRows() {
        const a = open(headerAndRowsApp);
        const page = a.pageStack.currentPage;
        const list = findChild(page, "list");
        tryVerify(() => list._trackpadList);
        page.forceActiveFocus();
        keyClick(Qt.Key_Down);
        verify(findChild(list, "switch0").activeFocus, "the top stop in view is in the header");
        keyClick(Qt.Key_Down);
        verify(findChild(list, "switch1").activeFocus);
        keyClick(Qt.Key_Down);
        compare(list.currentIndex, 0);
        verify(list.currentItem.activeFocus);
        keyClick(Qt.Key_Down);
        compare(list.currentIndex, 1);
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Up);
        verify(findChild(list, "switch1").activeFocus, "up from the first row goes back into the header");
        keyClick(Qt.Key_Return);
        verify(findChild(list, "switch1").checked);
    }

    // A list whose model was reset has no current row: it still takes part.
    function test_aListWithNoCurrentRowTakesPart() {
        const a = open(listApp);
        const page = a.pageStack.currentPage;
        const list = findChild(page, "list");
        tryVerify(() => list._trackpadList);
        list.currentIndex = -1;
        verify(list.currentItem === null);
        verify(list._trackpadList);
        page.forceActiveFocus();
        keyClick(Qt.Key_Down);
        compare(list.currentIndex, list.indexAt(10, list.contentY + 1));
        verify(list.currentItem.activeFocus);
    }
}

