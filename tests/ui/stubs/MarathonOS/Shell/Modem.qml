pragma Singleton
import QtQml

QtObject {
    property bool modemAvailable: true
    property bool modemEnabled: false
    property bool simPresent: true
    property string callState: "idle"
    property var activeBroadcasts: []
    property string operatorName: ""
    property bool speakerphone: false
    property string calls: "[]"
    property var log: []
    property bool callMuted: false
    function setSpeakerphone(on) {
        speakerphone = on;
    }
    function setCallMuted(muted) {
        callMuted = muted;
    }
    signal broadcastReceived(var broadcast)
    function answerWaiting(endCurrent) {
        log = log.concat(["answerWaiting:" + endCurrent]);
    }
    function declineWaiting() {
        log = log.concat(["declineWaiting"]);
    }
    function answer() {
        callState = "active";
    }
    function hangup() {
        callState = "idle";
    }
    function acknowledge(path) {
        activeBroadcasts = activeBroadcasts.filter(b => b.path !== path);
    }
}
