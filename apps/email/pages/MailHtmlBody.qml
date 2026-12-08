import QtQuick
import Shipwright.Pacific.WebView 1.0

// No scripts, and no remote images until asked, so tracking pixels stay dark.
// Nothing navigates in here: a tapped link opens in the browser.
WebView {
    property string html
    property bool remoteImages: false

    javascriptEnabled: false
    loadImages: remoteImages
    swipeNavigation: false
    onHtmlChanged: loadHtml(html)
    onRemoteImagesChanged: loadHtml(html)
    onNavigationRequested: request => {
        if (String(request.url).startsWith("about:"))
            return;
        request.ignore();
        if (request.userInitiated)
            Qt.openUrlExternally(request.url);
    }
    onNewWindowRequested: request => {
        if (request.userInitiated)
            Qt.openUrlExternally(request.url);
    }
    onLoadingChanged: request => {
        if (request.status === LoadRequest.Failed)
            console.warn("Mail: body HTML load failed: " + request.errorString);
    }
}
