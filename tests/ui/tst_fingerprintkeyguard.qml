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

    // Locked, screen on, a finger enrolled: listening.
    function lockedAndOn() {
        guard.unlocking = false;
        guard.available = true;
        guard.screenOn = true;
        guard.locked = true;
        wait(0);
        listenSpy.clear();
        stopSpy.clear();
    }

    function init() {
        guard.locked = false;
        guard.screenOn = true;
        guard.available = false;
        guard.unlocking = false;
        guard.reading = false;
        guard.asked = false;
        wait(600);
        listenSpy.clear();
        stopSpy.clear();
    }

    function test_aShortPressLocksWhenNoFingerCanUnlock() {
        verify(guard.shortPressLocks());
    }

    // The JP2601's sensor is in the power key: pressing it mid-read is a touch.
    function test_aLonePressIsATouchWhileAFingerIsRead() {
        lockedAndOn();
        guard.reading = true;
        verify(!guard.shortPressLocks());
        wait(250);
        verify(!guard.shortPressLocks(), "a press after the gap is a touch again");
    }

    function test_aPressWithNoFingerOnTheSensorLocks() {
        lockedAndOn();
        verify(guard.shortPressLocks());
    }

    function test_aDoublePressStillLocks() {
        lockedAndOn();
        guard.reading = true;
        verify(!guard.shortPressLocks());
        verify(guard.shortPressLocks());
    }

    // The claim must not wait for the lock screen, a timer or the event loop.
    function test_aWakeOpensTheSensorInTheSameTurn() {
        lockedAndOn();
        guard.blankAsked();
        guard.screenOn = false;
        wait(0);
        listenSpy.clear();
        guard.screenOn = true;
        compare(listenSpy.count, 1);
    }

    function test_aPinUnlockClosesTheSensorAndKeepsItClosed() {
        lockedAndOn();
        guard.unlocking = true;
        verify(!guard.listening);
        wait(0);
        compare(stopSpy.count, 1);
        guard.screenOn = false;
        guard.screenOn = true;
        wait(0);
        compare(listenSpy.count, 0, "still locked for a moment, but unlocked");
        guard.locked = false;
        guard.locked = true;
        verify(guard.listening, "the next lock listens again");
    }

    function test_unlockingLetsTheSensorGoAtOnce() {
        lockedAndOn();
        guard.locked = false;
        wait(0);
        compare(stopSpy.count, 1);
        verify(!guard.lingering);
    }

    // A finger already on the key can still match just after the blank.
    function test_anIdleBlankLetsTheSensorGoAfterTheGrace() {
        lockedAndOn();
        guard.screenOn = false;
        wait(0);
        verify(guard.lingering);
        compare(stopSpy.count, 0);
        tryCompare(stopSpy, "count", 1, 1000);
    }

    function test_wakingWithinTheGraceKeepsTheSensor() {
        lockedAndOn();
        guard.screenOn = false;
        wait(0);
        guard.screenOn = true;
        wait(0);
        verify(!guard.lingering);
        verify(listenSpy.count >= 1);
        wait(400);
        compare(stopSpy.count, 0);
    }

    // Pressing twice with the enrolled thumb to turn the screen off must
    // not unlock it again with a match from that thumb.
    function test_aDoublePressBlankStaysLockedThroughALateMatch() {
        lockedAndOn();
        guard.reading = true;
        verify(!guard.shortPressLocks());
        verify(guard.shortPressLocks());
        guard.screenOn = false;
        wait(0);
        compare(stopSpy.count, 1, "the sensor is let go at once");
        verify(!guard.lingering);
        wait(150);
        verify(guard.shut, "a match now leaves it locked");
        guard.screenOn = true;
        verify(!guard.shut, "a wake asks to unlock again");
    }

    function test_unlockingEndsIfTheSessionStaysLocked() {
        lockedAndOn();
        guard.unlocking = true;
        verify(!guard.listening);
        tryVerify(() => !guard.unlocking, 4000);
        verify(guard.listening);
    }

    // Unlock with a finger, lock, three times over: the power key works
    // each time and nothing is left over from the last round.
    function test_repeatedUnlocksKeepThePowerKeyWorking() {
        lockedAndOn();
        for (let i = 0; i < 3; ++i) {
            guard.unlocking = true;
            guard.locked = false;
            wait(0);
            verify(!guard.listening);
            verify(guard.shortPressLocks(), "unlocked, a press locks");
            guard.locked = true;
            verify(!guard.unlocking);
            guard.screenOn = false;
            wait(0);
            listenSpy.clear();
            guard.screenOn = true;
            compare(listenSpy.count, 1, "a wake listens");
            verify(!guard.shut);
            verify(guard.shortPressLocks(), "no finger on it, a press locks");
            guard.reading = true;
            verify(!guard.shortPressLocks(), "mid-read, a press is a touch");
            guard.reading = false;
            wait(250);
        }
    }

    function test_anyAskedBlankSkipsTheGrace() {
        lockedAndOn();
        guard.blankAsked();
        guard.screenOn = false;
        wait(0);
        compare(stopSpy.count, 1);
        verify(!guard.lingering);
        verify(guard.shut);
        tryCompare(guard, "shut", false, 2000);
    }

    // Lock, then wake within a second: the sensor listens again.
    function test_aWakeSoonAfterALockListens() {
        lockedAndOn();
        guard.blankAsked();
        guard.screenOn = false;
        wait(300);
        listenSpy.clear();
        guard.screenOn = true;
        compare(listenSpy.count, 1);
        verify(!guard.asked);
    }
}
