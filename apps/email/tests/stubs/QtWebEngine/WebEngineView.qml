import QtQuick

// Alpine's QtWebEngine reads uninitialised resolver state as its network
// service starts (0004-qt-musl-resolve.patch leaves ScopedResState::state()
// returning res_), which crashes the suite now and then; these tests are
// about the page, so they get no browser.
Item {
    enum LoadStatus {
        LoadStartedStatus,
        LoadStoppedStatus,
        LoadSucceededStatus,
        LoadFailedStatus
    }

    readonly property WebEngineSettings settings: WebEngineSettings {}
    property color backgroundColor: "white"

    signal loadingChanged(var info)

    function loadHtml(html, baseUrl) {
    }
}
