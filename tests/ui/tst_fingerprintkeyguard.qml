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
        guard.pressOnRead = false;
        wait(700);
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

    function test_aPinUnlockClosesTheSensor() {
        lockedAndOn();
        guard.unlocking = true;
        verify(!guard.listening);
        wait(0);
        compare(stopSpy.count, 1);
        compare(listenSpy.count, 0);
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

    // Re-woken soon after a match whose unlock the user cut short: listens.
    function test_aReWakeSoonAfterAnUnlockListens_data() {
        return [
            {
                tag: "0.5 s",
                delay: 500
            },
            {
                tag: "1.0 s",
                delay: 1000
            },
            {
                tag: "1.5 s",
                delay: 1500
            }
        ];
    }

    function test_aReWakeSoonAfterAnUnlockListens(data) {
        lockedAndOn();
        guard.unlocking = true;
        guard.screenOn = false;
        wait(data.delay);
        listenSpy.clear();
        guard.screenOn = true;
        compare(listenSpy.count, 1);
        verify(guard.listening);
    }

    // The press whose touch matched lifts after the match: no lock.
    function test_aPressBegunOnAReadDoesNotLock() {
        lockedAndOn();
        guard.reading = true;
        guard.keyDown();
        guard.matched();
        guard.unlocking = true;
        guard.reading = false;
        verify(!guard.shortPressLocks());
    }

    function test_aLonePressJustAfterAMatchIsIgnored() {
        lockedAndOn();
        guard.matched();
        guard.unlocking = true;
        wait(300);
        guard.keyDown();
        verify(!guard.shortPressLocks());
    }

    // Unlocked by a finger and the lift done, the next press locks at once,
    // even while the lock screen still holds its reading glow.
    function test_aPressASecondAfterAFingerUnlockLocks() {
        lockedAndOn();
        guard.reading = true;
        guard.matched();
        guard.unlocking = true;
        guard.locked = false;
        wait(1000);
        guard.keyDown();
        verify(guard.shortPressLocks());
        guard.reading = false;
    }

    function test_aLonePressLaterAfterAMatchLocks() {
        lockedAndOn();
        guard.matched();
        guard.unlocking = true;
        guard.locked = false;
        wait(2000);
        guard.keyDown();
        verify(guard.shortPressLocks());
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
