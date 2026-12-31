import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property int format: control.textFormat === 1 ? Text.PlainText : control.textFormat === 2 ? Text.StyledText : Text.AutoText
    readonly property bool bold: control.description !== ""

    implicitWidth: availableWidth
    implicitHeight: Math.max(11 * du, texts.implicitHeight + 3 * du)
    opacity: enabled ? 1 : 0.4
    Accessible.role: Accessible.ListItem
    Accessible.name: control.accessibility.name || [control.title, control.description, control.status].filter(t => t).join(", ")

    Picture {
        id: picture

        source: root.control.imageSource
        image: root.control.image
        width: visible ? 11 * root.du : 0
        height: 11 * root.du
        visible: implicitWidth > 0 || root.control.imageSpaceReserved
        anchors.verticalCenter: parent.verticalCenter
    }

    Column {
        id: texts

        anchors.left: picture.right
        anchors.leftMargin: 2 * root.du
        anchors.right: parent.right
        anchors.rightMargin: 2 * root.du
        anchors.verticalCenter: parent.verticalCenter

        Text {
            width: parent.width - (root.bold ? 0 : status.width)
            text: root.control.title
            textFormat: root.format
            elide: Text.ElideRight
            maximumLineCount: 1
            color: Style.text
            font.family: Style.fontFamily
            font.pixelSize: Style.titleText
            font.weight: Style.fontWeight
        }

        Text {
            width: parent.width - status.width
            text: root.control.description
            visible: text !== ""
            textFormat: root.format
            elide: Text.ElideRight
            maximumLineCount: 1
            color: Style.secondaryText
            font.family: Style.fontFamily
            font.pixelSize: Style.smallText
            font.weight: Style.fontWeight
        }
    }

    Text {
        id: status

        anchors.right: texts.right
        anchors.bottom: root.bold ? texts.bottom : undefined
        anchors.verticalCenter: root.bold ? undefined : parent.verticalCenter
        width: text ? Math.min(implicitWidth, texts.width / 2) : 0
        leftPadding: text ? 2 * root.du : 0
        text: root.control.status
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: Style.secondaryText
        font.family: Style.fontFamily
        font.pixelSize: Style.smallText
        font.weight: Style.fontWeight
    }

    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: Style.line
        color: Style.divider
    }
}
