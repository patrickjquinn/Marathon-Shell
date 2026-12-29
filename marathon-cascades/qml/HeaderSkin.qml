import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du

    implicitWidth: availableWidth
    implicitHeight: 6.5 * du
    Accessible.role: Accessible.Heading
    Accessible.name: control.title

    Text {
        x: 2 * root.du
        width: parent.width - 6 * root.du - subtitle.width
        anchors.verticalCenter: parent.verticalCenter
        text: root.control.title
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: Style.accent
        font.family: Style.fontFamily
        font.pixelSize: Style.smallText
        font.weight: Font.Normal
    }

    Text {
        id: subtitle

        anchors.right: parent.right
        anchors.rightMargin: 2 * root.du
        width: Math.min(implicitWidth, parent.width / 2)
        anchors.verticalCenter: parent.verticalCenter
        text: root.control.subtitle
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
        color: Style.accentFill
    }
}
