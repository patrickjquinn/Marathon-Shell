import QtQuick
import Sailfish.Silica as S
import "Fling.js" as Fling
import "ViewKeys.js" as ViewKeys
import "TrackpadLists.js" as TrackpadLists

S.SilicaGridView {
    id: root

    flickDeceleration: Fling.deceleration * S.Theme.pixelRatio
    maximumFlickVelocity: Fling.maxVelocity * S.Theme.pixelRatio

    FlingTracker {
        view: root
    }

    FlingStopper {
        view: root
    }

    // Past the drag distance the content keeps the finger's point under it,
    // not the distance behind, from the drag's second move: on the first the
    // content rests where it was, so a pulley menu sees its drag begin there.
    // Silica predates the property, so by name.
    Binding {
        target: root
        property: "synchronousDrag"
        value: root.dragging
    }

    // Silica declares these views against QtQuick 2.0, which predates
    // these properties, so they can only be set by name.
    Binding {
        target: root
        property: "activeFocusOnTab"
        value: true
    }
    Binding {
        target: root
        property: "keyNavigationEnabled"
        value: true
    }

    // As SilicaListView: the trackpad steps through the cells, a cell a swipe.
    property bool trackpadSelects: true
    property Item _trackpadPage
    // Judged by a cell, as SilicaListView judges its rows.
    property bool _cellsSelect
    function _checkCells() {
        const cell = currentItem !== null ? currentItem : count > 0 ? TrackpadLists.madeDelegate(root) : null;
        _cellsSelect = count > 0 && cell !== null && cell.activeFocusOnTab === true;
        if (count > 0 && cell === null && cellsRetry.tries < 10) {
            ++cellsRetry.tries;
            cellsRetry.restart();
        } else {
            cellsRetry.tries = 0;
        }
    }
    Timer {
        id: cellsRetry

        property int tries: 0

        interval: 100
        onTriggered: root._checkCells()
    }
    onCountChanged: Qt.callLater(_checkCells)
    onContentYChanged: if (!_cellsSelect && count > 0)
        Qt.callLater(_checkCells)
    readonly property bool _trackpadList: trackpadSelects && visible && _cellsSelect
        && flow === GridView.FlowLeftToRight && _trackpadPage !== null && _trackpadPage.status === S.PageStatus.Active

    on_TrackpadListChanged: TrackpadLists.want(root, _trackpadList, typeof MarathonTrackpad !== "undefined" ? MarathonTrackpad : null)
    Component.onCompleted: {
        _trackpadPage = TrackpadLists.pageOf(root);
        Qt.callLater(_checkCells);
    }
    Component.onDestruction: TrackpadLists.want(root, false, typeof MarathonTrackpad !== "undefined" ? MarathonTrackpad : null)

    // The first swipe shows the selection on the top-left cell in view.
    function _trackpadReveal() {
        if (!currentItem || currentItem.y + currentItem.height <= contentY || currentItem.y >= contentY + height) {
            const top = indexAt(contentX + cellWidth / 2, contentY + 1);
            if (top >= 0)
                currentIndex = top;
        }
        forceActiveFocus();
        if (currentItem)
            currentItem.forceActiveFocus();
    }

    onMovementStarted: if (activeFocus && _trackpadPage)
        _trackpadPage.forceActiveFocus()

    Accessible.role: Accessible.List
    // As SilicaListView: keep focus in a header search field while it filters.
    property Item _headerFocus

    function _inHeaderOrFooter(item) {
        for (let p = item; p && p !== root; p = p.parent) {
            if (p === root.headerItem || p === root.footerItem)
                return true;
        }
        return false;
    }

    Connections {
        target: root.Window.window
        function onActiveFocusItemChanged() {
            if (!root)
                return;
            const item = root.Window.activeFocusItem;
            if (root._inHeaderOrFooter(item))
                root._headerFocus = item;
            else if (item !== root.currentItem)
                root._headerFocus = null;
        }
    }

    onActiveFocusChanged: if (activeFocus && currentItem && !_inHeaderOrFooter(Window.activeFocusItem))
        currentItem.forceActiveFocus()
    onCurrentItemChanged: {
        Qt.callLater(_checkCells);
        if (_headerFocus && _headerFocus.visible && Window.activeFocusItem === currentItem)
            _headerFocus.forceActiveFocus();
        else if (activeFocus && currentItem && !_inHeaderOrFooter(Window.activeFocusItem))
            currentItem.forceActiveFocus();
    }
    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Up || event.key === Qt.Key_Down || event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown)
            root._headerFocus = null;
        if (ViewKeys.openPulley(root, event))
            return;
        switch (event.key) {
        case Qt.Key_Home:
            root.currentIndex = 0;
            root.positionViewAtBeginning();
            break;
        case Qt.Key_End:
            root.currentIndex = root.count - 1;
            root.positionViewAtEnd();
            break;
        default:
            return;
        }
        event.accepted = true;
    }
}
