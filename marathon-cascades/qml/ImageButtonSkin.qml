import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property bool hasPressed: String(control.pressedImageSource) !== "" || !!control.pressedImage

    implicitWidth: Math.max(normal.implicitWidth, 1)
    implicitHeight: Math.max(normal.implicitHeight, 1)
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: control.accessibility.name || control.text
    Accessible.onPressAction: control.activate()

    Picture {
        id: normal

        anchors.fill: parent
        source: root.control.defaultImageSource
        image: root.control.defaultImage
        visible: !pressed.visible && !disabled.visible
        opacity: !root.enabled ? 0.4 : tap.pressed ? 0.6 : 1
    }

    Picture {
        id: pressed

        anchors.fill: parent
        source: root.control.pressedImageSource
        image: root.control.pressedImage
        visible: root.enabled && tap.pressed && root.hasPressed
    }

    Picture {
        id: disabled

        anchors.fill: parent
        source: root.control.disabledImageSource
        image: root.control.disabledImage
        visible: !root.enabled && implicitWidth > 0
    }

    FocusRing {}

    TapHandler {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.control.activate()
    }
}
