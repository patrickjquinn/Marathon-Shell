pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    // Marathon's own apps that may notify, and Android's.
    readonly property var apps: (SettingsController.notificationApps || []).filter(a => a.enabled).concat(AndroidApps.available ? AndroidApps.apps || [] : []).sort((a, b) => a.name.localeCompare(b.name))

    objectName: "notificationLightPage"
    Component.onCompleted: if (AndroidApps.available)
        AndroidApps.refresh()

    SilicaListView {
        id: view

        objectName: "appList"
        anchors.fill: parent
        model: Settings.notificationLight ? page.apps : []
        header: Column {
            width: view.width

            PageHeader {
                title: qsTr("Notification light")
            }
            TextSwitch {
                objectName: "lightSwitch"
                text: qsTr("Notification light")
                description: qsTr("Lights while the screen is off, and stays dark in Do not disturb") + (Settings.coverLit ? "\n" + qsTr("The logo on your cover pulses with it when something is waiting") : "")
                automaticCheck: false
                checked: Settings.notificationLight
                onClicked: Settings.notificationLight = !checked
            }
            SectionHeader {
                text: qsTr("What it means")
            }
            Repeater {
                model: [
                    {
                        "colour": Theme.highlightColor,
                        "name": qsTr("Slow pulse"),
                        "meaning": qsTr("Something is waiting, in the colour of its app, until you unlock the phone")
                    },
                    {
                        "colour": "#ff3b30",
                        "name": qsTr("Red flash"),
                        "meaning": qsTr("The battery is low")
                    },
                    {
                        "colour": "#ffa21a",
                        "name": qsTr("Steady amber"),
                        "meaning": qsTr("Charging")
                    },
                    {
                        "colour": "#34d058",
                        "name": qsTr("Steady green"),
                        "meaning": qsTr("Charged")
                    }
                ]

                Item {
                    id: meaning

                    required property var modelData

                    width: view.width
                    height: words.height + Theme.paddingMedium
                    opacity: Settings.notificationLight ? 1 : Theme.opacityLow

                    Rectangle {
                        id: dot

                        x: Theme.horizontalPageMargin + (Theme.itemSizeExtraSmall / 2 - width) / 2
                        y: name.height / 2 - height / 2
                        width: Theme.paddingLarge
                        height: width
                        radius: width / 2
                        color: meaning.modelData.colour
                    }
                    Column {
                        id: words

                        x: Theme.horizontalPageMargin + Theme.itemSizeExtraSmall / 2 + Theme.paddingMedium
                        width: parent.width - x - Theme.horizontalPageMargin

                        Label {
                            id: name

                            width: parent.width
                            wrapMode: Text.Wrap
                            text: meaning.modelData.name
                        }
                        Label {
                            width: parent.width
                            wrapMode: Text.Wrap
                            font.pixelSize: Theme.fontSizeExtraSmall
                            color: Theme.secondaryColor
                            text: meaning.modelData.meaning
                        }
                    }
                }
            }
            SectionHeader {
                visible: view.count > 0
                text: qsTr("Apps that pulse it")
            }
        }

        delegate: TextSwitch {
            required property var modelData

            objectName: "light-" + modelData.id
            text: modelData.name
            // Android has a Files, a Music and a Notes of its own.
            description: modelData.pkg ? qsTr("Android") : ""
            automaticCheck: false
            checked: Settings.unlitApps.indexOf(modelData.id) < 0
            onClicked: Settings.unlitApps = Logic.setMember(Settings.unlitApps, modelData.id, checked)
        }

        VerticalScrollDecorator {}
    }
}
