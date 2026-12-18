pragma Singleton
import QtQml

QtObject {
    property var played: []
    property bool available: false
    function light() {
        played = played.concat(["light"]);
    }
    function medium() {
        played = played.concat(["medium"]);
    }
    function heavy() {
        played = played.concat(["heavy"]);
    }
    function tick() {
        played = played.concat(["tick"]);
    }
    function vibrate() {
    }
    function cancelVibration() {
    }
    function vibratePattern() {
    }
}
