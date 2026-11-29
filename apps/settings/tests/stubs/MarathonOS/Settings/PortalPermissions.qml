pragma Singleton
import QtQml

// Mirrors src/PortalPermissions: the permission store's answers are set by the tests.
QtObject {
    // permission -> [{appId, granted}]
    property var apps: ({})
    property var calls: []

    signal loaded(string permission, var apps)

    function reset() {
        apps = {};
        calls = [];
    }

    function load(permission) {
        loaded(permission, apps[permission] || []);
    }

    function setPermission(appId, permission, granted) {
        calls = calls.concat([["setPermission", appId, permission, granted]]);
        apps[permission] = (apps[permission] || []).map(a => a.appId === appId ? Object.assign({}, a, {
                granted: granted
            }) : a);
        load(permission);
    }
}
