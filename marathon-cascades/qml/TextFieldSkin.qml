import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property bool invalid: !!control.validator && control.validator.state === 3 && field.text !== ""

    implicitWidth: 40 * du
    implicitHeight: 10.5 * du + (error.visible ? error.implicitHeight : 0)
    opacity: enabled ? 1 : 0.4

    Rectangle {
        id: box

        width: parent.width
        height: 10.5 * root.du
        radius: 0.5 * root.du
        color: Style.fill
        visible: root.control.backgroundVisible

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: Style.line * (field.activeFocus ? 2 : 1)
            color: root.invalid ? Style.error : field.activeFocus ? Style.accent : Style.hintText
        }
    }

    Item {
        anchors.fill: box
        anchors.leftMargin: 1.5 * root.du
        anchors.rightMargin: clear.visible ? clear.width : 1.5 * root.du
        clip: true

        Text {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            text: root.control.hintText
            textFormat: Text.PlainText
            visible: field.length === 0 && field.preeditText === ""
            elide: Text.ElideRight
            color: Style.hintText
            font: field.font
            horizontalAlignment: field.horizontalAlignment
        }

        TextInput {
            id: field

            width: parent.width
            height: parent.height
            verticalAlignment: TextInput.AlignVCenter
            horizontalAlignment: root.control.horizontalText
            readOnly: !root.control.editable
            maximumLength: root.control.maximumLength > 0 ? root.control.maximumLength : 32767
            echoMode: root.control.password ? TextInput.Password : TextInput.Normal
            passwordCharacter: "\u2022"
            passwordMaskDelay: 800
            inputMethodHints: root.control.inputHints
            font: root.control.font
            color: root.control.ink
            selectionColor: Style.accent
            selectedTextColor: Style.onAccent
            selectByMouse: true
            activeFocusOnTab: true
            clip: true
            EnterKey.type: [Qt.EnterKeyDefault, Qt.EnterKeyGo, Qt.EnterKeyDone, Qt.EnterKeyReturn, Qt.EnterKeyGo, Qt.EnterKeyGo, Qt.EnterKeyNext, Qt.EnterKeyDefault, Qt.EnterKeyDone, Qt.EnterKeySearch, Qt.EnterKeySend, Qt.EnterKeyDone][root.control.input.submitKey]
            Accessible.name: root.control.accessibility.name || root.control.hintText
            onTextChanged: root.control.edited()
            onAccepted: root.control.submit()
            Component.onCompleted: root.control.attachText(field)
        }
    }

    Item {
        id: clear

        anchors.right: box.right
        width: 9 * root.du
        height: box.height
        visible: !!root.control.clearButtonVisible && root.control.editable && field.activeFocus && field.length > 0
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Clear")
        Accessible.onPressAction: field.clear()

        Glyph {
            anchors.centerIn: parent
            width: 4 * root.du
            height: width
            name: "close"
            color: Style.secondaryText
        }

        TapHandler {
            onTapped: field.clear()
        }
    }

    Text {
        id: error

        anchors.top: box.bottom
        x: 1.5 * root.du
        width: root.availableWidth - 3 * root.du
        visible: root.invalid && text !== ""
        text: root.control.validator ? root.control.validator.errorMessage : ""
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Style.error
        font.family: Style.fontFamily
        font.pixelSize: Style.smallText
    }
}
