import QtQuick
import Marathon.Cascades

// An action of the title bar, in words.
Item {
    id: root

    property var action
    property bool filled
    readonly property real du: Style.du

    visible: !!action
    enabled: !!action && action.enabled
    opacity: enabled ? 1 : 0.4
    width: visible ? Math.min(label.implicitWidth + 4 * du, 26 * du) : 0
    height: 8 * du
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: label.text
    Accessible.onPressAction: action.trigger()
    Keys.onReturnPressed: action.trigger()

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: tap.pressed ? Style.pressedFill : root.filled ? Style.accentFill : "transparent"
    }

    FocusRing {
        radius: height / 2
    }

    Text {
        id: label

        anchors.centerIn: parent
        width: Math.min(implicitWidth, parent.width - 2 * root.du)
        text: root.action ? root.action.title : ""
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: root.filled ? Style.accent : Style.text
        font.family: Style.fontFamily
        font.pixelSize: Style.bodyText
        font.weight: Font.Normal
    }

    TapHandler {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.action.trigger()
    }
}
