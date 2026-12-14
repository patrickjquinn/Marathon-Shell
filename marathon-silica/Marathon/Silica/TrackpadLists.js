.pragma library

// The views on screen whose items the trackpad steps through, a row a swipe,
// as a BlackBerry's did. While there is one the app's runner turns the
// trackpad's steps into arrow keys and drops its scrolling
// (MarathonTrackpad.selecting); the newest view is the one the first step
// shows the selection in.

let views = [];

function want(view, on, runner) {
    const i = views.indexOf(view);
    if (on && i < 0)
        views.push(view);
    else if (!on && i >= 0)
        views.splice(i, 1);
    if (runner)
        runner.selecting = views.length > 0;
}

function current() {
    return views.length > 0 ? views[views.length - 1] : null;
}

// A grid steps sideways too.
function isStepKey(view, key) {
    if (key === Qt.Key_Down || key === Qt.Key_Up)
        return true;
    return (key === Qt.Key_Left || key === Qt.Key_Right) && view.hasOwnProperty("cellWidth");
}

// The page an item is on: Silica's pages have a status and a back navigation.
function pageOf(item) {
    for (let p = item ? item.parent : null; p; p = p.parent) {
        if (p.hasOwnProperty("backNavigation") && p.hasOwnProperty("status"))
            return p;
    }
    return null;
}

// A delegate a view has made that takes focus, if any: the content also
// holds its header, footer, pulley menus and placeholder. (Silica declares
// its views against QtQuick 2.0, which hides itemAtIndex.)
function madeDelegate(view) {
    const kids = view.contentItem.children;
    for (let i = 0; i < kids.length; ++i) {
        const kid = kids[i];
        if (kid !== view.headerItem && kid !== view.footerItem && kid.visible && kid.activeFocusOnTab === true)
            return kid;
    }
    return null;
}

// A field takes the arrows for its caret: the trackpad steps over it.
function isStop(item) {
    return item && item.visible && item.enabled && item.activeFocusOnTab && !item.hasOwnProperty("cursorPosition");
}

function within(item, ancestor) {
    for (let p = item; p; p = p.parent) {
        if (p === ancestor)
            return true;
    }
    return false;
}

// Up and Down step past a control the trackpad is stepping through, so a
// combo box or slider leaves them to its view.
function stepping(item) {
    return views.some(view => within(item, view));
}

function hasStop(item) {
    if (!item || !item.children)
        return false;
    for (let i = 0; i < item.children.length; ++i) {
        if (isStop(item.children[i]) || hasStop(item.children[i]))
            return true;
    }
    return false;
}

// The stops inside an item (a flickable's content, a list's header), in focus order.
function stops(container) {
    const out = [];
    const first = container.nextItemInFocusChain(true);
    let item = first;
    for (let n = 0; item && n < 500; ++n) {
        if (within(item, container) && isStop(item) && out.indexOf(item) < 0)
            out.push(item);
        item = item.nextItemInFocusChain(true);
        if (item === first)
            break;
    }
    return out;
}
