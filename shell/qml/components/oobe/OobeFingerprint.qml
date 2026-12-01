pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import QtQuick.Layouts
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica

// Unlock with a touch: enrols the right thumb as Settings does, with the PIN
// the passcode beat just stored. The coordinator shows it only with a reader.
Item {
    id: root

    // Cleared on leaving forwards, which also takes this beat out of the way back.
    property string pin: ""
    readonly property string finger: "right-thumb"
    // "scanning", "done" or "failed"; "" until shown.
    property string phase: ""
    property string result: ""
    property int passed: 0
    property int stages: 0
    property string failure: ""
    // The last quarter takes in the tip (0), then each side (1, 2); -1 before.
    readonly property int edge: stages <= 0 || passed * 4 < stages * 3 ? -1 : Math.min(2, Math.floor((passed * 4 - stages * 3) * 3 / stages))

    signal done

    function start() {
        dissolve.stop();
        opacity = 1;
        result = "";
        passed = 0;
        failure = "";
        phase = "scanning";
        if (!Security.enrollFingerprint(finger, pin)) {
            phase = "failed";
            failure = qsTr("The sensor is busy. Try again in a moment.");
        }
    }

    function finish() {
        if (phase === "scanning")
            Security.cancelFingerprintEnroll();
        pin = "";
        done();
    }

    // A touch the sensor couldn't use: a double buzz and a red flash.
    function reject() {
        HapticManager.heavy();
        secondBuzz.restart();
        rejectFlash.restart();
    }

    function handleBack(): bool {
        return false;
    }

    // Return continues, unless something inside the beat (a field) has the keys.
    function continueOnReturn(event) {
        event.accepted = activeFocus;
        if (activeFocus) {
            dissolve.stop();
            finish();
        }
    }

    Keys.onReturnPressed: event => continueOnReturn(event)
    Keys.onEnterPressed: event => continueOnReturn(event)
    onVisibleChanged: {
        if (visible) {
            forceActiveFocus();
            start();
        } else if (phase === "scanning") {
            Security.cancelFingerprintEnroll();
        }
    }

    Connections {
        function onFingerprintEnrollStatus(result, passed, stages) {
            root.result = result;
            root.passed = passed;
            if (stages > 0)
                root.stages = stages;
            if (result === "enroll-stage-passed")
                HapticManager.light();
            else if (["enroll-retry-scan", "enroll-swipe-too-short", "enroll-finger-not-centered", "enroll-remove-and-retry"].includes(result))
                root.reject();
        }

        function onFingerprintEnrolled(finger) {
            if (root.phase !== "scanning")
                return;
            root.phase = "done";
            HapticManager.heavy();
            dissolve.start();
        }

        function onFingerprintFailed(reason) {
            if (root.phase !== "scanning")
                return;
            root.phase = "failed";
            root.failure = reason;
            HapticManager.medium();
        }

        target: Security
        enabled: root.visible
    }

    Timer {
        id: secondBuzz

        interval: 120
        onTriggered: HapticManager.heavy()
    }

    Timer {
        id: rejectFlash

        interval: 600
    }

    // Done: the print completes, then the beat fades into the next.
    SequentialAnimation {
        id: dissolve

        PauseAnimation {
            duration: 1000
        }

        NumberAnimation {
            target: root
            property: "opacity"
            to: 0
            duration: MMotion.reduceMotion ? MMotion.reducedFade : MMotion.moderate
            easing.type: Easing.OutCubic
        }

        ScriptAction {
            script: root.finish()
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: Silica.Theme.paddingLarge
        spacing: Silica.Theme.paddingMedium

        Silica.Label {
            Layout.fillWidth: true
            Layout.leftMargin: Silica.Theme.horizontalPageMargin
            Layout.rightMargin: Silica.Theme.horizontalPageMargin
            //: Heading of the setup step that adds a fingerprint
            text: qsTr("Unlock with a touch")
            wrapMode: Text.Wrap
            color: Silica.Theme.highlightColor
            font.pixelSize: Silica.Theme.fontSizeLarge
        }

        Silica.Label {
            Layout.fillWidth: true
            Layout.leftMargin: Silica.Theme.horizontalPageMargin
            Layout.rightMargin: Silica.Theme.horizontalPageMargin
            text: qsTr("Add your right thumb. Your passcode still works.")
            wrapMode: Text.Wrap
            color: Silica.Theme.secondaryHighlightColor
            font.pixelSize: Silica.Theme.fontSizeSmall
        }

        Item {
            id: stage

            Layout.fillWidth: true
            Layout.fillHeight: true

            Column {
                x: Silica.Theme.horizontalPageMargin
                width: parent.width - 2 * x
                anchors.verticalCenter: parent.verticalCenter
                spacing: Silica.Theme.paddingLarge

                Silica.FingerprintCoverage {
                    objectName: "fingerprintCoverage"
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: Math.min(parent.width * 0.5, stage.height * 0.25)
                    height: width * 1.2
                    coverage: root.phase === "done" ? 1 : root.passed / Math.max(1, root.stages)
                    litColor: root.phase === "failed" ? Silica.Theme.errorColor : Silica.Theme.highlightColor
                    touching: root.phase === "scanning" && Security.fingerprintTouching
                    error: rejectFlash.running
                    animated: !MMotion.reduceMotion
                    onTouchingChanged: if (touching)
                        HapticManager.tick()
                }

                Silica.Label {
                    objectName: "fingerprintTitle"
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    font.pixelSize: Silica.Theme.fontSizeLarge
                    color: root.phase === "failed" ? Silica.Theme.errorColor : Silica.Theme.highlightColor
                    text: {
                        if (root.phase === "done")
                            return qsTr("Fingerprint added");
                        if (root.phase === "failed")
                            return qsTr("Couldn't add it");
                        if (root.result === "enroll-stage-passed" && root.edge >= 0)
                            return qsTr("Now the edges");
                        if (root.result === "enroll-stage-passed")
                            return qsTr("Lift, then touch again");
                        if (root.result === "enroll-finger-not-centered")
                            return qsTr("Cover the sensor");
                        if (root.result !== "")
                            return qsTr("Didn't catch that");
                        return qsTr("Touch the sensor");
                    }
                }

                Silica.Label {
                    objectName: "fingerprintDetail"
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    color: Silica.Theme.secondaryColor
                    font.pixelSize: Silica.Theme.fontSizeSmall
                    text: {
                        if (root.phase === "done")
                            return qsTr("After a restart, your passcode is asked for first.");
                        if (root.phase === "failed")
                            return root.failure;
                        if (root.result === "enroll-stage-passed" && root.edge === 0)
                            return qsTr("Touch with the tip of your thumb.");
                        if (root.result === "enroll-stage-passed" && root.edge === 1)
                            return qsTr("Roll your thumb a little onto one side.");
                        if (root.result === "enroll-stage-passed" && root.edge === 2)
                            return qsTr("Roll it a little onto the other side.");
                        // The third quarter is touched with the grip that will unlock
                        if (root.result === "enroll-stage-passed" && root.passed * 2 >= root.stages)
                            return qsTr("Hold the phone as you do to unlock, and move your thumb along the key a little each touch.");
                        if (root.result === "enroll-stage-passed")
                            return qsTr("Move your thumb a little each time.");
                        if (root.result === "enroll-finger-not-centered")
                            return qsTr("Rest more of your thumb on it.");
                        if (root.result !== "")
                            return qsTr("Hold your thumb still a moment longer.");
                        return qsTr("Rest your thumb flat on it.");
                    }
                }

                Silica.Label {
                    objectName: "fingerprintStep"
                    anchors.horizontalCenter: parent.horizontalCenter
                    visible: root.phase === "scanning" && root.stages > 0
                    color: Silica.Theme.secondaryColor
                    font.pixelSize: Silica.Theme.fontSizeSmall
                    //: Touches taken so far, of those adding a fingerprint needs
                    text: qsTr("%1 of %2").arg(root.passed).arg(root.stages)
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Silica.Theme.horizontalPageMargin
            Layout.rightMargin: Silica.Theme.horizontalPageMargin
            Layout.bottomMargin: Silica.Theme.paddingMedium
            spacing: Silica.Theme.paddingMedium

            Silica.SecondaryButton {
                objectName: "fingerprintNotNow"
                Layout.fillWidth: true
                visible: root.phase !== "done"
                text: qsTr("Not now")
                onClicked: root.finish()
            }

            Silica.Button {
                objectName: "fingerprintContinue"
                Layout.fillWidth: true
                visible: root.phase === "done" || root.phase === "failed"
                text: root.phase === "done" ? qsTr("Continue") : qsTr("Try again")
                onClicked: {
                    if (root.phase === "done") {
                        dissolve.stop();
                        root.finish();
                    } else {
                        root.start();
                    }
                }
            }
        }
    }
}
