pragma Singleton
import QtQml

QtObject {
    property bool androidStarting: false
    property var secureApps: []
    property string foregroundAppId: ""
    property int coverStrip: 0
    signal appUnregistered(string appId)
    signal appCommand(string appId, string command)
    signal coverActionStripChanged(string appId)
    function setCoverVisible(appId, visible) {
    }
    function coverActionStrip(appId) {
        return coverStrip;
    }
    function closeAppWindows(appId) {
        return 0;
    }
    function launchAppWithRoute() {
    }
    function closeApp(appId, skipNativeClose) {
    }
    function wakeApp(appId) {
    }
    function registerApp(appId, info) {
    }
    function unregisterApp(appId) {
    }
    function addCapability(appId, capability) {
    }
    function removeCapability(appId, capability) {
    }
}
