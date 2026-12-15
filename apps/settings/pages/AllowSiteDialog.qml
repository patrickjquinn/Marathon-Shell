import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0

Dialog {
    id: dialog

    property alias site: siteField.text

    canAccept: site.trim() !== ""

    Column {
        width: parent.width

        DialogHeader {
            acceptText: qsTr("Allow")
            title: qsTr("Allow a site")
        }
        TextField {
            id: siteField

            objectName: "siteField"
            width: parent.width
            label: qsTr("Site")
            placeholderText: "example.com" // i18n: literal
            description: qsTr("Never blocked, nor anything under it. A link works too.")
            inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
            focus: true
            EnterKey.enabled: dialog.canAccept
            EnterKey.iconSource: "image://theme/icon-m-enter-accept"
            EnterKey.onClicked: dialog.accept()
        }
    }
}
