import QtQuick
import Marathon.Cascades

// Shown on the control the keyboard is on, not the one a finger touched.
Rectangle {
    readonly property Item owner: parent

    anchors.fill: parent
    anchors.margins: -Style.line
    visible: owner.activeFocus && Keyboard.navigating
    color: "transparent"
    border.color: Style.accent
    border.width: 2 * Style.line
}
