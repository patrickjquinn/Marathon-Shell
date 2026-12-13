import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import "../SettingsLogic.js" as Logic

Dialog {
    id: dialog

    property alias number: numberField.text

    objectName: "ownNumberDialog"
    canAccept: number.trim() === "" || Logic.ownNumberValid(number)

    Column {
        width: parent.width

        DialogHeader {
            acceptText: qsTr("Save")
            title: qsTr("My number")
        }
        TextField {
            id: numberField

            objectName: "numberField"
            width: parent.width
            label: qsTr("Phone number")
            placeholderText: qsTr("Phone number")
            description: dialog.canAccept ? qsTr("Saved on the SIM where it allows, and on this phone") : qsTr("Enter a phone number")
            errorHighlight: !dialog.canAccept
            inputMethodHints: Qt.ImhDialableCharactersOnly | Qt.ImhNoPredictiveText
            focus: true
            EnterKey.enabled: dialog.canAccept
            EnterKey.iconSource: "image://theme/icon-m-enter-accept"
            EnterKey.onClicked: dialog.accept()
        }
    }
}
