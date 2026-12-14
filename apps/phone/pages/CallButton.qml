import QtQuick
import Sailfish.Silica 1.0

// A round call control: a flat disc with its icon centred, the label beneath.
MouseArea {
    id: root

    property string name
    property string icon
    property string text
    property bool checked
    // A switch, not a button: lit when on, a ring when off, as Silica's.
    property bool checkable
    property color color: Theme.rgba(Theme.primaryColor, 0.08)
    property real size: Theme.itemSizeLarge
    // The largest disc in the row: each disc centres in it, so labels line up.
    property real box: size

    objectName: name + "Button"
    implicitWidth: Math.max(box, label.implicitWidth)
    implicitHeight: box + Theme.paddingMedium + label.height
    opacity: enabled ? 1 : Theme.opacityLow
    Accessible.role: Accessible.Button
    Accessible.name: text
    Accessible.checkable: checkable
    Accessible.checked: checked
    Accessible.onPressAction: root.clicked(null)

    Rectangle {
        objectName: root.name + "Disc"
        x: Math.round((root.width - width) / 2)
        y: Math.round((root.box - height) / 2)
        width: root.size
        height: width
        radius: width / 2
        color: root.pressed ? Theme.rgba(Theme.highlightBackgroundColor, Theme.highlightBackgroundOpacity) : root.checked ? Theme.highlightColor : root.checkable ? "transparent" : root.color
        border.width: root.checkable && !root.checked && !root.pressed ? Math.max(1, Math.round(Theme.paddingSmall / 4)) : 0
        border.color: Theme.secondaryColor

        Icon {
            objectName: root.name + "Icon"
            anchors.centerIn: parent
            width: Math.round(root.size * 0.45)
            height: width
            sourceSize: Qt.size(width, height)
            source: root.icon
            color: root.checked && !root.pressed ? Theme.highlightDimmerColor : Theme.primaryColor
        }
    }
    Label {
        id: label

        objectName: root.name + "Label"
        anchors.horizontalCenter: parent.horizontalCenter
        y: root.box + Theme.paddingMedium
        text: root.text
        color: Theme.secondaryColor
        font.pixelSize: Theme.fontSizeExtraSmall
        Accessible.ignored: true
    }
}
