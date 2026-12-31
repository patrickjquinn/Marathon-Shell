import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property bool primary: control.appearance === 2
    readonly property bool plain: control.appearance === 1
    readonly property color paint: control.color ? String(control.color) : "transparent"
    readonly property bool painted: paint.a > 0
    readonly property color ink: painted ? (paint.hslLightness > 0.6 ? "black" : "white") : primary ? Style.onAccent : Style.text

    implicitWidth: Math.ceil(Math.max(label.implicitWidth + (icon.visible ? 5 * du : 0) + content.spacing + 5 * du, 12 * du))
    implicitHeight: 10 * du
    opacity: enabled ? 1 : 0.4
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: control.accessibility.name || control.text
    Accessible.onPressAction: control.activate()

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: tap.pressed ? Style.pressedFill : root.painted ? root.paint : root.primary ? Style.accent : root.plain ? "transparent" : Style.fill
    }

    FocusRing {
        radius: height / 2
    }

    Row {
        id: content

        anchors.centerIn: parent
        spacing: icon.visible && label.text ? 1.5 * root.du : 0

        Picture {
            id: icon

            source: root.control.imageSource
            image: root.control.image
            visible: implicitWidth > 0
            width: 5 * root.du
            height: width
            tint: root.ink
            anchors.verticalCenter: parent.verticalCenter
        }

        Text {
            id: label

            width: Math.min(implicitWidth, Math.max(0, Math.ceil(root.availableWidth - 5 * root.du - (icon.visible ? 5 * root.du : 0) - content.spacing)))
            text: root.control.text
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: root.ink
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Font.Normal
            anchors.verticalCenter: parent.verticalCenter
        }
    }

    TapHandler {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.control.activate()
    }
}
