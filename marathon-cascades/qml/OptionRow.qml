import QtQuick
import Marathon.Cascades

// One choice of a drop-down, a radio group or a list dialog.
Item {
    id: root

    property var option
    property bool chosen: option.selected
    property bool several
    readonly property real du: Style.du

    signal picked

    implicitHeight: Math.max(10 * du, texts.implicitHeight + 3 * du)
    enabled: option.enabled
    opacity: enabled ? 1 : 0.4
    activeFocusOnTab: true
    Accessible.role: several ? Accessible.CheckBox : Accessible.RadioButton
    Accessible.name: option.text
    Accessible.checked: chosen
    Accessible.onPressAction: picked()
    Keys.onReturnPressed: picked()
    Keys.onSpacePressed: picked()

    Rectangle {
        anchors.fill: parent
        color: tap.pressed ? Style.pressedFill : "transparent"
    }

    FocusRing {
        anchors.margins: 0
    }

    Rectangle {
        id: mark

        x: 1.5 * root.du
        anchors.verticalCenter: parent.verticalCenter
        width: 5 * root.du
        height: width
        radius: root.several ? 0.5 * root.du : width / 2
        color: "transparent"
        border.width: Style.line * (root.chosen ? 2 : 1)
        border.color: root.chosen ? Style.accent : Style.hintText

        Rectangle {
            anchors.centerIn: parent
            width: 2.6 * root.du
            height: width
            radius: root.several ? 0.3 * root.du : width / 2
            color: Style.accent
            visible: root.chosen
        }
    }

    Picture {
        id: icon

        anchors.left: mark.right
        anchors.leftMargin: 2 * root.du
        anchors.verticalCenter: parent.verticalCenter
        source: root.option.imageSource || ""
        image: root.option.image
        visible: implicitWidth > 0
        width: visible ? 6 * root.du : 0
        height: 6 * root.du
    }

    Column {
        id: texts

        anchors.left: icon.right
        anchors.leftMargin: icon.visible ? 2 * root.du : 0
        anchors.right: parent.right
        anchors.rightMargin: 1.5 * root.du
        anchors.verticalCenter: parent.verticalCenter

        Text {
            width: parent.width
            text: root.option.text
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: root.chosen ? Style.accent : Style.text
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Style.fontWeight
        }

        Text {
            width: parent.width
            text: root.option.description || ""
            visible: text !== ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Style.secondaryText
            font.family: Style.fontFamily
            font.pixelSize: Style.smallText
            font.weight: Style.fontWeight
        }
    }

    TapHandler {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.picked()
    }
}
