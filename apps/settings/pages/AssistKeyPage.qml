pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    component ActionCombo: ComboBox {
        id: combo

        required property string current
        signal chosen(string action)

        width: parent.width
        Binding on currentIndex {
            value: Logic.assistKeyActions.findIndex(a => a.id === combo.current)
        }
        menu: ContextMenu {
            Repeater {
                model: Logic.assistKeyActions

                MenuItem {
                    required property var modelData

                    text: modelData.title
                    onClicked: combo.chosen(modelData.id)
                }
            }
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        trackpadSelects: true

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Assistant key")
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                text: qsTr("The key between the volume keys. It works in any app, and on the lock screen after your PIN.")
            }
            ActionCombo {
                objectName: "assistPressCombo"
                label: qsTr("Press")
                current: Settings.assistKeyPress
                onChosen: action => Settings.assistKeyPress = action
            }
            ActionCombo {
                objectName: "assistHoldCombo"
                label: qsTr("Press and hold")
                current: Settings.assistKeyHold
                onChosen: action => Settings.assistKeyHold = action
            }
        }

        VerticalScrollDecorator {}
    }
}
