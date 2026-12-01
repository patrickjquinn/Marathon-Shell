import QtQuick

// When the fingerprint sensor listens on the lock screen, and the power key
// where it is also the sensor (the JP2601). A wake opens the sensor at once;
// a PIN or a finger that unlocks closes it. While a finger can unlock, a
// lone short press is a touch, not a lock; a second within doubleTap still
// locks. When the screen blanks by itself, the sensor is let go only after
// grace, so a finger already on it can still match. A blank the user asks
// for lets it go at once, and a match just after it doesn't unlock.
Item {
    id: root

    property bool locked: false
    property bool screenOn: true
    // A finger is enrolled and may unlock now.
    property bool available: false
    // A PIN or a finger has unlocked; the session is opening.
    property bool unlocking: false
    property int doubleTap: 400
    property int grace: 1000
    readonly property bool listening: locked && screenOn && available && !unlocking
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

    function open() {
        asked = false;
        letGo.stop();
        listen();
    }

    function settle() {
        if (listening) {
            open();
        } else if (locked && !screenOn && !asked && !unlocking) {
            letGo.restart();
        } else {
            letGo.stop();
            stop();
        }
    }

    onLockedChanged: {
        if (locked)
            unlocking = false;
    }
    // A wake opens the sensor in the same turn.
    onScreenOnChanged: {
        if (screenOn && locked && available && !unlocking)
            open();
    }
    // Other changes wait to settle: locking with the screen on and then
    // blanking it makes listening true for an instant, which opened the
    // sensor at every lock.
    onListeningChanged: Qt.callLater(settle)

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
