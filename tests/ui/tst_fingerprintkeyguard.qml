import QtQuick
import QtTest
import "../../shell/qml/components"

TestCase {
    id: tc

    name: "FingerprintKeyGuard"

    FingerprintKeyGuard {
        id: guard

        doubleTap: 200
        grace: 300
    }

    SignalSpy {
        id: listenSpy

        target: guard
        signalName: "listen"
    }

    SignalSpy {
        id: stopSpy

        target: guard
        signalName: "stop"
    }

    function init() {
        guard.listening = false;
        guard.blanked = false;
        guard.settle();
        wait(250);
        listenSpy.clear();
        stopSpy.clear();
    }

    function test_aShortPressLocksWhenNoFingerCanUnlock() {
        verify(guard.shortPressLocks());
    }

    // The JP2601's sensor is in the power key: pressing it is a touch.
    function test_aLonePressIsATouchWhileAFingerCanUnlock() {
        guard.listening = true;
        verify(!guard.shortPressLocks());
        wait(250);
        verify(!guard.shortPressLocks(), "a press after the gap is a touch again");
    }

    function test_aDoublePressStillLocks() {
        guard.listening = true;
        verify(!guard.shortPressLocks());
        verify(guard.shortPressLocks());
    }

    function test_listeningOpensTheSensor() {
        guard.listening = true;
        guard.settle();
        compare(listenSpy.count, 1);
        compare(stopSpy.count, 0);
    }

    function test_unlockingLetsTheSensorGoAtOnce() {
        guard.listening = false;
        guard.settle();
        compare(stopSpy.count, 1);
        verify(!guard.lingering);
    }

    // A finger already on the key can still match just after the blank.
    function test_aBlankLetsTheSensorGoAfterTheGrace() {
        guard.blanked = true;
        guard.settle();
        verify(guard.lingering);
        compare(stopSpy.count, 0);
        tryCompare(stopSpy, "count", 1, 1000);
    }

    function test_wakingWithinTheGraceKeepsTheSensor() {
        guard.blanked = true;
        guard.settle();
        guard.blanked = false;
        guard.listening = true;
        guard.settle();
        verify(!guard.lingering);
        compare(listenSpy.count, 1);
        wait(400);
        compare(stopSpy.count, 0);
    }
}
