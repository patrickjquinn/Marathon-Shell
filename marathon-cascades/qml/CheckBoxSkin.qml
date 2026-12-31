import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du

    implicitWidth: 6 * du + (label.text ? 2 * du + label.implicitWidth : 0)
    implicitHeight: Math.max(9 * du, label.implicitHeight)
    opacity: enabled ? 1 : 0.4
    activeFocusOnTab: true
    Accessible.role: Accessible.CheckBox
    Accessible.name: control.accessibility.name || control.text
    Accessible.checkable: true
    Accessible.checked: control.checked
    Accessible.onToggleAction: control.activate()
    Accessible.onPressAction: control.activate()

    Rectangle {
        id: box

        width: 6 * root.du
        height: width
        radius: 0.5 * root.du
        anchors.verticalCenter: parent.verticalCenter
        color: root.control.checked ? Style.accent : tap.pressed ? Style.pressedFill : Style.fill
        border.color: root.control.checked ? Style.accent : Style.hintText
        border.width: Style.line

        Glyph {
            anchors.fill: parent
            anchors.margins: 0.7 * root.du
            name: "check"
            color: Style.onAccent
            visible: root.control.checked
        }

        FocusRing {
            visible: root.activeFocus && Keyboard.navigating
        }
    }

    Text {
        id: label

        x: 8 * root.du
        width: root.availableWidth - x
        anchors.verticalCenter: parent.verticalCenter
        text: root.control.text
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Style.text
        font.family: Style.fontFamily
        font.pixelSize: Style.bodyText
        font.weight: Style.fontWeight
    }

    TapHandler {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.control.activate()
    }
}
