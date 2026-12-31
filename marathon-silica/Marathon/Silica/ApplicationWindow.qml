import QtQuick
import Sailfish.Silica as S

S.ApplicationWindow {
    id: root

    property string appId: ""

    signal minimizeRequested

    // A combo box's or list item's menu is not among its children; a pulley menu is.
    function _openMenu(item) {
        for (const menu of [item, item.menu, item._menuItem]) {
            if (menu && menu.hasOwnProperty("_keyboardReturnFocus") && menu.active)
                return menu;
        }
        const children = item.children || [];
        for (let i = 0; i < children.length; ++i) {
            const menu = root._openMenu(children[i]);
            if (menu)
                return menu;
        }
        return null;
    }

    // What a back would do, for an app with its own handleBack: leave the
    // app, or change something on the page it is on.
    property bool backLeaves: pageStack.depth <= 1
    property bool backStays: false

    property int _backDrag: -1

    // The back gesture as the finger draws it, 0..1, and below 0 when it is
    // let go of without going back. 1: a page gives way; 0: the app would be
    // left, and the shell shows it; 2: neither.
    function dragBack(progress) {
        if (progress < 0) {
            root._backDrag = -1;
            root.pageStack.endPeekBack();
            return 2;
        }
        if (root._backDrag < 0) {
            const page = root.pageStack.currentPage;
            root._backDrag = root.backStays || (page && root._openMenu(page)) ? 2 : root.backLeaves ? 0 : 1;
        }
        if (root._backDrag === 1)
            root.pageStack.peekBack(progress);
        return root._backDrag;
    }

    // Called by the app runner for the system back gesture. An open menu
    // closes first: popping would discard a dialog's whole form.
    function handleBack() {
        const menu = root.pageStack.currentPage ? root._openMenu(root.pageStack.currentPage) : null;
        if (menu) {
            menu.close();
            return true;
        }
        if (root.pageStack.depth > 1) {
            root.pageStack.pop();
            return true;
        }
        root.minimizeRequested();
        return true;
    }
}
