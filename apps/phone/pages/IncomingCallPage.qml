import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import "../Phone.js" as Phone

Page {
    id: root

    property var phone

    readonly property real column: Math.round((width - 2 * Theme.paddingLarge) / 3)

    backNavigation: false

    // Who is calling, in the room above the buttons.
    Column {
        x: Theme.horizontalPageMargin
        y: Math.max(Theme.paddingLarge, (buttons.y - height) * 0.38)
        width: parent.width - 2 * Theme.horizontalPageMargin
        spacing: Theme.paddingMedium

        Label {
            id: heading

            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: qsTr("Incoming call")
            color: Theme.highlightColor
        }
        CallerAvatar {
            // What the room above the buttons leaves beside the text.
            readonly property real fit: buttons.y - heading.height - texts.height - 4 * Theme.paddingLarge

            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.round(Math.min(root.width * 0.3, root.height * 0.3, fit))
            height: width
            visible: fit >= Theme.itemSizeMedium
            name: root.phone.callName
        }
        Column {
            id: texts

            width: parent.width

            Label {
                objectName: "callerLabel"
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: root.phone.callName || Phone.format(root.phone.callNumber) || qsTr("Unknown number")
                font.pixelSize: Theme.fontSizeHuge
                font.weight: Font.ExtraLight
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                Accessible.role: Accessible.Heading
            }
            Label {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                visible: root.phone.callName.length > 0
                text: Phone.format(root.phone.callNumber)
                color: Theme.secondaryColor
            }
        }
    }

    // Decline and Answer at the edges, in a thumb's reach.
    Row {
        id: buttons

        anchors {
            horizontalCenter: parent.horizontalCenter
            bottom: parent.bottom
            bottomMargin: 2 * Theme.paddingLarge
        }

        CallButton {
            name: "decline"
            width: root.column
            size: Theme.itemSizeHuge
            color: Phone.endCallColor
            icon: "image://theme/icon-m-end-call"
            text: qsTr("Decline")
            Accessible.name: qsTr("Decline call from %1").arg(root.phone.callName || root.phone.callNumber)
            onClicked: {
                Telephony.hangup();
                root.phone.closeCallPages();
            }
        }
        CallButton {
            name: "message"
            width: root.column
            box: Theme.itemSizeHuge
            enabled: root.phone.callNumber.length > 0
            icon: "image://theme/icon-m-message"
            text: qsTr("Message")
            Accessible.name: qsTr("Decline and send a message to %1").arg(root.phone.callName || root.phone.callNumber)
            onClicked: {
                const number = root.phone.callNumber;
                Telephony.hangup();
                root.phone.closeCallPages();
                root.phone.sendMessage(number);
            }
        }
        CallButton {
            name: "answer"
            width: root.column
            size: Theme.itemSizeHuge
            color: Phone.answerColor
            icon: "image://theme/icon-m-call"
            text: qsTr("Answer")
            Accessible.name: qsTr("Answer call from %1").arg(root.phone.callName || root.phone.callNumber)
            onClicked: Telephony.answer()
        }
    }
}
