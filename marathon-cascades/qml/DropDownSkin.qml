import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du

    implicitWidth: availableWidth
    implicitHeight: 11 * du + (control.expanded ? rows.implicitHeight : 0)
    opacity: enabled ? 1 : 0.4

    Rectangle {
        anchors.fill: parent
        radius: root.du
        color: Style.fill
    }

    Item {
        id: head

        width: parent.width
        height: 11 * root.du
        activeFocusOnTab: true
        Accessible.role: Accessible.ComboBox
        Accessible.name: root.control.accessibility.name || root.control.title
        Accessible.description: chosen.text
        Accessible.onPressAction: root.control.activate()

        Rectangle {
            anchors.fill: parent
            radius: root.du
            color: tap.pressed ? Style.pressedFill : "transparent"
        }

        FocusRing {
            radius: root.du
        }

        Text {
            id: title

            x: 2 * root.du
            width: Math.min(implicitWidth, chosen.text ? (parent.width - 10 * root.du) * 0.6 : parent.width - 10 * root.du)
            anchors.verticalCenter: parent.verticalCenter
            text: root.control.title
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Style.text
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Style.fontWeight
        }

        Text {
            id: chosen

            anchors.left: title.right
            anchors.leftMargin: 2 * root.du
            anchors.right: arrow.left
            anchors.rightMargin: root.du
            anchors.verticalCenter: parent.verticalCenter
            horizontalAlignment: title.text ? Text.AlignRight : Text.AlignLeft
            text: root.control.selectedOption ? root.control.selectedOption.text : ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Style.accent
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Style.fontWeight
        }

        Glyph {
            id: arrow

            anchors.right: parent.right
            anchors.rightMargin: 2 * root.du
            anchors.verticalCenter: parent.verticalCenter
            width: 4 * root.du
            height: width
            name: root.control.expanded ? "up" : "down"
            color: Style.secondaryText
        }

        TapHandler {
            id: tap

            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: root.control.activate()
        }
    }

    Column {
        id: rows

        y: head.height
        width: parent.width
        visible: root.control.expanded

        Repeater {
            model: root.control.expanded ? root.control.options : null

            OptionRow {
                required property var modelData
                required property int index

                width: rows.width
                option: modelData
                onPicked: {
                    root.control.selectedIndex = index;
                    root.control.expanded = false;
                }
            }
        }
    }
}
