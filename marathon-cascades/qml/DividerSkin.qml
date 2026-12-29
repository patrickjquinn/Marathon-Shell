import QtQuick
import Marathon.Cascades

Rectangle {
    property var control
    property real availableWidth

    implicitWidth: availableWidth
    implicitHeight: Style.line
    color: Style.divider
}
