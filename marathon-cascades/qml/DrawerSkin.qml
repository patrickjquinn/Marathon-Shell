import QtQuick
import Marathon.Cascades

// Actions from the right, tabs from the left, over a dimmed page.
FocusScope {
    id: root

    property var control
    readonly property real du: Style.du
    property real shown: 0

    Component.onCompleted: {
        shown = 1;
        list.forceActiveFocus();
    }

    Behavior on shown {
        NumberAnimation {
            duration: Style.ms(200)
            easing.type: Easing.OutCubic
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Style.scrim
        opacity: root.shown
    }

    MouseArea {
        anchors.fill: parent
        onClicked: root.control.dismiss()
    }

    Rectangle {
        id: panel

        width: Math.min(parent.width * 0.8, 58 * root.du)
        height: parent.height
        x: root.control.left ? (root.shown - 1) * width : parent.width - root.shown * width
        color: Style.raised
        border.width: Style.pagedScrolling ? 2 * Style.line : 0
        border.color: Style.text

        MouseArea {
            anchors.fill: parent
        }

        Column {
            id: head

            width: parent.width - 4 * root.du
            x: 2 * root.du
            y: 2 * root.du
            visible: root.control.title !== "" || root.control.subtitle !== ""

            Text {
                width: parent.width
                text: root.control.title
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                color: Style.accent
                font.family: Style.fontFamily
                font.pixelSize: Style.titleText
                font.weight: Style.fontWeight
            }

            Text {
                width: parent.width
                visible: text !== ""
                text: root.control.subtitle
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Style.secondaryText
                font.family: Style.fontFamily
                font.pixelSize: Style.smallText
                font.weight: Style.fontWeight
            }
        }

        // Near the thumb: at the foot while it all fits.
        ListView {
            id: list

            readonly property int own: root.control.items.length

            anchors.bottom: parent.bottom
            width: parent.width
            height: Math.min(contentHeight, parent.height - (head.visible ? head.height + 4 * root.du : 0))
            clip: true
            focus: true
            boundsBehavior: Flickable.StopAtBounds
            model: root.control.items.concat(root.control.more)
            currentIndex: Math.max(0, root.control.items.indexOf(root.control.current))
            keyNavigationWraps: true
            Keys.onReturnPressed: currentItem.pick()

            delegate: Item {
                id: row

                required property var modelData
                required property int index

                readonly property bool chosen: root.control.left && modelData === root.control.current

                function pick() {
                    if (modelData.enabled)
                        root.control.pick(modelData);
                }

                width: ListView.view.width
                height: 11 * root.du
                enabled: modelData.enabled
                opacity: enabled ? 1 : 0.4
                Accessible.role: Accessible.MenuItem
                Accessible.name: modelData.title
                Accessible.onPressAction: pick()

                Rectangle {
                    anchors.fill: parent
                    color: tap.pressed ? Style.pressedFill : row.chosen || (Keyboard.navigating && row.ListView.isCurrentItem) ? Style.accentFill : "transparent"
                }

                Rectangle {
                    width: parent.width
                    height: Style.line
                    color: Style.divider
                    visible: row.index === list.own && row.index > 0
                }

                Picture {
                    id: icon

                    x: 2 * root.du
                    width: 6 * root.du
                    height: width
                    anchors.verticalCenter: parent.verticalCenter
                    source: row.modelData.imageSource
                    image: row.modelData.image
                    tint: row.chosen ? Style.accent : Style.text
                }

                Column {
                    x: icon.implicitWidth > 0 ? 10 * root.du : 2 * root.du
                    width: parent.width - x - 2 * root.du - badge.width
                    anchors.verticalCenter: parent.verticalCenter

                    Text {
                        width: parent.width
                        text: row.modelData.title
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: row.chosen ? Style.accent : Style.text
                        font.family: Style.fontFamily
                        font.pixelSize: Style.bodyText
                        font.weight: Style.fontWeight
                    }

                    Text {
                        width: parent.width
                        text: row.modelData.description || ""
                        textFormat: Text.PlainText
                        visible: text !== ""
                        elide: Text.ElideRight
                        color: Style.secondaryText
                        font.family: Style.fontFamily
                        font.pixelSize: Style.smallText
                        font.weight: Style.fontWeight
                    }
                }

                Text {
                    id: badge

                    anchors.right: parent.right
                    anchors.rightMargin: 2 * root.du
                    anchors.verticalCenter: parent.verticalCenter
                    width: text ? implicitWidth : 0
                    text: row.modelData.unreadContentCount > 0 ? row.modelData.unreadContentCount : ""
                    color: Style.accent
                    font.family: Style.fontFamily
                    font.pixelSize: Style.smallText
                }

                TapHandler {
                    id: tap

                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: row.pick()
                }
            }
        }
    }
}
