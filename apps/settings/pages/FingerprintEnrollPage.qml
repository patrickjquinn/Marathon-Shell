import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import "../SettingsLogic.js" as Logic

// Adding a fingerprint: each touch on the sensor, the ridges the touches
// have covered so far, and what to do next. Leaving stops the enrolment.
Page {
    id: page

    property string finger: ""
    property string pin: ""
    // "scanning", "done" or "failed".
    property string phase: "scanning"
    property string result: ""
    property int passed: 0
    property int stages: Security.fingerprintStages
    property string failure: ""
    property bool started: false
    readonly property var guidance: Logic.enrollGuidance(result, passed, stages, Security.fingerprintScanType)

    // A touch the sensor couldn't use: a double buzz and a red flash.
    function reject() {
        Haptics.heavy();
        secondBuzz.restart();
        rejectFlash.restart();
    }

    function retry() {
        pageStack.replace(Qt.resolvedUrl("AddFingerprintDialog.qml"), {
            finger: page.finger,
            error: page.failure
        });
    }

    onStatusChanged: {
        if (status === PageStatus.Active && !started) {
            started = true;
            Security.enrollFingerprint(finger, pin);
        } else if (status === PageStatus.Deactivating && phase === "scanning") {
            Security.cancelFingerprintEnroll();
        }
    }

    Connections {
        target: Security

        function onFingerprintEnrollStatus(result, passed, stages) {
            page.result = result;
            page.passed = passed;
            if (stages > 0)
                page.stages = stages;
            if (result === "enroll-stage-passed")
                Haptics.medium();
            else if (page.guidance.retry)
                page.reject();
        }
        function onFingerprintEnrolled(finger) {
            if (finger !== page.finger)
                return;
            page.phase = "done";
            Haptics.heavy();
            dissolve.start();
        }
        function onFingerprintFailed(reason) {
            if (page.phase !== "scanning")
                return;
            page.phase = "failed";
            page.failure = reason;
            Haptics.heavy();
        }
    }

    Timer {
        id: secondBuzz

        interval: 120
        onTriggered: Haptics.heavy()
    }

    Timer {
        id: rejectFlash

        interval: 600
    }

    // Done: the print completes, then the page fades back to the fingers.
    SequentialAnimation {
        id: dissolve

        PauseAnimation {
            duration: 1000
        }
        FadeAnimation {
            target: flickable
            to: 0
        }
        ScriptAction {
            script: {
                if (page.status === PageStatus.Active)
                    pageStack.pop(undefined, PageStackAction.Immediate);
            }
        }
    }

    SilicaFlickable {
        id: flickable

        anchors.fill: parent
        contentHeight: column.height + button.height + 2 * Theme.paddingLarge

        Column {
            id: column

            width: parent.width
            spacing: Theme.paddingLarge

            PageHeader {
                id: header

                title: Logic.fingerName(page.finger)
                description: qsTr("Add fingerprint")
            }
            // The print and its words, centred between the header and the button.
            Item {
                width: parent.width
                height: Math.max(body.height, page.height - header.height - button.height - 4 * Theme.paddingLarge)

                Column {
                    id: body

                    width: parent.width
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Theme.paddingLarge

                    FingerprintCoverage {
                        objectName: "coverage"
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: Math.min(page.width * 0.5, page.height * 0.3)
                        coverage: page.phase === "done" ? 1 : page.passed / Math.max(1, page.stages)
                        litColor: page.phase === "failed" ? Theme.errorColor : Theme.highlightColor
                        touching: page.phase === "scanning" && Security.fingerprintTouching
                        error: rejectFlash.running
                        animated: !Settings.reduceMotion
                        onTouchingChanged: if (touching)
                            Haptics.light()
                    }
                    Label {
                        objectName: "enrollTitle"
                        x: Theme.horizontalPageMargin
                        width: parent.width - 2 * Theme.horizontalPageMargin
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.fontSizeLarge
                        color: page.phase === "failed" ? Theme.errorColor : Theme.highlightColor
                        text: page.phase === "done" ? qsTr("Fingerprint added") : page.phase === "failed" ? qsTr("Couldn't add it") : page.guidance.title
                    }
                    Label {
                        objectName: "enrollDetail"
                        x: Theme.horizontalPageMargin
                        width: parent.width - 2 * Theme.horizontalPageMargin
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        color: Theme.secondaryColor
                        text: page.phase === "done" ? qsTr("Touch the sensor to unlock your phone. Your PIN is still asked for after a restart.") : page.phase === "failed" ? page.failure : page.guidance.detail
                    }
                    Label {
                        objectName: "enrollStep"
                        anchors.horizontalCenter: parent.horizontalCenter
                        visible: page.phase === "scanning" && page.stages > 0
                        font.pixelSize: Theme.fontSizeSmall
                        color: Theme.secondaryColor
                        //: Touches taken so far, of those an enrolment needs
                        text: qsTr("%1 of %2").arg(page.passed).arg(page.stages)
                    }
                }
            }
        }

        Button {
            id: button

            objectName: "enrollButton"
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.max(column.height + Theme.paddingLarge, page.height - height - 2 * Theme.paddingLarge)
            text: page.phase === "done" ? qsTr("Done") : page.phase === "failed" ? qsTr("Try again") : qsTr("Cancel")
            onClicked: {
                dissolve.stop();
                if (page.phase === "failed")
                    page.retry();
                else
                    pageStack.pop();
            }
        }
    }
}
