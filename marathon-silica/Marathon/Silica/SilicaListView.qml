import QtQuick
import Sailfish.Silica as S
import "Fling.js" as Fling
import "ViewKeys.js" as ViewKeys
import "TrackpadLists.js" as TrackpadLists

S.SilicaListView {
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

    // On its page while the page is in front, with rows a selection can sit
    // on: the trackpad steps through them (TrackpadLists.js). A list read
    // more than picked from (a conversation) turns it off and scrolls.
    property bool trackpadSelects: true
    property Item _trackpadPage
    // Whether the rows take a selection, judged by a row: the current one, or
    // with none current (a model that was reset) the top one in view. Looked
    // at again once rows are made, as they come after the count.
    property bool _rowsSelect
    function _checkRows() {
        const row = currentItem !== null ? currentItem : count > 0 ? TrackpadLists.madeDelegate(root) : null;
        _rowsSelect = count > 0 && row !== null && row.activeFocusOnTab === true;
        if (count > 0 && row === null && rowsRetry.tries < 10) {
            ++rowsRetry.tries;
            rowsRetry.restart();
        } else {
            rowsRetry.tries = 0;
        }
    }
    Timer {
        id: rowsRetry

        property int tries: 0

        interval: 100
        onTriggered: root._checkRows()
    }
    onCountChanged: Qt.callLater(_checkRows)
    onContentYChanged: if (!_rowsSelect && count > 0)
        Qt.callLater(_checkRows)
    // Controls in the header (Music's categories, a page's switches) are
    // stops above the rows; with no rows they are the list.
    property bool _headerStops
    readonly property bool _trackpadList: trackpadSelects && visible && (_rowsSelect || (count === 0 && _headerStops))
        && orientation === ListView.Vertical && _trackpadPage !== null && _trackpadPage.status === S.PageStatus.Active

    function _findHeaderStops() {
        _headerStops = headerItem !== null && verticalLayoutDirection === ListView.TopToBottom && TrackpadLists.hasStop(headerItem);
    }

    on_TrackpadListChanged: TrackpadLists.want(root, _trackpadList, typeof MarathonTrackpad !== "undefined" ? MarathonTrackpad : null)
    onHeaderItemChanged: _findHeaderStops()
    // The header's controls count only once they are on screen.
    onVisibleChanged: _findHeaderStops()
    Component.onCompleted: {
        Qt.callLater(_checkRows);
        _trackpadPage = TrackpadLists.pageOf(root);
        _findHeaderStops();
    }
    Component.onDestruction: TrackpadLists.want(root, false, typeof MarathonTrackpad !== "undefined" ? MarathonTrackpad : null)

    Connections {
        target: root.headerItem
        function onHeightChanged() {
            root._findHeaderStops();
        }
    }
    Connections {
        target: root._trackpadPage
        function onStatusChanged() {
            root._findHeaderStops();
        }
    }

    function _showInView(item) {
        const y = item.mapToItem(contentItem, 0, 0).y;
        if (y < contentY)
            contentY = Math.max(originY, y - S.Theme.paddingLarge);
        else if (y + item.height > contentY + height)
            contentY = y + item.height + S.Theme.paddingLarge - height;
    }

    // Up from the first row goes on into the header's stops; Down from the
    // last of them comes back to the rows.
    function _headerStep(forward) {
        if (!_headerStops)
            return false;
        const all = TrackpadLists.stops(headerItem);
        const focused = Window.activeFocusItem;
        let at = -1;
        for (let i = 0; i < all.length; ++i) {
            if (TrackpadLists.within(focused, all[i]))
                at = i;
        }
        let next = null;
        if (at >= 0 && (forward ? at + 1 < all.length : at > 0)) {
            next = all[at + (forward ? 1 : -1)];
        } else if (at >= 0 && forward && _rowsSelect) {
            currentIndex = 0;
            positionViewAtIndex(0, ListView.Contain);
            currentItem.forceActiveFocus();
            return true;
        } else if (at < 0 && !forward && all.length > 0 && currentIndex === 0 && TrackpadLists.within(focused, currentItem)) {
            next = all[all.length - 1];
        }
        if (!next)
            return at >= 0;
        next.forceActiveFocus();
        _showInView(next);
        return true;
    }

    // The first swipe shows the selection on the top row in view.
    function _trackpadReveal() {
        const header = _headerStops ? TrackpadLists.stops(headerItem) : [];
        const shown = header.find(item => {
            const y = item.mapToItem(contentItem, 0, 0).y;
            return y + item.height > contentY && y < contentY + height;
        });
        if (shown || (!_rowsSelect && header.length > 0)) {
            const first = shown || header[0];
            first.forceActiveFocus();
            _showInView(first);
            return;
        }
        if (!currentItem || currentItem.y + currentItem.height <= contentY || currentItem.y >= contentY + height) {
            const top = indexAt(contentX + width / 2, contentY + 1);
            if (top >= 0)
                currentIndex = top;
        }
        forceActiveFocus();
        if (currentItem)
            currentItem.forceActiveFocus();
    }

    // A touch scroll puts the selection away, as a touch did on a BlackBerry.
    onMovementStarted: if (activeFocus && _trackpadPage)
        _trackpadPage.forceActiveFocus()

    Accessible.role: Accessible.List
    // Typing in a header search field replaces the model, and Qt then gives the
    // new current item focus. Hand it back to the field.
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
        Qt.callLater(_checkRows);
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
        if (root._trackpadList && (event.key === Qt.Key_Down || event.key === Qt.Key_Up) && root._headerStep(event.key === Qt.Key_Down)) {
            event.accepted = true;
            return;
        }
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
