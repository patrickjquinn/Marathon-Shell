pragma Singleton
import QtQml

// Mirrors src/adblock.rs: marathon-adblockd's settings, set by the tests.
QtObject {
    property bool available: true
    property string mode: "off"
    property int domains: 0
    property double updated: 0
    property bool updating: false
    property string problem: ""
    property var allowed: []
    property var recent: []
    property var calls: []

    signal failed(string error)
    signal siteAllowed(string domain)

    function reset() {
        available = true;
        mode = "off";
        domains = 0;
        updated = 0;
        updating = false;
        problem = "";
        allowed = [];
        recent = [];
        calls = [];
    }
    function refresh() {
        calls = calls.concat([["refresh"]]);
    }
    function setMode(m) {
        calls = calls.concat([["setMode", m]]);
        mode = m;
    }
    function allow(site) {
        calls = calls.concat([["allow", site]]);
        allowed = allowed.concat([site]);
        siteAllowed(site);
    }
    function disallow(domain) {
        calls = calls.concat([["disallow", domain]]);
        allowed = allowed.filter(a => a !== domain);
    }
    function update() {
        calls = calls.concat([["update"]]);
    }
}
