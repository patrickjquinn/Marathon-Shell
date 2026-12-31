import QtQuick
import Marathon.Cascades

// One place on the action bar: a sign over a word.
Item {
    id: root

    property var action
    property string glyph
    property string title: action ? action.title : ""
    property string name: title
    property bool chosen
    readonly property real du: Style.du
    readonly property color ink: chosen ? Style.accent : Style.text

    signal picked

    enabled: !action || action.enabled
    opacity: enabled ? 1 : 0.4
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: name
    Accessible.onPressAction: picked()
    Keys.onReturnPressed: picked()

    Rectangle {
        anchors.fill: parent
        color: tap.pressed ? Style.pressedFill : "transparent"
    }

    Rectangle {
        width: parent.width
        height: 2 * Style.line
        color: Style.accent
        visible: root.chosen
    }

    FocusRing {
        anchors.margins: 0
    }

    Column {
        anchors.centerIn: parent
        spacing: 0.4 * root.du

        Glyph {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 5 * root.du
            height: width
            name: root.glyph
            color: root.ink
            visible: root.glyph !== ""
        }

        Picture {
            id: icon

            anchors.horizontalCenter: parent.horizontalCenter
            width: 5.5 * root.du
            height: width
            source: root.action ? root.action.imageSource : ""
            image: root.action ? root.action.image : undefined
            tint: root.ink
            visible: implicitWidth > 0
        }

        Text {
            readonly property bool alone: root.glyph === "" && !icon.visible

            anchors.horizontalCenter: parent.horizontalCenter
            width: root.width - root.du
            horizontalAlignment: Text.AlignHCenter
            text: root.title
            textFormat: Text.PlainText
            visible: text !== ""
            wrapMode: alone ? Text.Wrap : Text.NoWrap
            maximumLineCount: alone ? 2 : 1
            elide: Text.ElideRight
            color: root.ink
            font.family: Style.fontFamily
            font.pixelSize: alone ? Style.smallText : 0.82 * Style.smallText
            font.weight: Style.fontWeight
        }
    }

    TapHandler {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.picked()
    }
}
