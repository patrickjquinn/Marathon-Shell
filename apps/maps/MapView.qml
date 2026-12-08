import QtQuick
import Sailfish.Silica 1.0
import Shipwright.Pacific.WebView 1.0

// MapLibre GL JS in Pacific's WPE view (web/maps.html). QML drives it through
// window.MarathonMaps.* and hears back through the marathonBridge handler.
Item {
    id: root

    signal ready
    signal clicked(real latitude, real longitude)
    signal failed(string message)
    signal lost
    signal notice(string text)

    function run(js) {
        web.runJavaScript(js);
    }

    function reload() {
        web.reload();
    }

    WebView {
        id: web

        anchors.fill: parent
        swipeNavigation: false
        captureConsole: true
        Component.onCompleted: {
            setSetting("allow-file-access-from-file-urls", true);
            setSetting("allow-universal-access-from-file-urls", true);
            registerScriptMessageHandler("marathonBridge", "");
            // MARATHON_APP_PATH is the runner's install root; direct QML runs
            // use the user-local dev install.
            const base = typeof MARATHON_APP_PATH !== "undefined" && MARATHON_APP_PATH ? String(MARATHON_APP_PATH) : StandardPaths.genericData + "/marathon-apps/maps";
            load("file://" + base + "/web/maps.html");
        }
        onScriptMessage: (name, message) => {
            if (message.type === "ready")
                root.ready();
            else if (message.type === "click")
                root.clicked(message.lat, message.lon);
            else if (message.type === "error")
                root.failed(message.message);
        }
        onConsoleMessage: (level, message, source) => {
            if (level === "warn" || level === "error")
                console.warn("Maps:WebJS", source, message);
        }
        onCertificateError: (url, host) => root.notice(qsTr("Couldn't connect securely to %1, so some map data didn't load.").arg(host))
        onWebProcessTerminated: reason => {
            if (reason === WebView.TerminatedByApi)
                return;
            console.warn("Maps: web process ended (" + reason + "), reloading");
            root.lost();
            web.reload();
        }
    }
}
