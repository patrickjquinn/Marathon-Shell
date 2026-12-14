pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        trackpadSelects: true

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Trackpad")
            }
            Repeater {
                model: Logic.trackpadModes

                TextSwitch {
                    required property var modelData

                    objectName: "trackpadMode-" + modelData.id
                    automaticCheck: false
                    checked: Settings.trackpadMode === modelData.id
                    text: modelData.title
                    description: modelData.description
                    onClicked: Settings.trackpadMode = modelData.id
                }
            }
            SectionHeader {
                visible: naturalScroll.visible
                text: qsTr("Scrolling")
            }
            Slider {
                objectName: "trackpadSpeed"
                width: parent.width
                visible: Settings.trackpadMode === "gesture"
                label: qsTr("Speed")
                minimumValue: 1
                maximumValue: 5
                stepSize: 1
                value: Settings.trackpadSpeed
                valueText: value <= 2 ? qsTr("Slower") : value >= 4 ? qsTr("Faster") : qsTr("Normal")
                // Five steps: each one takes effect as the slider reaches it.
                onValueChanged: if (value !== Settings.trackpadSpeed)
                    Settings.trackpadSpeed = value
            }
            TextSwitch {
                id: naturalScroll

                objectName: "trackpadNaturalScroll"
                visible: Settings.trackpadMode === "gesture"
                automaticCheck: false
                checked: Settings.trackpadNaturalScroll
                text: qsTr("Natural scrolling")
                description: checked ? qsTr("The page moves with your finger, as on the screen.") : qsTr("The page moves the other way, as on a BlackBerry: swipe down to go down.")
                onClicked: Settings.trackpadNaturalScroll = !Settings.trackpadNaturalScroll
            }
            TextSwitch {
                objectName: "trackpadAndroidArrows"
                visible: Settings.trackpadMode === "gesture"
                automaticCheck: false
                checked: Settings.trackpadAndroidArrows
                text: qsTr("Arrow keys in Android apps")
                description: qsTr("Swipes move from item to item and a click opens it, as a remote does. Off, swipes scroll")
                onClicked: Settings.trackpadAndroidArrows = !Settings.trackpadAndroidArrows
            }
        }

        VerticalScrollDecorator {}
    }
}
