pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica

// The whole screen for a call: ringing, and in progress over the lock screen.
Item {
    id: callOverlay

    property string callerNumber: ""
    property string callerName: ""
    property bool isRinging: false
    // Another call rings while one is up: no ringtone over the call.
    property bool waiting: false
    property bool answered: false
    property bool pinShown: false
    // Answered while locked: the call stays here and the session stays locked.
    readonly property bool inCall: answered && SessionStore.isLocked && Modem.callState !== "idle" && Modem.callState !== "terminated"
    readonly property string title: callerName || MPhoneNumber.format(callerNumber) || qsTr("Unknown caller")
    readonly property string initials: {
        const words = callerName.trim().split(/\s+/).filter(w => w.length > 0);
        return words.slice(0, 2).map(w => w[0].toUpperCase()).join("");
    }
    property real answeredAt: 0
    property int elapsed: 0
    readonly property real side: Math.min(width, height)
    // The Phone app's sizes, so a call looks the same locked and unlocked.
    readonly property real bigButton: Silica.Theme.itemSizeHuge
    readonly property real smallButton: Silica.Theme.itemSizeLarge
    // Each control takes a third of the width, so a row's discs and labels line up.
    readonly property real column: Math.round((width - 2 * Silica.Theme.horizontalPageMargin) / 3)
    // The controls sit a share of the height up, in a thumb's reach on a tall phone.
    readonly property real controlsMargin: Math.max(Silica.Theme.paddingLarge * 2, Math.round(height * 0.07))
    // The room between the status bar and the controls, where the caller goes.
    readonly property real callerRoom: (isRinging ? ringControls.y : callControls.y) - Constants.statusBarHeight

    signal unlockRequested

    function show(number, name) {
        callerNumber = number;
        callerName = name || "";
        answered = false;
        waiting = false;
        isRinging = true;
        AudioManagerCpp.playRingtone();
        HapticManager.vibrate(1000);
        Logger.info("IncomingCallOverlay", "Showing call from: " + number);
    }

    function showWaiting(number, name) {
        callerNumber = number;
        callerName = name || "";
        waiting = true;
        isRinging = true;
        HapticManager.vibrate(400);
        Logger.info("IncomingCallOverlay", "A second call is waiting");
    }

    // Ends the ringing prompt; an answered call stays on screen while locked.
    function hide() {
        isRinging = false;
        waiting = false;
        AudioManagerCpp.stopRingtone();
        Logger.info("IncomingCallOverlay", "Hiding call overlay");
    }

    function answer() {
        if (waiting)
            return answerWaiting(false);
        Logger.info("IncomingCallOverlay", "Call answered");
        HapticManager.heavy();
        connected();
        // Last: the call state change can unload this overlay.
        Modem.answer();
    }

    // The call that is up goes on hold, or ends.
    function answerWaiting(endCurrent) {
        HapticManager.heavy();
        connected();
        // Last: the calls changing can unload this overlay.
        Modem.answerWaiting(endCurrent);
    }

    // The call is up, answered here or elsewhere (a headset, another client):
    // Phone shows it, and so does this overlay while locked.
    function connected() {
        answered = true;
        answeredAt = Date.now();
        elapsed = 0;
        hide();
        // After the call is answered: starting an app takes a moment.
        Qt.callLater(UIStore.openApp, "phone", qsTr("Phone"), "");
    }

    function decline() {
        Logger.info("IncomingCallOverlay", "Call declined");
        HapticManager.medium();
        const second = waiting;
        hide();
        // Last: the call state change can unload this overlay.
        if (second)
            Modem.declineWaiting();
        else
            Modem.hangup();
    }

    function silence() {
        AudioManagerCpp.stopRingtone();
        HapticManager.cancelVibration();
    }

    function duration(seconds) {
        const m = Math.floor(seconds / 60), s = seconds % 60;
        return m + ":" + (s < 10 ? "0" : "") + s;
    }

    anchors.fill: parent
    z: Constants.zIndexModalOverlay + 100
    visible: isRinging || (inCall && !pinShown)
    opacity: callOverlay.visible ? 1 : 0

    // A flat disc with its glyph centred and its label beneath. The disc is
    // centred in a box as tall as the row's largest, so the labels line up.
    component CallButton: Item {
        id: button

        property string iconName
        property string label
        property color fill: MColors.controlFill
        property bool checked: false
        // A switch, not a button: lit when on, a ring when off, as Silica's.
        property bool checkable: false
        property real size: callOverlay.smallButton
        property real box: size

        signal activated

        width: callOverlay.column
        height: box + Silica.Theme.paddingMedium + caption.height
        Accessible.role: Accessible.Button
        Accessible.name: label
        Accessible.checkable: checkable
        Accessible.checked: checked
        Accessible.onPressAction: activated()

        Rectangle {
            id: disc

            objectName: "disc"
            x: Math.round((button.width - width) / 2)
            y: Math.round((button.box - height) / 2)
            width: button.size
            height: width
            radius: width / 2
            color: button.checked ? Silica.Theme.highlightColor : button.checkable ? "transparent" : button.fill
            border.width: button.checkable && !button.checked ? Math.max(1, Math.round(Silica.Theme.paddingSmall / 4)) : 0
            border.color: Silica.Theme.lightSecondaryColor
            scale: tap.pressed ? 0.92 : 1

            Behavior on scale {
                NumberAnimation {
                    duration: MMotion.ms(MMotion.micro)
                    easing.type: Easing.OutCubic
                }
            }

            GlyphIcon {
                objectName: "glyph"
                anchors.fill: parent
                name: button.iconName
                size: Math.round(button.size * 0.42)
                color: button.checked ? Silica.Theme.highlightDimmerColor : "white"
            }
            MouseArea {
                id: tap

                anchors.fill: parent
                anchors.margins: -Silica.Theme.paddingSmall
                onClicked: button.activated()
            }
        }
        Silica.Label {
            id: caption

            objectName: "caption"
            anchors.horizontalCenter: parent.horizontalCenter
            y: button.box + Silica.Theme.paddingMedium
            text: button.label
            font.pixelSize: Silica.Theme.fontSizeExtraSmall
            color: Silica.Theme.primaryColor
        }
    }

    KeelAmbienceBackground {
        anchors.fill: parent
        wallpaper: AmbienceService.wallpaperUrl
        light: AmbienceService.light
        brightest: AmbienceService.brightest
        darkest: AmbienceService.darkest
    }

    // Darker towards the buttons, so they read over any wallpaper; e-paper
    // has none.
    Rectangle {
        anchors.fill: parent
        visible: !MColors.eink
        gradient: Gradient {
            GradientStop {
                position: 0
                color: Qt.rgba(0, 0, 0, 0.25)
            }
            GradientStop {
                position: 1
                color: Qt.rgba(0, 0, 0, 0.7)
            }
        }
    }

    // Swallow touches meant for whatever is underneath.
    MouseArea {
        anchors.fill: parent
    }

    // Who is calling, in the top of the room above the controls.
    Column {
        id: identity

        y: Constants.statusBarHeight + Math.max(Silica.Theme.paddingLarge, (callOverlay.callerRoom - height) * 0.25)
        width: parent.width
        spacing: Silica.Theme.paddingLarge * 1.5

        Silica.Label {
            id: status

            anchors.horizontalCenter: parent.horizontalCenter
            text: callOverlay.waiting ? qsTr("Another call") : callOverlay.isRinging ? (Modem.operatorName ? qsTr("Incoming call · %1").arg(Modem.operatorName) : qsTr("Incoming call")) : qsTr("On call · %1").arg(callOverlay.duration(callOverlay.elapsed))
            font.pixelSize: Silica.Theme.fontSizeSmall
            font.features: ({
                    "tnum": 1
                })
            color: Silica.Theme.secondaryHighlightColor
        }

        // The caller: initials (or a figure) in a circle that pulses while it rings.
        Item {
            id: caller

            readonly property real size: Math.round(Math.min(callOverlay.side * (callOverlay.isRinging ? 0.42 : 0.3), callOverlay.callerRoom * 0.3))
            // Room for the ripple's widest ring, so it passes clear of the text.
            readonly property real reach: callOverlay.isRinging ? 1.6 : 1

            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.round(size * reach)
            height: width
            Repeater {
                model: 2

                Rectangle {
                    id: ripple

                    required property int index

                    anchors.centerIn: parent
                    width: caller.size
                    height: width
                    radius: width / 2
                    color: "transparent"
                    border.width: Math.max(1, Math.round(Silica.Theme.paddingSmall / 3))
                    border.color: Silica.Theme.highlightColor
                    opacity: 0
                    visible: callOverlay.isRinging

                    SequentialAnimation {
                        running: MMotion.gate(callOverlay.isRinging && Display.screenOn)
                        loops: Animation.Infinite

                        PauseAnimation {
                            duration: ripple.index * 900
                        }
                        ParallelAnimation {
                            NumberAnimation {
                                target: ripple
                                property: "scale"
                                from: 1
                                to: 1.6
                                duration: MMotion.ms(1800)
                                easing.type: Easing.OutCubic
                            }
                            NumberAnimation {
                                target: ripple
                                property: "opacity"
                                from: 0.45
                                to: 0
                                duration: MMotion.ms(1800)
                            }
                        }
                    }
                }
            }

            Rectangle {
                anchors.centerIn: parent
                width: caller.size
                height: width
                radius: width / 2
                color: Silica.Theme.rgba(Silica.Theme.highlightColor, 0.18)
                border.width: Math.max(1, Math.round(Silica.Theme.paddingSmall / 4))
                border.color: Silica.Theme.rgba(Silica.Theme.highlightColor, 0.5)

                Silica.Label {
                    anchors.centerIn: parent
                    visible: callOverlay.initials !== ""
                    text: callOverlay.initials
                    font.family: Silica.Theme.fontFamilyHeading
                    font.pixelSize: caller.size * 0.36
                    font.weight: Font.Light
                    color: Silica.Theme.highlightColor
                }
                GlyphIcon {
                    anchors.centerIn: parent
                    visible: callOverlay.initials === ""
                    name: "user"
                    size: caller.size * 0.45
                    color: Silica.Theme.highlightColor
                }
            }
        }

        Column {
            anchors.horizontalCenter: parent.horizontalCenter
            width: parent.width - 2 * Silica.Theme.horizontalPageMargin
            spacing: Silica.Theme.paddingSmall

            Silica.Label {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: callOverlay.title
                font.family: Silica.Theme.fontFamilyHeading
                font.pixelSize: Silica.Theme.fontSizeHuge
                font.weight: Font.Light
                fontSizeMode: Text.HorizontalFit
                minimumPixelSize: Silica.Theme.fontSizeLarge
                color: Silica.Theme.primaryColor
                truncationMode: Silica.TruncationMode.Fade
            }
            Silica.Label {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                visible: callOverlay.callerName !== ""
                text: MPhoneNumber.format(callOverlay.callerNumber)
                font.pixelSize: Silica.Theme.fontSizeMedium
                color: Silica.Theme.secondaryColor
            }
        }
    }

    // Ringing: decline and answer at the edges, silence between them.
    Row {
        id: ringControls

        anchors.bottom: parent.bottom
        anchors.bottomMargin: callOverlay.controlsMargin
        anchors.horizontalCenter: parent.horizontalCenter
        visible: callOverlay.isRinging

        CallButton {
            objectName: "declineCall"
            size: callOverlay.bigButton
            fill: "#e5483f"
            iconName: "phone-disconnect"
            label: qsTr("Decline")
            onActivated: callOverlay.decline()
        }
        CallButton {
            objectName: "silenceCall"
            visible: !callOverlay.waiting
            box: callOverlay.bigButton
            iconName: "bell-slash"
            label: qsTr("Silence")
            onActivated: callOverlay.silence()
        }
        CallButton {
            objectName: "endAndAnswer"
            visible: callOverlay.waiting
            box: callOverlay.bigButton
            iconName: "phone-transfer"
            label: qsTr("End and answer")
            onActivated: callOverlay.answerWaiting(true)
        }
        CallButton {
            objectName: "answerCall"
            size: callOverlay.bigButton
            fill: "#289048"
            iconName: "phone"
            label: callOverlay.waiting ? qsTr("Hold and answer") : qsTr("Answer")
            onActivated: callOverlay.answer()
        }
    }

    // In a call over the lock screen, as in the Phone app: speaker, keypad
    // and mute over End call. The keypad is behind the PIN.
    Column {
        id: callControls

        anchors.bottom: parent.bottom
        anchors.bottomMargin: callOverlay.controlsMargin
        anchors.horizontalCenter: parent.horizontalCenter
        spacing: Silica.Theme.paddingLarge
        visible: callOverlay.inCall && !callOverlay.isRinging

        Row {
            CallButton {
                objectName: "speakerCall"
                iconName: "speaker-high"
                label: qsTr("Speaker")
                checkable: true
                checked: Modem.speakerphone
                onActivated: Modem.setSpeakerphone(!Modem.speakerphone)
            }
            CallButton {
                objectName: "unlockForCall"
                iconName: "dots-nine"
                label: qsTr("Keypad")
                onActivated: callOverlay.unlockRequested()
            }
            CallButton {
                objectName: "muteCall"
                iconName: "microphone-slash"
                label: qsTr("Mute")
                checkable: true
                checked: Modem.callMuted
                onActivated: Modem.setCallMuted(!Modem.callMuted)
            }
        }
        CallButton {
            objectName: "endCall"
            anchors.horizontalCenter: parent.horizontalCenter
            size: Silica.Theme.itemSizeExtraLarge
            fill: "#e5483f"
            iconName: "phone-disconnect"
            label: qsTr("End call")
            onActivated: {
                HapticManager.medium();
                Modem.hangup();
            }
        }
    }

    // The call's length, ticking only while it is on a lit screen.
    Timer {
        interval: 1000
        repeat: true
        running: callOverlay.inCall && callOverlay.visible && Display.screenOn
        triggeredOnStart: true
        onTriggered: callOverlay.elapsed = Math.floor((Date.now() - callOverlay.answeredAt) / 1000)
    }

    transform: Translate {
        y: callOverlay.visible ? 0 : -callOverlay.height

        Behavior on y {
            NumberAnimation {
                duration: MMotion.ms(MMotion.quick)
                easing.type: Easing.OutCubic
            }
        }
    }

    Behavior on opacity {
        NumberAnimation {
            duration: MMotion.ms(MMotion.fast)
            easing.type: Easing.OutCubic
        }
    }
}
