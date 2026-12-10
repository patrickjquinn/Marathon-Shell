pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica
import "../../core/PinKeys.js" as PinKeys

// Digits are cleared whenever the beat is hidden or shown: reset() runs from onVisibleChanged.
Item {
    id: root

    readonly property int requiredLength: 6
    // "enter" → first attempt, "confirm" → re-enter to verify.
    property string stage: "enter"
    property string enteredPin: ""
    property string confirmedPin: ""
    property string error: ""
    // Saving is asynchronous: the beat moves on once the PIN is really stored.
    property bool saving: false
    readonly property bool pinSet: Security.hasQuickPIN
    readonly property string currentPin: stage === "enter" ? enteredPin : confirmedPin

    signal done

    function reset() {
        stage = "enter";
        enteredPin = "";
        confirmedPin = "";
        error = "";
    }

    // Confirm steps back to enter; anything else lets the coordinator leave.
    function handleBack(): bool {
        const onConfirm = stage === "confirm";
        reset();
        return onConfirm;
    }

    function appendDigit(d) {
        if (saving || currentPin.length >= requiredLength)
            return;
        if (stage === "enter")
            enteredPin += d;
        else
            confirmedPin += d;
        error = "";
        HapticManager.light();
        if (currentPin.length === requiredLength)
            tryAdvance();
    }

    function deleteDigit() {
        if (saving)
            return;
        if (stage === "enter" && enteredPin.length > 0)
            enteredPin = enteredPin.slice(0, -1);
        else if (stage === "confirm" && confirmedPin.length > 0)
            confirmedPin = confirmedPin.slice(0, -1);
        HapticManager.light();
    }

    function tryAdvance() {
        if (stage === "enter") {
            stage = "confirm";
            error = "";
        } else if (confirmedPin !== enteredPin) {
            error = qsTr("Passcodes don't match. Try again.");
            confirmedPin = "";
            HapticManager.medium();
        } else {
            error = "";
            saving = true;
            if (!Security.setQuickPINFirstRun(enteredPin))
                saveFailed();
        }
    }

    function saveFailed() {
        saving = false;
        reset();
        error = qsTr("Couldn't save the passcode. Try again.");
        HapticManager.medium();
    }

    onPinSetChanged: {
        if (saving && pinSet) {
            saving = false;
            HapticManager.medium();
            done();
        }
    }

    Connections {
        target: Security
        enabled: root.saving

        function onAuthenticationFailed(reason) {
            root.saveFailed();
        }
    }

    onVisibleChanged: {
        reset();
        if (visible)
            forceActiveFocus();
    }

    Keys.onPressed: function (event) {
        const digit = PinKeys.digit(event.key);
        if (digit !== "") {
            appendDigit(digit);
            event.accepted = true;
        } else if (event.key === Qt.Key_Backspace || event.key === Qt.Key_Delete) {
            deleteDigit();
            event.accepted = true;
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (currentPin.length >= requiredLength)
                tryAdvance();
            event.accepted = true;
        }
    }

    Column {
        id: heading

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.topMargin: Silica.Theme.paddingLarge
        anchors.leftMargin: Silica.Theme.horizontalPageMargin
        anchors.rightMargin: Silica.Theme.horizontalPageMargin
        spacing: Silica.Theme.paddingMedium

        Silica.Label {
            width: parent.width
            //: Heading of the setup step that sets the passcode
            text: qsTr("Keep it private")
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: Silica.Theme.highlightColor
            font.pixelSize: Silica.Theme.fontSizeLarge
        }

        Silica.Label {
            width: parent.width
            text: root.stage === "enter" ? qsTr("Choose a passcode for your messages, photos and accounts.") : qsTr("Re-enter the same passcode.")
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: Silica.Theme.secondaryHighlightColor
            font.pixelSize: Silica.Theme.fontSizeSmall
        }
    }

    Item {
        id: padArea

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: heading.bottom
        anchors.topMargin: Silica.Theme.paddingMedium
        anchors.bottom: parent.bottom

        // Centred as the lock screen's pad is; shrinks to fit short screens
        // rather than clipping the bottom row.
        Column {
            id: padGroup

            objectName: "oobePadGroup"
            width: parent.width
            anchors.centerIn: parent
            anchors.verticalCenterOffset: scale < 1 || Constants.isSquareScreen ? 0 : Math.round(-20 * Constants.scaleFactor)
            spacing: Silica.Theme.paddingMedium
            scale: Math.min(1, padArea.height / height)

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Silica.Theme.paddingLarge

                Repeater {
                    model: root.requiredLength

                    Rectangle {
                        required property int index

                        readonly property bool filled: index < root.currentPin.length

                        objectName: "oobeDot" + index
                        width: Silica.Theme.paddingLarge
                        height: Silica.Theme.paddingLarge
                        radius: width / 2
                        color: filled ? Silica.Theme.highlightColor : "transparent"
                        border.width: Math.max(1, Math.round(Silica.Theme.paddingSmall / 4))
                        border.color: filled ? Silica.Theme.highlightColor : Silica.Theme.rgba(Silica.Theme.primaryColor, 0.35)

                        Behavior on color {
                            ColorAnimation {
                                duration: MMotion.ms(120)
                            }
                        }
                    }
                }
            }

            Silica.Label {
                objectName: "oobeError"
                x: Silica.Theme.horizontalPageMargin
                width: parent.width - 2 * x
                text: root.error
                opacity: root.error.length > 0 ? 1 : 0
                color: Silica.Theme.errorColor
                font.pixelSize: Silica.Theme.fontSizeSmall
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
                Accessible.ignored: text.length === 0
            }

            Item {
                id: pad

                readonly property real step: keypad._buttonWidth + keypad._horizontalSpacing

                width: parent.width
                height: keypad.height

                Silica.Keypad {
                    id: keypad

                    objectName: "oobeKeypad"
                    width: parent.width
                    vanityDialNumbersVisible: false
                    symbolsVisible: false
                    onClicked: function (number) {
                        root.appendDigit(number);
                    }
                }

                // Keel's keys have no accessible names: these stand over them
                // for screen readers and leave touches to the keys.
                Repeater {
                    model: ["1", "2", "3", "4", "5", "6", "7", "8", "9", "", "0"]

                    Item {
                        required property string modelData
                        required property int index

                        function press() {
                            root.appendDigit(modelData);
                        }

                        objectName: "oobeKeyName" + modelData
                        x: keypad._horizontalPadding + (index % 3) * pad.step
                        y: Math.floor(index / 3) * keypad._rowHeight
                        width: keypad._buttonWidth
                        height: keypad._rowHeight
                        visible: modelData !== ""
                        Accessible.role: Accessible.Button
                        Accessible.name: modelData
                        Accessible.onPressAction: press()
                    }
                }

                Silica.IconButton {
                    objectName: "oobeDelete"
                    // Right-hand column of the bottom row, beside 0.
                    x: (pad.width - 3 * keypad._buttonWidth - 2 * keypad._horizontalSpacing) / 2 + 2 * pad.step + (keypad._buttonWidth - width) / 2
                    y: pad.height - keypad._rowHeight + (keypad._rowHeight - height) / 2
                    enabled: root.currentPin.length > 0
                    icon.source: "image://theme/icon-m-backspace"
                    Accessible.name: qsTr("Delete")
                    onClicked: root.deleteDigit()
                }
            }
        }
    }
}
