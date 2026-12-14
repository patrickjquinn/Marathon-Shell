import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0

// A carrier code's session: the network's reply, and an answer when it asks.
Page {
    id: root

    property string code
    property bool busy: true
    property bool waiting: false
    property string reply: ""
    property string error: ""

    function send() {
        busy = true;
        Telephony.respondUssd(answerField.text.trim());
        answerField.text = "";
    }

    objectName: "ussdPage"
    Component.onCompleted: Telephony.sendUssd(code)
    onStatusChanged: if (status === PageStatus.Deactivating && (waiting || busy))
        Telephony.cancelUssd()

    Connections {
        target: Telephony

        function onUssdReply(text, waiting) {
            root.busy = false;
            root.reply = text;
            root.waiting = waiting;
        }
        function onUssdFailed(reason) {
            root.busy = false;
            root.waiting = false;
            root.error = reason;
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column

            width: parent.width
            spacing: Theme.paddingLarge

            PageHeader {
                title: root.code
            }
            BusyIndicator {
                objectName: "ussdBusy"
                anchors.horizontalCenter: parent.horizontalCenter
                size: BusyIndicatorSize.Large
                running: root.busy
                visible: running
            }
            Label {
                objectName: "ussdReply"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                color: root.error !== "" ? Theme.errorColor : Theme.highlightColor
                text: root.busy ? qsTr("Sending code…") : root.error !== "" ? qsTr("Couldn't send the code: %1").arg(root.error) : root.reply
            }
            TextField {
                id: answerField

                objectName: "ussdAnswer"
                width: parent.width
                visible: root.waiting && !root.busy
                label: qsTr("Reply")
                placeholderText: qsTr("Reply")
                inputMethodHints: Qt.ImhPreferNumbers | Qt.ImhNoPredictiveText
                EnterKey.enabled: text.trim() !== ""
                EnterKey.iconSource: "image://theme/icon-m-enter-accept"
                EnterKey.onClicked: root.send()
            }
            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Theme.paddingLarge

                Button {
                    objectName: "ussdSend"
                    visible: root.waiting && !root.busy
                    enabled: answerField.text.trim() !== ""
                    text: qsTr("Send")
                    onClicked: root.send()
                }
                Button {
                    objectName: "ussdClose"
                    text: root.waiting || root.busy ? qsTr("Cancel") : qsTr("Done")
                    onClicked: pageStack.pop()
                }
            }
        }
    }
}
