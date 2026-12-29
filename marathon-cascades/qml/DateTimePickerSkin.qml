import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property var parts: [["day", "month", "year"], ["hour", "minute"], ["day", "month", "year", "hour", "minute"], ["hour", "minute"]][control.mode]

    function shown(part) {
        const locale = Qt.locale();
        const value = control.value;
        switch (part) {
        case "day":
            return locale.toString(value, "dd");
        case "month":
            return locale.toString(value, "MMM");
        case "year":
            return locale.toString(value, "yyyy");
        case "hour":
            return locale.toString(value, "HH");
        default:
            return locale.toString(value, "mm");
        }
    }

    function whole() {
        const locale = Qt.locale();
        switch (control.mode) {
        case 0:
            return control.value.toLocaleDateString(locale, Locale.ShortFormat);
        case 2:
            return control.value.toLocaleString(locale, Locale.ShortFormat);
        default:
            return control.value.toLocaleTimeString(locale, Locale.ShortFormat);
        }
    }

    implicitWidth: availableWidth
    implicitHeight: 11 * du + (control.expanded ? 24 * du : 0)
    opacity: enabled ? 1 : 0.4

    Rectangle {
        anchors.fill: parent
        radius: root.du
        color: Style.fill
    }

    Item {
        id: head

        width: parent.width
        height: 11 * root.du
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: root.control.title
        Accessible.description: value.text
        Accessible.onPressAction: root.control.activate()

        Rectangle {
            anchors.fill: parent
            radius: root.du
            color: tap.pressed ? Style.pressedFill : "transparent"
        }

        FocusRing {
            radius: root.du
        }

        Text {
            x: 2 * root.du
            width: parent.width - value.width - 12 * root.du
            anchors.verticalCenter: parent.verticalCenter
            text: root.control.title
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Style.text
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Style.fontWeight
        }

        Text {
            id: value

            anchors.right: arrow.left
            anchors.rightMargin: root.du
            anchors.verticalCenter: parent.verticalCenter
            text: root.whole()
            color: Style.accent
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Style.fontWeight
        }

        Glyph {
            id: arrow

            anchors.right: parent.right
            anchors.rightMargin: 2 * root.du
            anchors.verticalCenter: parent.verticalCenter
            width: 4 * root.du
            height: width
            name: root.control.expanded ? "up" : "down"
            color: Style.secondaryText
        }

        TapHandler {
            id: tap

            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: root.control.activate()
        }
    }

    Row {
        y: head.height
        width: parent.width
        height: 24 * root.du
        visible: root.control.expanded

        Repeater {
            model: root.control.expanded ? root.parts : []

            Item {
                id: wheel

                required property string modelData

                width: root.width / root.parts.length
                height: parent.height
                activeFocusOnTab: true
                Accessible.role: Accessible.SpinBox
                Accessible.name: number.text
                Accessible.onIncreaseAction: root.control.step(modelData, 1)
                Accessible.onDecreaseAction: root.control.step(modelData, -1)
                Keys.onUpPressed: root.control.step(modelData, 1)
                Keys.onDownPressed: root.control.step(modelData, -1)

                FocusRing {
                    anchors.margins: root.du
                    radius: root.du
                }

                Text {
                    id: number

                    anchors.centerIn: parent
                    text: root.shown(wheel.modelData)
                    color: Style.text
                    font.family: Style.fontFamily
                    font.pixelSize: Style.titleText
                    font.weight: Style.fontWeight
                }

                Repeater {
                    model: 2

                    Item {
                        id: arrowArea

                        required property int index

                        function step() {
                            root.control.step(wheel.modelData, index ? -1 : 1);
                        }

                        width: wheel.width
                        height: 9 * root.du
                        y: index ? wheel.height - height : 0

                        Glyph {
                            anchors.centerIn: parent
                            width: 4.5 * root.du
                            height: width
                            name: arrowArea.index ? "down" : "up"
                            color: press.pressed ? Style.accent : Style.secondaryText
                        }

                        MouseArea {
                            id: press

                            anchors.fill: parent
                            onClicked: arrowArea.step()
                            onPressAndHold: repeat.start()
                            onReleased: repeat.stop()
                            onCanceled: repeat.stop()
                        }

                        Timer {
                            id: repeat

                            interval: 120
                            repeat: true
                            onTriggered: arrowArea.step()
                        }
                    }
                }
            }
        }
    }
}
