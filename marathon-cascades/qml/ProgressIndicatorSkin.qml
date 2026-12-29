import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property bool unknown: control.state === 1
    readonly property real span: control.toValue - control.fromValue
    readonly property real position: span ? Math.max(0, Math.min(1, (control.value - control.fromValue) / span)) : 0

    implicitWidth: availableWidth
    implicitHeight: 3 * Style.du
    Accessible.role: Accessible.ProgressBar
    Accessible.name: control.accessibility.name

    Rectangle {
        id: track

        width: parent.width
        height: 0.7 * Style.du
        radius: height / 2
        anchors.verticalCenter: parent.verticalCenter
        color: Style.fill
        clip: true

        Rectangle {
            id: bar

            width: root.unknown ? parent.width / 3 : root.control.state === 4 ? parent.width : root.position * parent.width
            x: root.unknown && Style.reduceMotion ? parent.width / 3 : 0
            height: parent.height
            radius: height / 2
            color: root.control.state === 3 ? Style.error : root.control.state === 2 ? Style.hintText : Style.accent

            SequentialAnimation on x {
                running: root.unknown && root.visible && !Style.reduceMotion
                loops: Animation.Infinite

                NumberAnimation {
                    from: 0
                    to: track.width * 2 / 3
                    duration: 900
                    easing.type: Easing.InOutQuad
                }

                NumberAnimation {
                    from: track.width * 2 / 3
                    to: 0
                    duration: 900
                    easing.type: Easing.InOutQuad
                }
            }
        }
    }
}
