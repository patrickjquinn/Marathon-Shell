import QtQuick
import Marathon.Cascades

// The field of a prompt, by its SystemUiInputField.
FocusScope {
    id: root

    property var field
    property alias text: input.text
    readonly property real du: Style.du

    signal edited
    signal accepted

    height: 10.5 * du

    Rectangle {
        anchors.fill: parent
        radius: 0.5 * root.du
        color: Style.fill

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: Style.line * 2
            color: Style.accent
        }
    }

    Text {
        anchors.fill: input
        verticalAlignment: Text.AlignVCenter
        visible: input.length === 0 && input.preeditText === ""
        text: root.field ? root.field.emptyText : ""
        elide: Text.ElideRight
        color: Style.hintText
        font: input.font
    }

    TextInput {
        id: input

        readonly property int mode: root.field ? root.field.inputMode : 0

        focus: true
        anchors.fill: parent
        anchors.leftMargin: 1.5 * root.du
        anchors.rightMargin: 1.5 * root.du
        verticalAlignment: TextInput.AlignVCenter
        clip: true
        text: root.field ? root.field.defaultText : ""
        maximumLength: root.field && root.field.maximumLength > 0 ? root.field.maximumLength : 32767
        echoMode: mode === 1 ? TextInput.Password : TextInput.Normal
        inputMethodHints: [0, Qt.ImhSensitiveData | Qt.ImhNoPredictiveText, Qt.ImhPreferNumbers, Qt.ImhDialableCharactersOnly, Qt.ImhEmailCharactersOnly][mode]
        color: Style.text
        selectionColor: Style.accent
        selectedTextColor: Style.onAccent
        selectByMouse: true
        activeFocusOnTab: true
        font.family: Style.fontFamily
        font.pixelSize: Style.bodyText
        font.weight: Style.fontWeight
        onTextEdited: root.edited()
        onAccepted: root.accepted()
    }
}
