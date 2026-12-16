import QtQuick
import Sailfish.Silica as S
import "Fling.js" as Fling
import "ViewKeys.js" as ViewKeys
import "TrackpadLists.js" as TrackpadLists

S.SilicaFlickable {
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

    // A flickable holding controls is not a tab stop itself: Tab goes to the
    // controls, and keys they leave unused scroll it.
    property bool _hasTabStops

    function _findTabStops(item) {
        if (!item || !item.children)
            return false; // contentItem is gone while the flickable is destroyed
        for (let i = 0; i < item.children.length; ++i) {
            const child = item.children[i];
            if ((child.activeFocusOnTab && child.visible) || root._findTabStops(child))
                return true;
        }
        return false;
    }

    Component.onCompleted: {
        _hasTabStops = _findTabStops(contentItem);
        _trackpadPage = TrackpadLists.pageOf(root);
    }
    onContentHeightChanged: _hasTabStops = _findTabStops(contentItem)

    // Silica declares this view against QtQuick 2.0, which predates
    // activeFocusOnTab, so it can only be set by name.
    Binding {
        target: root
        property: "activeFocusOnTab"
        value: !root._hasTabStops
    }

    // A page of rows and switches (Settings' own) can ask the trackpad to step
    // through them as through a list, a control a swipe, instead of scrolling.
    property bool trackpadSelects: false
    property Item _trackpadPage
    readonly property bool _trackpadList: trackpadSelects && visible && _hasTabStops && _trackpadPage !== null && _trackpadPage.status === S.PageStatus.Active

    on_TrackpadListChanged: TrackpadLists.want(root, _trackpadList, typeof MarathonTrackpad !== "undefined" ? MarathonTrackpad : null)
    Component.onDestruction: TrackpadLists.want(root, false, typeof MarathonTrackpad !== "undefined" ? MarathonTrackpad : null)

    NumberAnimation {
        id: stepScroll

        target: root
        property: "contentY"
        duration: S.Theme.reduceMotion ? 0 : 150
        easing.type: Easing.OutCubic
    }

    // Keeps a stop in view, a little of what is next showing past it.
    function _showStop(item) {
        const y = item.mapToItem(root.contentItem, 0, 0).y;
        const margin = S.Theme.paddingLarge;
        let to = root.contentY;
        if (y - margin < root.contentY)
            to = y - margin;
        else if (y + item.height + margin > root.contentY + root.height)
            to = y + item.height + margin - root.height;
        to = Math.max(root.originY, Math.min(root.originY + Math.max(0, root.contentHeight - root.height), to));
        if (to !== root.contentY) {
            stepScroll.stop();
            stepScroll.to = to;
            stepScroll.start();
        }
    }

    // The first swipe shows the selection on the top stop in view.
    function _trackpadReveal() {
        const all = TrackpadLists.stops(root.contentItem);
        const first = all.find(item => item.mapToItem(root.contentItem, 0, 0).y + item.height > root.contentY) || all[0];
        if (first) {
            first.forceActiveFocus();
            root._showStop(first);
        }
    }

    function _trackpadStep(forward) {
        const all = TrackpadLists.stops(root.contentItem);
        let at = -1;
        for (let i = 0; i < all.length; ++i) {
            if (TrackpadLists.within(root.Window.activeFocusItem, all[i]))
                at = i;
        }
        // Nothing selected yet (the flickable itself has focus): show it.
        if (at < 0) {
            root._trackpadReveal();
            return all.length > 0;
        }
        const to = Math.max(0, Math.min(all.length - 1, at + (forward ? 1 : -1)));
        // Past the first or last stop the page scrolls, so text above or
        // below every control can still be read.
        if (to === at) {
            stepScroll.stop();
            return false;
        }
        const next = all[to];
        next.forceActiveFocus();
        root._showStop(next);
        return true;
    }

    // A touch scroll puts the selection away.
    onMovementStarted: if (_trackpadList && TrackpadLists.within(root.Window.activeFocusItem, root.contentItem))
        root.forceActiveFocus()

    Accessible.role: Accessible.Pane
    Keys.onPressed: function (event) {
        if (ViewKeys.openPulley(root, event))
            return;
        if (root._trackpadList && (event.key === Qt.Key_Down || event.key === Qt.Key_Up) && root._trackpadStep(event.key === Qt.Key_Down)) {
            event.accepted = true;
            return;
        }
        const line = S.Theme.itemSizeSmall;
        switch (event.key) {
        case Qt.Key_Down:
            ViewKeys.scrollTo(root, root.contentY + line);
            break;
        case Qt.Key_Up:
            ViewKeys.scrollTo(root, root.contentY - line);
            break;
        case Qt.Key_PageDown:
            ViewKeys.scrollTo(root, root.contentY + root.height * 0.9);
            break;
        case Qt.Key_PageUp:
            ViewKeys.scrollTo(root, root.contentY - root.height * 0.9);
            break;
        case Qt.Key_Home:
            ViewKeys.scrollTo(root, root.originY);
            break;
        case Qt.Key_End:
            ViewKeys.scrollTo(root, root.originY + root.contentHeight);
            break;
        default:
            return;
        }
        event.accepted = true;
    }
}
