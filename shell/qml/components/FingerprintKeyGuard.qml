import QtQuick

// Where the power key is also the fingerprint sensor (the JP2601), pressing
// it to touch the sensor must not lock. While a finger can unlock, a lone
// short press is a touch; a second within doubleTap still locks. When the
// screen blanks by itself while locked, the sensor is let go only after
// grace, so a finger already on it can still match. A blank the user asks
// for lets it go at once, and a match just after it doesn't unlock.
Item {
    id: root

    // A finger can unlock now.
    property bool listening: false
    // Locked with the screen off.
    property bool blanked: false
    property int doubleTap: 400
    property int grace: 1000
    readonly property bool lingering: letGo.running
    // A blank the user asked for, just now: a match doesn't undo it.
    readonly property bool shut: heldShut.running
    property bool asked: false

    signal listen
    signal stop

    // The user turned the screen off: a key, the lid or the power menu.
    function blankAsked() {
        asked = true;
        heldShut.restart();
    }

    // A short power-key press: true when it should lock and blank.
    function shortPressLocks(): bool {
        if (!listening || pressGap.running) {
            pressGap.stop();
            blankAsked();
            return true;
        }
        pressGap.start();
        return false;
    }

    // Once listening settles: open the sensor, or let it go.
    function settle() {
        if (listening) {
            asked = false;
            letGo.stop();
            listen();
        } else if (blanked && !asked) {
            letGo.restart();
        } else {
            letGo.stop();
            stop();
        }
    }

    Timer {
        id: pressGap

        interval: root.doubleTap
    }

    Timer {
        id: heldShut

        interval: root.grace + root.doubleTap
    }

    Timer {
        id: letGo

        interval: root.grace
        onTriggered: {
            if (!root.listening)
                root.stop();
        }
    }
}
