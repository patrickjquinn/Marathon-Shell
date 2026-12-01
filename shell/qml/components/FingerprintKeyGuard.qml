import QtQuick

// When the fingerprint sensor listens on the lock screen, and the power key
// where it is also the sensor (the JP2601). A wake opens the sensor at once;
// a PIN or a finger that unlocks closes it. A press that began while a
// finger was being read is a touch and never locks, nor does a lone press
// just after a match; with no finger on the sensor a press locks as ever,
// and two in a row do too. When the screen blanks by itself, the sensor is
// let go only after grace, so a finger already on it can still match. A
// blank the user asks for lets it go at once, and a match before the next
// wake doesn't unlock. Every state here ends by itself.
Item {
    id: root

    property bool locked: false
    property bool screenOn: true
    // A finger is enrolled and may unlock now.
    property bool available: false
    // A PIN or a finger has unlocked; the session is opening.
    property bool unlocking: false
    // A finger is on the sensor, being read.
    property bool reading: false
    property int doubleTap: 400
    // After a match, how long a lone press is still taken as its touch.
    property int afterMatch: 600
    property int grace: 1000
    readonly property bool listening: locked && screenOn && available && !unlocking
    readonly property bool lingering: letGo.running
    // A blank the user asked for, just now: a match doesn't undo it.
    // Until the next wake, at most grace + doubleTap.
    readonly property bool shut: heldShut.running
    property bool asked: false
    // The press now down began on a finger being read.
    property bool pressOnRead: false

    signal listen
    signal stop
    // The user locked: a lift after a match must not unlock now.
    signal blankRequested

    // The user turned the screen off: a key, the lid or the power menu.
    function blankAsked() {
        asked = true;
        unlocking = false;
        heldShut.restart();
        blankRequested();
    }

    // Only on the lock screen: once unlocked, a press locks at once.
    function keyDown() {
        pressOnRead = reading && locked;
    }

    // A finger matched: the press that touched it may lift just after.
    function matched() {
        sinceMatch.restart();
    }

    // A short power-key press: true when it should lock and blank.
    function shortPressLocks(): bool {
        const onRead = pressOnRead;
        pressOnRead = false;
        if (onRead || (locked && sinceMatch.running && !pressGap.running)) {
            pressGap.start();
            return false;
        }
        if (!listening || !reading || pressGap.running) {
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
        if (!screenOn)
            return;
        heldShut.stop();
        if (!locked)
            return;
        unlocking = false;
        if (available)
            open();
    }
    // Should the session not open after all, the sensor listens again.
    onUnlockingChanged: {
        if (unlocking)
            unlockingEnds.restart();
        else
            unlockingEnds.stop();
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
        id: sinceMatch

        interval: root.afterMatch
    }

    Timer {
        id: unlockingEnds

        interval: 3000
        onTriggered: root.unlocking = false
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
