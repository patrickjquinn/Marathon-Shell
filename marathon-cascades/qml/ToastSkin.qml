import QtQuick
import Marathon.Cascades

// Words that go by themselves after a while, with a button at most.
Item {
    id: root

    property var control
    readonly property real du: Style.du
    readonly property bool hasButton: control.button.label !== "" && control.button.enabled

    Rectangle {
        id: bubble

        readonly property int place: root.control.position

        width: Math.min(root.width - 6 * root.du, words.implicitWidth + (icon.visible ? 8 * root.du : 0) + (press.visible ? press.width + 2 * root.du : 0) + 5 * root.du)
        height: Math.max(9 * root.du, words.height + 4 * root.du)
        radius: root.du
        x: (root.width - width) / 2
        y: place === 0 ? 14 * root.du : place === 1 ? (root.height - height) / 2 : root.height - height - 17 * root.du
        color: Style.dark ? "#f0f0f0" : "#262628"
        opacity: 0
        Accessible.role: Accessible.AlertMessage
        Accessible.name: root.control.body
        Component.onCompleted: opacity = 1

        Behavior on opacity {
            NumberAnimation {
                duration: Style.ms(180)
            }
        }

        Picture {
            id: icon

            x: 2 * root.du
            width: 6 * root.du
            height: width
            anchors.verticalCenter: parent.verticalCenter
            source: root.control.icon
            visible: implicitWidth > 0
        }

        Text {
            id: words

            x: icon.visible ? 10 * root.du : 2.5 * root.du
            width: parent.width - x - (press.visible ? press.width + 2 * root.du : 2.5 * root.du)
            anchors.verticalCenter: parent.verticalCenter
            text: root.control.body
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 6
            elide: Text.ElideRight
            color: Style.dark ? "#121213" : "#f5f5f5"
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Style.fontWeight
        }

        Text {
            id: press

            visible: root.hasButton
            anchors.right: parent.right
            anchors.rightMargin: 2.5 * root.du
            anchors.verticalCenter: parent.verticalCenter
            text: root.control.button.label
            color: words.color
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Button
            Accessible.name: text

            TapHandler {
                margin: 2 * root.du
                onTapped: root.control.end(6)
            }
        }
    }

    Timer {
        running: true
        interval: 2200 + 40 * root.control.body.length + (root.hasButton ? 2000 : 0)
        onTriggered: root.control.end(2)
    }
}
