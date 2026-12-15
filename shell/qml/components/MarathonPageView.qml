pragma ComponentBehavior: Bound

import MarathonOS.Shell
import QtQuick
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica
import "../core/LauncherGrid.js" as LauncherGrid

Item {
    id: pageViewContainer

    property alias currentIndex: pageView.currentIndex
    property alias currentPage: pageView.currentPage
    property alias isGestureActive: pageView.isGestureActive
    property alias count: pageView.count
    property alias pageCount: pageView.pageCount
    property real searchPullProgress: 0
    property int internalAppGridPage: 0
    property var compositor: null
    property bool initialPageSet: false
    // The grid has its apps and the view sits on the home page.
    readonly property bool homeReady: initialPageSet && !forceIndexTimer.running
    property bool hubOverlayOpen: false
    // What the Hub page frosts, bottom to top.
    property var hubBackdrops: []
    // App management mode, across every grid page.
    property bool appEditing: false
    // Apps being uninstalled: id → {name, since}.
    property var removingApps: ({})
    // The trackpad's selection: a cell on the grid page on screen, -1 for none.
    property int selected: -1
    // The trackpad moves the selection, rather than scrolling.
    readonly property bool trackpadNavigates: !appEditing && !hubOverlayOpen

    function _hub() {
        const loader = pageView.itemAtIndex(0) as Loader;
        return loader ? loader.item as MarathonHub : null;
    }

    function _frames() {
        const loader = pageView.itemAtIndex(1) as Loader;
        return loader ? loader.item as MarathonTaskSwitcher : null;
    }

    function _grid() {
        const loader = pageView.itemAtIndex(pageView.currentIndex) as Loader;
        return loader ? loader.item as MarathonAppGrid : null;
    }

    // One step of the trackpad. The first only shows where the selection is;
    // past a page's side it turns the page, past the first page's left side
    // it goes to Frames and on to the Hub, as BlackBerry 10 did.
    function trackpadStep(dx, dy) {
        selectionTimeout.restart();
        // The rest of the swipe that turned the page is spent there.
        if (crossHold.running && (dx !== 0 || dy !== 0)) {
            crossHold.restart();
            return;
        }
        if (pageView.currentIndex === 0) {
            const hub = _hub();
            if ((hub ? hub.trackpadStep(dx, dy) : dx) > 0) {
                if (hub)
                    hub.selected = -1;
                pageView.currentIndex = 1;
                const frames = _frames();
                if (frames)
                    frames.trackpadStep(0, 0, false);
                holdTrackpad();
                HapticManager.light();
            }
            return;
        }
        if (pageView.currentIndex === 1) {
            const frames = _frames();
            const past = frames ? frames.trackpadStep(dx, dy, false) : dx;
            if (past < 0) {
                if (frames)
                    frames.selected = -1;
                pageView.currentIndex = 0;
                const hub = _hub();
                if (hub)
                    hub.trackpadStep(0, 0);
                holdTrackpad();
                HapticManager.light();
            } else if (past > 0) {
                if (frames)
                    frames.selected = -1;
                pageView.currentIndex = 2;
                selected = 0;
                holdTrackpad();
                HapticManager.light();
            }
            return;
        }
        const grid = _grid();
        if (grid === null)
            return;
        if (grid.pageItemCount === 0) {
            if (dx < 0)
                _turnPage(-1, 0);
            return;
        }
        const count = grid.pageItemCount;
        const cols = grid.columns;
        if (selected < 0 || selected >= count) {
            selected = 0;
            return;
        }
        const row = Math.floor(selected / cols);
        const col = selected % cols;
        let next = selected;
        if (dx !== 0) {
            const c = col + dx;
            if (c < 0 || (dx > 0 && (c >= cols || selected + 1 >= count))) {
                _turnPage(dx, row);
                return;
            }
            next = row * cols + c;
        } else if (dy !== 0) {
            const r = row + dy;
            if (r < 0)
                return;
            next = Math.min(r * cols + col, count - 1);
            if (r * cols >= count)
                return;
        }
        if (next !== selected) {
            selected = next;
            HapticManager.light();
        }
    }

    // To the next or previous page, onto the same row at its near side.
    function _turnPage(direction, row) {
        const target = pageView.currentIndex + direction;
        if (target === 1) {
            selected = -1;
            pageView.currentIndex = 1;
            const frames = _frames();
            if (frames)
                frames.trackpadStep(0, 0, true);
            holdTrackpad();
            HapticManager.light();
            return;
        }
        if (target < 2 || target >= pageView.count)
            return;
        const perPage = pageView._itemsPerPage;
        const cols = _grid().columns;
        const count = Math.max(0, Math.min(perPage, sharedAppModel.count - (target - 2) * perPage));
        if (count === 0)
            return;
        pageView.currentIndex = target;
        selected = Math.min(row * cols + (direction > 0 ? 0 : cols - 1), count - 1);
        holdTrackpad();
        HapticManager.light();
    }

    // The press opens the selected app; with nothing selected it shows the
    // selection.
    function trackpadActivate() {
        if (pageView.currentIndex === 0) {
            const hub = _hub();
            if (hub)
                hub.trackpadActivate();
            return;
        }
        if (pageView.currentIndex === 1) {
            const frames = _frames();
            if (frames && frames.selected >= 0)
                frames.trackpadActivate();
            else if (frames)
                frames.trackpadStep(0, 0, false);
            return;
        }
        const grid = _grid();
        if (grid === null)
            return;
        if (selected < 0) {
            trackpadStep(0, 0);
            return;
        }
        const index = selected;
        selected = -1;
        grid.launchAt(index);
    }

    // After the trackpad turns a page, its steps stop there until it has
    // been still a moment: a new swipe goes on.
    function holdTrackpad() {
        crossHold.restart();
    }

    Timer {
        id: crossHold

        interval: 300
    }

    // The selection fades when the trackpad has been left alone a while.
    Timer {
        id: selectionTimeout

        interval: 15000
        onTriggered: {
            pageViewContainer.selected = -1;
            const frames = pageViewContainer._frames();
            if (frames)
                frames.selected = -1;
            const hub = pageViewContainer._hub();
            if (hub)
                hub.selected = -1;
        }
    }

    signal hubVisible(bool visible)
    signal framesVisible(bool visible)
    signal appLaunched(var app)
    signal uninstallFailed(string name)
    // A part-pulled search, its gesture lost, is put back.
    signal searchPullReset

    function resetSearchPull() {
        searchPullProgress = 0;
        searchPullReset();
    }

    function uninstall(app) {
        if (!AppModel.uninstall(app.id)) {
            pageViewContainer.uninstallFailed(app.name);
            return;
        }
        HapticManager.medium();
        const next = Object.assign({}, pageViewContainer.removingApps);
        next[app.id] = {
            "name": app.name,
            "since": Date.now()
        };
        pageViewContainer.removingApps = next;
    }

    // An uninstall that has not taken the app away after a while failed.
    Timer {
        interval: 1000
        repeat: true
        running: Object.keys(pageViewContainer.removingApps).length > 0
        onTriggered: {
            const next = {};
            for (const id in pageViewContainer.removingApps) {
                const entry = pageViewContainer.removingApps[id];
                if (!AppModel.findById(id).id)
                    continue;
                if (Date.now() - entry.since > 60000) {
                    pageViewContainer.uninstallFailed(entry.name);
                    continue;
                }
                next[id] = entry;
            }
            pageViewContainer.removingApps = next;
        }
    }

    // Back over the Hub: true when the Hub closed something of its own.
    function closeHubOverlay() {
        const loader = pageView.itemAtIndex(0) as Loader;
        const hub = loader ? loader.item as MarathonHub : null;
        return hub !== null && hub.closeOverlay();
    }

    function _dismissHubOverlay() {
        const loader = pageView.itemAtIndex(0) as Loader;
        const hub = loader ? loader.item as MarathonHub : null;
        if (hub !== null)
            hub.dismissOverlay();
    }

    // The app grid page on screen builds in.
    function playEntrance() {
        const loader = pageView.itemAtIndex(pageView.currentIndex) as Loader;
        const grid = loader ? loader.item as MarathonAppGrid : null;
        if (grid !== null)
            grid.playEntrance();
    }

    function incrementCurrentIndex() {
        pageView.incrementCurrentIndex();
    }

    // Puts a page on screen at once, without the slide: for a page shown under an app.
    function jumpToIndex(index) {
        var duration = pageView.highlightMoveDuration;
        pageView.highlightMoveDuration = 0;
        pageView.currentIndex = index;
        pageView.positionViewAtIndex(index, ListView.Beginning);
        pageView.highlightMoveDuration = duration;
    }

    function decrementCurrentIndex() {
        pageView.decrementCurrentIndex();
    }

    function navigateToPage(page) {
        // page === -2: Hub (currentIndex 0)
        // page === -1: Active Frames / TaskSwitcher (currentIndex 1)
        // page >=  0: app-grid page N (currentIndex = N + 2)
        if (page === -2) {
            pageView.currentIndex = 0;
        } else if (page === -1) {
            pageView.currentIndex = 1;
        } else if (page >= 0) {
            pageViewContainer.internalAppGridPage = page;
            pageView.currentIndex = page + 2;
            Qt.callLater(function () {
                var loader = pageView.itemAtIndex(page + 2) as Loader;
                if (loader && loader.item)
                    pageViewContainer._navigateGridToPage(loader.item, page);
            });
        }
    }

    function _navigateGridToPage(grid, page) {
        if (typeof grid.navigateToPage === 'function')
            grid.navigateToPage(page);
    }

    // Head-shake feedback for discrete-swipe events that hit a boundary.
    // Plasma Mobile gesture revamp (Akademy 2024): a failed gesture must
    // teach, never no-op. direction: -1 nudges right (nothing further left),
    // +1 nudges left.
    function nudgeAtBoundary(direction) {
        nudgeAnimation.stop();
        nudgeAnimation.fromX = pageView.contentX;
        nudgeAnimation.peakX = pageView.contentX + direction * Silica.Theme.paddingLarge;
        nudgeAnimation.start();
    }

    SequentialAnimation {
        id: nudgeAnimation

        property real fromX: 0
        property real peakX: 0

        NumberAnimation {
            target: pageView
            property: "contentX"
            to: nudgeAnimation.peakX
            duration: MMotion.ms(110)
            easing.type: Easing.OutCubic
        }
        NumberAnimation {
            target: pageView
            property: "contentX"
            to: nudgeAnimation.fromX
            duration: MMotion.ms(200)
            easing.type: Easing.OutCubic
        }
    }

    Component.onCompleted: {}

    Timer {
        id: forceIndexTimer

        interval: 100
        repeat: false
        onTriggered: {
            Logger.info("PageView", "Forcing view to home (App Grid page 0 at index 2)");
            pageView.currentIndex = 2;
            pageView.positionViewAtIndex(2, ListView.Center);
        }
    }

    FilteredAppModel {
        id: sharedAppModel

        onCountChanged: {
            if (!pageViewContainer.initialPageSet && count > 0) {
                Logger.info("PageView", "Model loaded with " + count + " apps. Scheduling index force.");
                forceIndexTimer.restart();
                pageViewContainer.initialPageSet = true;
            }
        }
        Component.onCompleted: {
            if (count > 0 && !pageViewContainer.initialPageSet) {
                Logger.info("PageView", "Model already loaded. Scheduling index force.");
                forceIndexTimer.restart();
                pageViewContainer.initialPageSet = true;
            }
        }
    }

    ListView {
        id: pageView

        objectName: "pageList"
        // currentPage exposes the app-grid page number (0-based).
        // Hub is at index 0 → currentPage -2.
        // Frames (task switcher) at index 1 → currentPage -1.
        // App-grid pages start at index 2 → currentPage 0, 1, 2…
        property int currentPage: currentIndex - 2
        property bool isGestureActive: false
        property int _itemsPerPage: LauncherGrid.columns(Window.contentItem && Window.contentItem.width > 0 ? Window.contentItem.width : Constants.screenWidth, Silica.Theme.pixelRatio, SettingsManagerCpp.appGridColumns) * LauncherGrid.rows(Window.contentItem && Window.contentItem.height > 0 ? Window.contentItem.height : Constants.screenHeight, Silica.Theme.iconSizeLauncher)
        property int pageCount: LauncherGrid.pageCount(sharedAppModel.count, _itemsPerPage)

        anchors.fill: parent
        orientation: ListView.Horizontal
        snapMode: ListView.SnapOneItem
        highlightRangeMode: ListView.StrictlyEnforceRange
        // The Hub's weather sheet keeps the pages still under it. On
        // e-paper the pages never follow the finger: einkSwipe turns them.
        interactive: !pageViewContainer.hubOverlayOpen && !MMotion.instant
        // pressDelay 200 ate fast horizontal flicks before the Flickable
        // could steal — the user reported swipe Drawer→Hub silently failed.
        // Per-icon MouseAreas already reject tap-on-release when drag > 15 px,
        // so children don't need the delay to suppress accidental taps.
        pressDelay: 0
        flickDeceleration: 12000
        maximumFlickVelocity: MMotion.pagerFlickVelocity
        flickableDirection: Flickable.HorizontalFlick
        currentIndex: 2
        // Rubber-band at the first/last page instead of a hard stop.
        boundsBehavior: Flickable.DragAndOvershootBounds
        highlightMoveDuration: MMotion.ms(180)
        // A SnapOneItem flick starts at maximumFlickVelocity and decelerates
        // onto the next page, so at release the cap becomes the finger's
        // speed: the snap carries on from it, as Android's ViewPager does.
        // Qt raises a slower one to reach the page at flickDeceleration.
        property var _motion: []
        onContentXChanged: if (dragging)
            Silica.Velocity.add(_motion, contentX, contentY)
        onDraggingChanged: {
            if (dragging) {
                // A touch on the pages puts the trackpad's selection away.
                pageViewContainer.selected = -1;
                _motion = [];
                maximumFlickVelocity = MMotion.pagerFlickVelocity;
            } else {
                maximumFlickVelocity = Math.max(400, Math.abs(Silica.Velocity.rate(_motion, 1)));
            }
        }

        MEinkSwipe {
            id: einkSwipe

            extent: pageView.width
            enabled: MMotion.instant && !pageViewContainer.hubOverlayOpen && !pageViewContainer.appEditing
            onTurn: step => {
                const page = Math.max(0, Math.min(pageView.count - 1, pageView.currentIndex + step));
                pageView.positionViewAtIndex(page, ListView.Beginning);
                pageView.currentIndex = page;
            }
        }
        preferredHighlightBegin: 0
        preferredHighlightEnd: width
        cacheBuffer: width * 3
        pixelAligned: true
        reuseItems: true
        // Past the drag distance the page keeps the finger's point under it,
        // from the drag's second move (the first starts the drag from rest).
        synchronousDrag: dragging
        // 1 Hub + 1 Frames + N app-grid pages. Show at least the home
        // page (index 2) even before the app model has loaded.
        readonly property int pagesWanted: sharedAppModel.count > 0 ? 2 + pageCount : 3

        function syncPages() {
            while (pageModel.count < pagesWanted)
                pageModel.append({
                    "page": 0
                });
            while (pageModel.count > pagesWanted)
                pageModel.remove(pageModel.count - 1);
            if (currentIndex >= pageModel.count)
                currentIndex = pageModel.count - 1;
        }

        onPagesWantedChanged: syncPages()
        Component.onCompleted: syncPages()
        // Grown and shrunk, never replaced: a new model sends currentIndex back to 0, the Hub.
        model: ListModel {
            id: pageModel

            ListElement {
                page: 0
            }
            ListElement {
                page: 0
            }
            ListElement {
                page: 0
            }
        }
        onCurrentIndexChanged: {
            if (currentIndex < 2) {
                pageViewContainer.appEditing = false;
                pageViewContainer.selected = -1;
            }
            Logger.debug("PageView", "Page changed to index: " + currentIndex + ", page: " + currentPage);
            pageViewContainer.hubVisible(currentIndex === 0);
            pageViewContainer.framesVisible(currentIndex === 1);
            // The pages stay visible off screen, so the Hub can't see that it was left.
            if (currentIndex !== 0) {
                pageViewContainer._dismissHubOverlay();
                const hub = pageViewContainer._hub();
                if (hub)
                    hub.selected = -1;
            }
            if (currentIndex < 2)
                pageViewContainer.searchPullProgress = 0;
            else
                pageViewContainer.internalAppGridPage = currentIndex - 2;
        }

        Component {
            id: hubComponent

            MarathonHub {
                backdrops: pageViewContainer.hubBackdrops
                frostShown: pageView.contentX < pageView.width
                onOverlayOpenChanged: pageViewContainer.hubOverlayOpen = overlayOpen
                onClosed: {
                    // Return to the home (first app-grid page = index 2).
                    pageView.currentIndex = 2;
                }
            }
        }

        // Active Frames task switcher — the alpha-1 implementation
        // restored from the months-of-work polish that the redesign
        // accidentally wiped out. Lives at index 1 alongside Hub and
        // the AppGrid pages — paginated, not gesture-only. Long-swipe-up
        // on an app still routes here through the snap-into-grid path
        // in MarathonShell.qml.
        Component {
            id: framesComponent

            MarathonTaskSwitcher {
                id: frames

                opacity: 1
                // Index 1 is this page; see the page index map below. A drag
                // crosses currentIndex only at the snap threshold, so while the
                // pages move it is active whenever any of it is on screen.
                pageActive: pageView.currentIndex === 1 || (pageView.moving && parent !== null && Math.abs(parent.x - pageView.contentX) < pageView.width)
                compositor: pageViewContainer.compositor
                onSearchPullProgressChanged: {
                    pageViewContainer.searchPullProgress = searchPullProgress;
                }
                onClosed: {
                    // Return to home from the task switcher (no app picked).
                    pageView.currentIndex = 2;
                }

                Connections {
                    function onSearchPullReset() {
                        frames.searchPullProgress = 0;
                    }

                    target: pageViewContainer
                }
            }
        }

        Component {
            id: appGridComponent

            MarathonAppGrid {
                id: grid

                appModel: sharedAppModel
                // Setup's handover plays the entrance; until then, no icons behind it.
                entranceHeld: !SettingsManagerCpp.firstRunComplete
                // Don't override columns/rows here — AppGrid computes them
                // scale-aware (drops 4×4 → 3×4 at userScaleFactor ≥ 1.25,
                // matching the iOS Home Screen density behaviour).
                onSearchPullProgressChanged: {
                    pageViewContainer.searchPullProgress = searchPullProgress;
                }
                onAppLaunched: app => {
                    Logger.info("PageView", "App launched: " + app.name);
                    pageViewContainer.appLaunched(app);
                }
                editing: pageViewContainer.appEditing
                removing: pageViewContainer.removingApps
                onEditRequested: pageViewContainer.appEditing = true
                onEditDone: pageViewContainer.appEditing = false
                onUninstallConfirmed: app => pageViewContainer.uninstall(app)

                Connections {
                    function onSearchPullReset() {
                        grid.searchGestureActive = false;
                        grid.searchPullProgress = 0;
                    }

                    target: pageViewContainer
                }
            }
        }

        // Page index map:
        //   index 0      → Hub
        //   index 1      → MarathonTaskSwitcher (Active Frames)
        //   index >= 2   → AppGrid page (pageIndex = index - 2)
        //
        // i.e. page 2 is the FIRST app-grid page (the home).
        delegate: Loader {
            id: pageLoader

            required property int index
            property int pageNumber: index - 2

            width: pageView.width
            height: pageView.height
            sourceComponent: {
                if (index === 0)
                    return hubComponent;
                if (index === 1)
                    return framesComponent;
                return appGridComponent;
            }
            Binding {
                target: pageLoader.item
                property: "pageIndex"
                value: pageLoader.pageNumber
                when: pageLoader.index >= 2
            }
            Binding {
                target: pageLoader.item
                property: "selectedIndex"
                value: pageLoader.index === pageView.currentIndex ? pageViewContainer.selected : -1
                when: pageLoader.index >= 2
            }
        }
    }

    Silica.FlingStopper {
        view: pageView
    }
}
