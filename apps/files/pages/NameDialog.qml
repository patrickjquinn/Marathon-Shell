pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0

// A name for a new folder, or a new name for a file or folder.
Dialog {
    id: dialog

    property string title
    property alias name: nameField.text

    signal named(string name)

    canAccept: name.trim() !== "" && name.indexOf("/") < 0
    onAccepted: named(name.trim())
    // Ready to type: the name without its extension selected.
    onStatusChanged: if (status === PageStatus.Active) {
        nameField.forceActiveFocus();
        const dot = nameField.text.lastIndexOf(".");
        nameField.select(0, dot > 0 ? dot : nameField.text.length);
    }

    Column {
        width: parent.width

        DialogHeader {
            title: dialog.title
        }
        TextField {
            id: nameField

            objectName: "nameField"
            width: parent.width
            label: qsTr("Name")
            placeholderText: label
            description: dialog.name.indexOf("/") >= 0 ? qsTr("A name can't contain /") : ""
            errorHighlight: dialog.name.indexOf("/") >= 0
            inputMethodHints: Qt.ImhNoPredictiveText
            EnterKey.enabled: dialog.canAccept
            EnterKey.iconSource: "image://theme/icon-m-enter-accept"
            EnterKey.onClicked: dialog.accept()
        }
    }
}
