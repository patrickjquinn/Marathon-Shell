import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0

Page {
    id: page

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Pilot")
            }
            TextSwitch {
                objectName: "pilotSwitch"
                text: qsTr("Pilot")
                description: checked ? qsTr("Ask about anything on your phone, by holding the bar or the assistant key") : qsTr("Off")
                automaticCheck: false
                checked: Settings.pilotEnabled
                onClicked: Settings.pilotEnabled = !checked
            }
        }
    }
}
