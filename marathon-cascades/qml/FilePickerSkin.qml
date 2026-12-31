import QtQuick
import Marathon.Cascades

FocusScope {
    id: root

    property var control
    readonly property real du: Style.du
    readonly property bool saves: control.mode === 1 || control.mode === 3
    readonly property bool several: control.mode === 2

    Component.onCompleted: files.forceActiveFocus()

    Rectangle {
        anchors.fill: parent
        color: Style.background
    }

    MouseArea {
        anchors.fill: parent
    }

    Rectangle {
        id: bar

        width: parent.width
        height: 11 * root.du
        color: Style.surface

        BarButton {
            id: cancel

            anchors.left: parent.left
            anchors.leftMargin: root.du
            anchors.verticalCenter: parent.verticalCenter
            action: ({
                    "title": qsTr("Cancel"),
                    "enabled": true,
                    "trigger": () => root.control.dismiss()
                })
        }

        BarButton {
            id: accept

            anchors.right: parent.right
            anchors.rightMargin: root.du
            anchors.verticalCenter: parent.verticalCenter
            filled: true
            visible: root.saves ? root.control.inPlace : root.several && root.control.chosen > 0
            action: ({
                    "title": root.saves ? qsTr("Save") : qsTr("Choose"),
                    "enabled": true,
                    "trigger": () => root.control.accept(name.text)
                })
        }

        Text {
            anchors.left: cancel.right
            anchors.right: accept.left
            anchors.margins: root.du
            anchors.verticalCenter: parent.verticalCenter
            horizontalAlignment: Text.AlignHCenter
            text: root.control.title || (root.saves ? qsTr("Save") : qsTr("Choose a file"))
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Style.text
            font.family: Style.fontFamily
            font.pixelSize: Style.titleText
            font.weight: Style.fontWeight
        }
    }

    Item {
        id: where

        anchors.top: bar.bottom
        width: parent.width
        height: visible ? 9 * root.du : 0
        visible: root.control.inPlace
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Up")

        Glyph {
            x: 2 * root.du
            anchors.verticalCenter: parent.verticalCenter
            width: 4 * root.du
            height: width
            name: "back"
            color: Style.accent
        }

        Text {
            x: 8 * root.du
            width: parent.width - 10 * root.du
            anchors.verticalCenter: parent.verticalCenter
            text: root.control.folder
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            color: Style.accent
            font.family: Style.fontFamily
            font.pixelSize: Style.bodyText
        }

        TapHandler {
            onTapped: root.control.up()
        }
    }

    ListView {
        id: files

        anchors.top: where.bottom
        anchors.bottom: saving.top
        width: parent.width
        clip: true
        model: root.control.entries
        Keys.onReturnPressed: currentItem.open()

        delegate: Item {
            id: row

            required property var modelData

            function open() {
                if (modelData.folder)
                    root.control.enter(modelData.path);
                else if (root.saves)
                    name.text = modelData.name;
                else
                    root.control.pick(modelData.path);
            }

            width: ListView.view.width
            height: 11 * root.du
            Accessible.role: Accessible.ListItem
            Accessible.name: modelData.name
            Accessible.onPressAction: open()

            Rectangle {
                anchors.fill: parent
                color: tap.pressed ? Style.pressedFill : row.modelData.chosen || (Keyboard.navigating && row.ListView.isCurrentItem) ? Style.accentFill : "transparent"
            }

            Glyph {
                x: 2 * root.du
                anchors.verticalCenter: parent.verticalCenter
                width: 6 * root.du
                height: width
                name: row.modelData.folder ? "folder" : "file"
                color: row.modelData.folder ? Style.accent : Style.secondaryText
                visible: !row.modelData.picture
            }

            Picture {
                x: root.du
                anchors.verticalCenter: parent.verticalCenter
                width: 8 * root.du
                height: width
                source: row.modelData.picture ? "file://" + row.modelData.path : ""
            }

            Text {
                x: 11 * root.du
                width: parent.width - x - 2 * root.du
                anchors.verticalCenter: parent.verticalCenter
                text: row.modelData.name
                textFormat: Text.PlainText
                elide: Text.ElideMiddle
                color: Style.text
                font.family: Style.fontFamily
                font.pixelSize: Style.bodyText
                font.weight: Style.fontWeight
            }

            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: Style.line
                color: Style.divider
            }

            TapHandler {
                id: tap

                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: row.open()
            }
        }
    }

    Text {
        anchors.centerIn: files
        visible: files.count === 0
        text: qsTr("No files here")
        color: Style.secondaryText
        font.family: Style.fontFamily
        font.pixelSize: Style.bodyText
    }

    Item {
        id: saving

        anchors.bottom: parent.bottom
        width: parent.width
        height: visible ? 14 * root.du : 0
        visible: root.saves && root.control.inPlace && root.control.defaultSaveFileNames.length < 2

        PromptField {
            id: name

            x: 2 * root.du
            width: parent.width - 4 * root.du
            anchors.verticalCenter: parent.verticalCenter
            field: ({
                    "emptyText": qsTr("File name"),
                    "defaultText": root.control.defaultSaveFileNames[0] || "",
                    "inputMode": 0,
                    "maximumLength": 0
                })
            onAccepted: root.control.accept(text)
        }
    }
}
