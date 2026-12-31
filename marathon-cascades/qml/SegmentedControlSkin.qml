import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du

    implicitWidth: availableWidth
    implicitHeight: 9 * du
    opacity: enabled ? 1 : 0.4

    Rectangle {
        anchors.fill: parent
        color: Style.fill
        radius: height / 2
    }

    Row {
        anchors.fill: parent

        Repeater {
            id: segments

            model: root.control.options

            Item {
                id: segment

                required property var modelData
                required property int index

                width: root.width / segments.count
                height: root.height
                enabled: modelData.enabled
                activeFocusOnTab: true
                Accessible.role: Accessible.RadioButton
                Accessible.name: modelData.text
                Accessible.checked: modelData.selected
                Accessible.onPressAction: root.control.selectedIndex = index
                Keys.onReturnPressed: root.control.selectedIndex = index

                Rectangle {
                    anchors.fill: parent
                    anchors.margins: 0.5 * root.du
                    radius: height / 2
                    color: segment.modelData.selected ? Style.accentFill : tap.pressed ? Style.pressedFill : "transparent"
                }

                FocusRing {
                    radius: height / 2
                }

                Row {
                    anchors.centerIn: parent
                    spacing: icon.visible && label.text ? root.du : 0

                    Picture {
                        id: icon

                        source: segment.modelData.imageSource
                        image: segment.modelData.image
                        visible: implicitWidth > 0
                        width: 5 * root.du
                        height: width
                        tint: label.color
                        anchors.verticalCenter: parent.verticalCenter
                    }

                    Text {
                        id: label

                        width: Math.min(implicitWidth, segment.width - 2 * root.du - (icon.visible ? 6 * root.du : 0))
                        text: segment.modelData.text
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: !segment.enabled ? Style.hintText : segment.modelData.selected ? Style.accent : Style.text
                        font.family: Style.fontFamily
                        font.pixelSize: Style.smallText
                        font.weight: Font.Normal
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }

                TapHandler {
                    id: tap

                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: root.control.selectedIndex = segment.index
                }
            }
        }
    }
}
