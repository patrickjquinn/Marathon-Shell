pragma Singleton
import QtQml

QtObject {
    property bool hasQuickPIN: false
    property bool isLockedOut: false
    property int lockoutSecondsRemaining: 0
    property bool fingerprintAvailable: false
    property bool hasFingerprintReader: false
    // [finger, pin] for each enrolment started, and the cancels.
    property var enrolls: []
    property int enrollCancels: 0
    property bool enrolling: false
    property string fingerprintBlocked: ""
    property bool fingerprintTouching: false
    property bool hasTrackpadCombo: false
    property bool recordingCombo: false
    property string recordedCombo: ""
    function authenticateTrackpadCombo(combo) {
    }
    function recordStroke(stroke) {
    }
    property var attempts: []
    property var firstRunPins: []
    // Accept the next first-run PIN, then fail to store it, as a full disk would.
    property bool failNextSave: false

    signal authenticationSuccess
    signal authenticationFailed(string reason)
    signal biometricPrompt(string message)
    signal fingerprintMismatch(string message)
    signal lockoutStateChanged
    signal fingerprintEnrollStatus(string result, int passed, int stages)
    signal fingerprintEnrolled(string finger)
    signal fingerprintFailed(string reason)

    onFingerprintEnrolled: enrolling = false
    onFingerprintFailed: enrolling = false

    function enrollFingerprint(finger, pin) {
        if (enrolling)
            return false;
        enrolling = true;
        enrolls = enrolls.concat([[finger, pin]]);
        return true;
    }
    function cancelFingerprintEnroll() {
        if (enrolling)
            enrollCancels++;
        enrolling = false;
    }

    function authenticateQuickPIN(pin) {
        attempts = attempts.concat([pin]);
    }
    function authenticatePassword(password) {
        attempts = attempts.concat([password]);
    }
    function authenticateBiometric(type) {
    }
    function cancelAuthentication() {
    }
    function setQuickPINFirstRun(pin) {
        if (hasQuickPIN)
            return false;
        firstRunPins = firstRunPins.concat([pin]);
        if (failNextSave) {
            failNextSave = false;
            Qt.callLater(() => authenticationFailed("Failed to store Quick PIN"));
            return true;
        }
        hasQuickPIN = true;
        return true;
    }
}
