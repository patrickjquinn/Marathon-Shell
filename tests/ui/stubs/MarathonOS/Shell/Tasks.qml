pragma Singleton
import QtQml
import QtQml.Models

// A model, as the switcher's GridView reads it.
ListModel {
    readonly property int taskCount: count
    property bool androidStarting: false
    property var secureApps: []
    property string fullscreenApp: ""
    property string overApp: ""
    property string underApp: ""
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
