import QtQuick

// Stands in for Pacific's WPE view: these tests are about the page.
Item {
    property bool javascriptEnabled: true
    property bool loadImages: true
    property bool swipeNavigation: true
    property string loadedHtml

    signal navigationRequested(var request)
    signal newWindowRequested(var request)
    signal loadingChanged(var request)

    function loadHtml(html, baseUrl) {
        loadedHtml = html;
    }
}
