import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property real span: control.toValue - control.fromValue
    readonly property real position: span ? Math.max(0, Math.min(1, (control.immediateValue - control.fromValue) / span)) : 0

    function put(x) {
        const at = Math.max(0, Math.min(1, (x - knob.width / 2) / (width - knob.width)));
        control.setImmediateValue(control.fromValue + at * span);
    }

    function nudge(by) {
        control.setImmediateValue(control.immediateValue + by * span / 20);
        control.value = control.immediateValue;
    }

    implicitWidth: availableWidth
    implicitHeight: 9 * du
    opacity: enabled ? 1 : 0.4
    activeFocusOnTab: true
    Accessible.role: Accessible.Slider
    Accessible.name: control.accessibility.name
    Accessible.onIncreaseAction: nudge(1)
    Accessible.onDecreaseAction: nudge(-1)
    Keys.onLeftPressed: nudge(-1)
    Keys.onRightPressed: nudge(1)

    Rectangle {
        x: knob.width / 2
        width: parent.width - knob.width
        height: 0.7 * root.du
        radius: height / 2
        anchors.verticalCenter: parent.verticalCenter
        color: Style.fill

        Rectangle {
            width: root.position * parent.width
            height: parent.height
            radius: height / 2
            color: Style.accent
        }
    }

    Rectangle {
        id: knob

        x: root.position * (parent.width - width)
        anchors.verticalCenter: parent.verticalCenter
        width: 5 * root.du
        height: width
        radius: width / 2
        color: Style.accent

        FocusRing {
            anchors.margins: -root.du
            radius: height / 2
            visible: root.activeFocus && Keyboard.navigating
        }
    }

    MouseArea {
        anchors.fill: parent
        preventStealing: true
        onPressed: mouse => root.put(mouse.x)
        onPositionChanged: mouse => root.put(mouse.x)
        onReleased: root.control.value = root.control.immediateValue
        onCanceled: root.control.value = root.control.immediateValue
    }
}
