import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth

    implicitWidth: availableWidth
    implicitHeight: rows.implicitHeight
    opacity: enabled ? 1 : 0.4

    Column {
        id: rows

        width: parent.width

        Repeater {
            model: root.control.options

            Column {
                required property var modelData
                required property int index

                width: rows.width

                OptionRow {
                    width: parent.width
                    option: parent.modelData
                    onPicked: root.control.selectedIndex = parent.index
                }

                Rectangle {
                    width: parent.width
                    height: Style.line
                    color: Style.divider
                    visible: root.control.dividersVisible
                }
            }
        }
    }
}
