pragma Singleton
import QtQml

QtObject {
    property var launched: []

    function reset() {
        launched = [];
    }
    function launchApp(appId) {
        launched = launched.concat([[appId]]);
        return true;
    }
    function launchAppWithRoute(appId, route, paramsJson) {
        launched = launched.concat([[appId, route, paramsJson]]);
        return true;
    }
}
