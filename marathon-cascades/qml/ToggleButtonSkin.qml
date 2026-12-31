import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property bool on: control.checked

    implicitWidth: 13 * du
    implicitHeight: 9 * du
    opacity: enabled ? 1 : 0.4
    activeFocusOnTab: true
    Accessible.role: Accessible.CheckBox
    Accessible.name: control.accessibility.name
    Accessible.checkable: true
    Accessible.checked: on
    Accessible.onToggleAction: control.activate()
    Accessible.onPressAction: control.activate()

    Rectangle {
        id: track

        anchors.centerIn: parent
        width: 11.5 * root.du
        height: 6.5 * root.du
        radius: height / 2
        color: root.on ? Style.accent : Style.fill
        border.color: root.on ? Style.accent : Style.hintText
        border.width: Style.line

        FocusRing {
            anchors.margins: -root.du
            radius: height / 2
            visible: root.activeFocus && Keyboard.navigating
        }

        Rectangle {
            width: 4.7 * root.du
            height: width
            radius: width / 2
            anchors.verticalCenter: parent.verticalCenter
            x: root.on ? parent.width - width - 0.9 * root.du : 0.9 * root.du
            color: root.on ? Style.onAccent : Style.text

            Behavior on x {
                NumberAnimation {
                    duration: Style.ms(120)
                    easing.type: Easing.OutCubic
                }
            }
        }
    }

    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.control.activate()
    }
}
