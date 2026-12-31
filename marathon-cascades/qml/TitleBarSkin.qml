import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property var bar: control.parent
    readonly property real du: Style.du
    readonly property bool hasActions: !!bar.dismissAction || !!bar.acceptAction

    Rectangle {
        anchors.fill: parent
        color: Style.surface
    }

    Picture {
        anchors.fill: parent
        source: root.bar.backgroundImageSource
        visible: implicitWidth > 0
    }

    Item {
        id: row

        width: parent.width
        height: 11 * root.du
        visible: root.hasActions || root.bar.kind === 0 || root.bar.title !== ""

        BarButton {
            id: dismiss

            anchors.left: parent.left
            anchors.leftMargin: root.du
            anchors.verticalCenter: parent.verticalCenter
            action: root.bar.dismissAction
        }

        BarButton {
            id: accept

            anchors.right: parent.right
            anchors.rightMargin: root.du
            anchors.verticalCenter: parent.verticalCenter
            action: root.bar.acceptAction
            filled: true
        }

        Picture {
            id: logo

            anchors.left: parent.left
            anchors.leftMargin: 2 * root.du
            anchors.verticalCenter: parent.verticalCenter
            source: root.bar.imageSource
            visible: implicitWidth > 0 && !root.hasActions
            width: visible ? 7 * root.du : 0
            height: 7 * root.du
        }

        Text {
            readonly property real side: Math.max(dismiss.width, accept.width) + 2 * root.du

            anchors.verticalCenter: parent.verticalCenter
            x: root.hasActions ? side : logo.width + (logo.visible ? 4 : 2) * root.du
            width: parent.width - x - (root.hasActions ? side : 2 * root.du)
            horizontalAlignment: root.hasActions ? Text.AlignHCenter : Text.AlignLeft
            text: root.bar.title
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: root.hasActions ? Style.text : Style.accent
            font.family: Style.fontFamily
            font.pixelSize: root.hasActions ? Style.titleText : 1.2 * Style.titleText
            font.weight: Style.fontWeight
            Accessible.role: Accessible.Heading
            Accessible.name: text
        }
    }

    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: Style.line
        color: Style.divider
    }
}
