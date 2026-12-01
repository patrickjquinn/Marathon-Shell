import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components/oobe"

TestCase {
    name: "OobeFingerprint"
    when: windowShown

    Window {
        width: 540
        height: 1140
        visible: true

        OobeFingerprint {
            id: beat

            anchors.fill: parent
            visible: false
        }
    }

    SignalSpy {
        id: doneSpy

        target: beat
        signalName: "done"
    }

    function init() {
        Security.enrolls = [];
        Security.enrollCancels = 0;
        Security.enrolling = false;
        Security.fingerprintTouching = false;
        HapticManager.played = [];
        doneSpy.clear();
        beat.pin = "135724";
        beat.visible = true;
    }

    function cleanup() {
        beat.visible = false;
    }

    function child(name) {
        const item = findChild(beat, name);
        verify(item, name);
        return item;
    }

    function test_showingStartsTheRightThumbWithThePin() {
        compare(Security.enrolls, [["right-thumb", "135724"]]);
        compare(beat.phase, "scanning");
        compare(child("fingerprintTitle").text, "Touch the sensor");
        verify(child("fingerprintNotNow").visible);
        verify(!child("fingerprintContinue").visible);
    }

    function test_touchesShowProgress() {
        Security.fingerprintEnrollStatus("enroll-stage-passed", 3, 10);
        compare(child("fingerprintStep").text, "3 of 10");
        compare(child("fingerprintTitle").text, "Lift, then touch again");
        Security.fingerprintEnrollStatus("enroll-retry-scan", 3, 10);
        compare(child("fingerprintTitle").text, "Didn't catch that");
        compare(child("fingerprintCoverage").coverage, 0.3);
        Security.fingerprintEnrollStatus("enroll-stage-passed", 6, 10);
        compare(child("fingerprintTitle").text, "Lift, then touch again");
    }

    function test_aFingerOnTheSensorLightsThePrint() {
        const print = child("fingerprintCoverage");
        verify(!print.touching);
        Security.fingerprintTouching = true;
        verify(print.touching);
        compare(HapticManager.played, ["tick"]);
        Security.fingerprintTouching = false;
        verify(!print.touching);
        compare(HapticManager.played, ["tick"]);
    }

    function test_anAcceptedTouchTapsAndFills() {
        Security.fingerprintEnrollStatus("enroll-stage-passed", 1, 4);
        compare(HapticManager.played, ["light"]);
        compare(child("fingerprintCoverage").coverage, 0.25);
        verify(!child("fingerprintCoverage").error);
    }

    function test_aRejectedTouchBuzzesTwiceAndFlashesRed() {
        Security.fingerprintEnrollStatus("enroll-stage-passed", 1, 4);
        HapticManager.played = [];
        Security.fingerprintEnrollStatus("enroll-retry-scan", 1, 4);
        const print = child("fingerprintCoverage");
        verify(print.error);
        compare(print.coverage, 0.25);
        compare(HapticManager.played, ["heavy"]);
        tryCompare(HapticManager, "played", ["heavy", "heavy"], 1000);
        tryCompare(print, "error", false, 2000);
    }

    function test_lastQuarterTakesInTheEdges() {
        Security.fingerprintEnrollStatus("enroll-stage-passed", 29, 40);
        compare(child("fingerprintTitle").text, "Lift, then touch again");
        Security.fingerprintEnrollStatus("enroll-stage-passed", 30, 40);
        compare(child("fingerprintTitle").text, "Now the edges");
        compare(child("fingerprintDetail").text, "Touch with the tip of your thumb.");
        Security.fingerprintEnrollStatus("enroll-stage-passed", 34, 40);
        compare(child("fingerprintDetail").text, "Roll your thumb a little onto one side.");
        Security.fingerprintEnrollStatus("enroll-stage-passed", 39, 40);
        compare(child("fingerprintDetail").text, "Roll it a little onto the other side.");
    }

    function test_lightTouchAsksToCoverTheSensor() {
        Security.fingerprintEnrollStatus("enroll-finger-not-centered", 2, 10);
        compare(child("fingerprintTitle").text, "Cover the sensor");
        compare(child("fingerprintDetail").text, "Rest more of your thumb on it.");
    }

    function test_notNowCancelsAndLeaves() {
        mouseClick(child("fingerprintNotNow"));
        compare(Security.enrollCancels, 1);
        compare(doneSpy.count, 1);
        compare(beat.pin, "");
    }

    function test_enrolledDissolvesIntoTheNextBeat() {
        Security.fingerprintTouching = true;
        HapticManager.played = [];
        Security.fingerprintEnrolled("right-thumb");
        compare(beat.phase, "done");
        compare(HapticManager.played, ["heavy"]);
        compare(child("fingerprintCoverage").coverage, 1);
        verify(!child("fingerprintCoverage").touching);
        compare(doneSpy.count, 0);
        tryCompare(doneSpy, "count", 1, 3000);
        compare(beat.opacity, 0);
        compare(beat.pin, "");
        compare(Security.enrollCancels, 0);
    }

    function test_enrolledContinues() {
        Security.fingerprintEnrolled("right-thumb");
        compare(beat.phase, "done");
        compare(child("fingerprintTitle").text, "Fingerprint added");
        compare(child("fingerprintCoverage").coverage, 1);
        verify(!child("fingerprintNotNow").visible);
        const next = child("fingerprintContinue");
        compare(next.text, "Continue");
        mouseClick(next);
        compare(doneSpy.count, 1);
        compare(Security.enrollCancels, 0);
        compare(beat.pin, "");
        wait(1200);
        compare(doneSpy.count, 1);
    }

    function test_failureOffersTryAgain() {
        Security.fingerprintFailed("The sensor couldn't be opened");
        compare(beat.phase, "failed");
        compare(child("fingerprintDetail").text, "The sensor couldn't be opened");
        const again = child("fingerprintContinue");
        compare(again.text, "Try again");
        mouseClick(again);
        compare(beat.phase, "scanning");
        compare(Security.enrolls.length, 2);
        compare(doneSpy.count, 0);
    }

    function test_leavingMidScanCancels() {
        beat.visible = false;
        compare(Security.enrollCancels, 1);
        compare(doneSpy.count, 0);
    }
}
