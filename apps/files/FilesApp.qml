pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import MarathonOS.Files 1.0
import "pages"

ApplicationWindow {
    id: root

    property string route: typeof MARATHON_APP_ROUTE !== "undefined" ? MARATHON_APP_ROUTE : ""
    property string routeParams: typeof MARATHON_APP_ROUTE_PARAMS !== "undefined" ? MARATHON_APP_ROUTE_PARAMS : ""

    // "/folder" with {path} (a folder another app opens), or "downloads".
    function openRoute(name, paramsJson) {
        let path = "";
        if (name === "/folder") {
            try {
                path = JSON.parse(paramsJson || "{}").path || "";
            } catch (e) {}
        } else if (name === "downloads") {
            const downloads = placeList.places().find(p => p.id === "downloads");
            path = downloads ? downloads.path : "";
        }
        if (path === "")
            return;
        const first = pageStack.find(p => !pageStack.previousPage(p));
        if (pageStack.currentPage !== first)
            pageStack.pop(first, PageStackAction.Immediate);
        pageStack.push(Qt.resolvedUrl("pages/FolderPage.qml"), {
            folder: path,
            shelf: shelfStore
        }, PageStackAction.Immediate);
    }

    appId: "files"
    initialPage: Component {
        PlacesPage {
            shelf: shelfStore
        }
    }
    Component.onCompleted: openRoute(route, routeParams)

    FolderModel {
        id: placeList
    }

    Shelf {
        id: shelfStore
    }

    FilesActions {
        store: root
    }

    Connections {
        target: typeof NavigationRouter !== "undefined" ? NavigationRouter : null
        ignoreUnknownSignals: true

        function onDeepLinkRequested(appId, route, params) {
            if (appId !== root.appId)
                return;
            root.activate();
            root.openRoute(route, JSON.stringify(params || {}));
        }
    }
}
