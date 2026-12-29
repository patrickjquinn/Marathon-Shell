import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth

    implicitWidth: 8 * Style.du
    implicitHeight: 8 * Style.du
    visible: control.running
    Accessible.role: Accessible.Animation
    Accessible.name: control.accessibility.name

    Item {
        id: ring

        width: Math.min(root.width, root.height)
        height: width
        anchors.centerIn: parent

        Repeater {
            model: 8

            Rectangle {
                required property int index

                width: ring.width / 7
                height: width
                radius: width / 2
                color: Style.accent
                opacity: 0.2 + 0.1 * index
                x: ring.width / 2 - width / 2 + Math.sin(index * Math.PI / 4) * (ring.width / 2 - width / 2)
                y: ring.height / 2 - height / 2 - Math.cos(index * Math.PI / 4) * (ring.height / 2 - height / 2)
            }
        }

        RotationAnimator on rotation {
            running: root.control.running && root.visible && !Style.reduceMotion
            from: 0
            to: 360
            duration: 1100
            loops: Animation.Infinite
        }
    }
}
