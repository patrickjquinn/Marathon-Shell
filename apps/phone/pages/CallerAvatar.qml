import QtQuick
import Sailfish.Silica 1.0
import "../Phone.js" as Phone

// The caller's initials, or a figure for a number, in a tinted disc.
Rectangle {
    id: root

    property string name

    readonly property string initials: Phone.initials(name)

    radius: width / 2
    color: Theme.rgba(Theme.highlightColor, 0.18)
    border.width: Math.max(1, Math.round(Theme.paddingSmall / 4))
    border.color: Theme.rgba(Theme.highlightColor, 0.5)
    Accessible.ignored: true

    Label {
        anchors.centerIn: parent
        visible: root.initials !== ""
        text: root.initials
        font.family: Theme.fontFamilyHeading
        font.pixelSize: Math.round(root.width * 0.36)
        color: Theme.highlightColor
    }
    Icon {
        anchors.centerIn: parent
        visible: root.initials === ""
        width: Math.round(root.width * 0.45)
        height: width
        sourceSize: Qt.size(width, height)
        source: "image://theme/icon-m-person"
        color: Theme.highlightColor
    }
}
