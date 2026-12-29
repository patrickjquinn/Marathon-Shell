pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    // A link's row ("scale", "timeout"), scrolled into view once the page is up.
    property string focusRow

    function setBrightness(percent) {
        Display.brightness = Math.max(0, Math.min(100, percent)) / 100;
    }

    function pickNightTime(minutes, chosen) {
        const dialog = pageStack.push(timePicker, {
            hour: Math.floor(minutes / 60),
            minute: minutes % 60
        });
        dialog.accepted.connect(() => chosen(dialog.hour * 60 + dialog.minute));
    }

    Component {
        id: timePicker

        TimePickerDialog {}
    }

    onStatusChanged: {
        const row = focusRow === "scale" ? scaleCombo : focusRow === "timeout" ? timeout : null;
        if (status !== PageStatus.Active || !row)
            return;
        focusRow = "";
        flickable.contentY = Math.max(0, Math.min(row.mapToItem(column, 0, 0).y - Theme.paddingLarge, flickable.contentHeight - flickable.height));
    }

    SilicaFlickable {
        id: flickable

        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        trackpadSelects: true

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Display")
            }

            Slider {
                id: brightness

                objectName: "brightnessSlider"
                width: parent.width
                label: Display.autoBrightnessEnabled ? qsTr("Brightness, automatic") : qsTr("Brightness")
                minimumValue: 0
                maximumValue: 100
                stepSize: 1
                valueText: qsTr("%1%").arg(Math.round(sliderValue))
                onValueChanged: {
                    if (down)
                        page.setBrightness(value);
                }
                onReleased: page.setBrightness(value)

                Binding on value {
                    value: Logic.percent(Display.brightness)
                    when: !brightness.down
                    restoreMode: Binding.RestoreNone
                }
            }
            TextSwitch {
                objectName: "autoBrightnessSwitch"
                visible: Display.lightSensorAvailable
                text: qsTr("Automatic brightness")
                description: qsTr("Follows the light around you and learns from the slider")
                automaticCheck: false
                checked: Display.autoBrightnessEnabled
                onClicked: Display.autoBrightnessEnabled = !checked
            }

            // E-paper (docs/design/EINK_MODE.md): the panel moves in its fast
            // waveform and rests in the one chosen here.
            SectionHeader {
                visible: Display.refreshControls
                text: qsTr("E-paper")
            }
            ComboBox {
                id: restingMode

                readonly property var modes: [
                    {
                        id: "quality",
                        title: qsTr("Quality"),
                        description: qsTr("All greys, for reading and pictures")
                    },
                    {
                        id: "text",
                        title: qsTr("Text"),
                        description: qsTr("Black and white, crisp and quick")
                    }
                ]

                objectName: "restingRefreshCombo"
                visible: Display.refreshControls
                width: parent.width
                label: qsTr("When still")
                description: qsTr("Moving content always draws fast")
                Binding on currentIndex {
                    value: Math.max(0, restingMode.modes.findIndex(m => m.id === Display.restingRefreshMode))
                }
                menu: ContextMenu {
                    Repeater {
                        model: restingMode.modes

                        MenuItem {
                            required property var modelData

                            text: modelData.title + " · " + modelData.description
                            onClicked: Display.restingRefreshMode = modelData.id
                        }
                    }
                }
            }
            TextSwitch {
                objectName: "autoClearSwitch"
                visible: Display.refreshControls
                text: qsTr("Clear ghosting")
                description: qsTr("Flashes the screen clean once it is still after a lot of scrolling")
                automaticCheck: false
                checked: Display.autoClear
                onClicked: Display.autoClear = !checked
            }
            Button {
                objectName: "fullRefreshButton"
                anchors.horizontalCenter: parent.horizontalCenter
                visible: Display.refreshControls
                text: qsTr("Refresh screen")
                onClicked: Display.fullRefresh()
            }

            TextSwitch {
                objectName: "doubleTapSwitch"
                visible: Power.hasTapToWake
                text: qsTr("Double tap to wake")
                description: qsTr("Tap the dark screen twice to light it")
                automaticCheck: false
                checked: Settings.doubleTapToWake
                onClicked: Settings.doubleTapToWake = !checked
            }

            SectionHeader {
                text: qsTr("Night light")
            }
            TextSwitch {
                objectName: "nightLightSwitch"
                text: qsTr("Use Night light")
                description: Display.warmLightAvailable ? qsTr("Warms the front light, which is easier on your eyes and sleep in the evening") : qsTr("Warms the screen's colours, which is easier on your eyes and sleep in the evening")
                automaticCheck: false
                checked: Display.nightLightEnabled
                onClicked: Display.nightLightEnabled = !checked
            }
            Slider {
                id: warmth

                objectName: "nightLightWarmth"
                width: parent.width
                // Off while Night light is, unless a schedule will turn it on.
                enabled: Display.nightLightEnabled || Display.nightLightSchedule !== "off"
                label: enabled ? qsTr("Warmth") : qsTr("Warmth (needs Night light)")
                minimumValue: 0
                maximumValue: 100
                stepSize: 1
                // A warm front light has no colour temperature to show.
                valueText: Display.warmLightAvailable ? qsTr("%1%").arg(Math.round(sliderValue)) : qsTr("%1 K").arg(Logic.nightLightKelvin(sliderValue))
                onValueChanged: {
                    if (down)
                        Display.nightLightTemperature = Logic.nightLightKelvin(value);
                }
                onReleased: Display.nightLightTemperature = Logic.nightLightKelvin(value)

                Binding on value {
                    value: Logic.nightLightWarmth(Display.nightLightTemperature)
                    when: !warmth.down
                    restoreMode: Binding.RestoreNone
                }
            }
            ComboBox {
                objectName: "nightLightSchedule"
                width: parent.width
                label: qsTr("Schedule")
                description: Logic.nightLightSchedules[currentIndex].description
                Binding on currentIndex {
                    value: Math.max(0, Logic.nightLightSchedules.findIndex(s => s.id === Display.nightLightSchedule))
                }
                menu: ContextMenu {
                    Repeater {
                        model: Logic.nightLightSchedules

                        MenuItem {
                            required property var modelData

                            text: modelData.title
                            onClicked: Display.nightLightSchedule = modelData.id
                        }
                    }
                }
            }
            ValueButton {
                objectName: "nightLightFrom"
                visible: Display.nightLightSchedule === "custom"
                label: qsTr("Turns on")
                value: Format.formatDate(Logic.timeOfDay(Display.nightLightFrom), Formatter.TimeValue)
                onClicked: page.pickNightTime(Display.nightLightFrom, minutes => Display.setNightLightTimes(minutes, Display.nightLightTo))
            }
            ValueButton {
                objectName: "nightLightTo"
                visible: Display.nightLightSchedule === "custom"
                label: qsTr("Turns off")
                value: Format.formatDate(Logic.timeOfDay(Display.nightLightTo), Formatter.TimeValue)
                onClicked: page.pickNightTime(Display.nightLightTo, minutes => Display.setNightLightTimes(Display.nightLightFrom, minutes))
            }

            SectionHeader {
                text: qsTr("Nightshade")
            }
            TextSwitch {
                objectName: "nightshadeSwitch"
                text: qsTr("Use Nightshade")
                description: qsTr("On the charger at night, a dim clock on a black screen stays up instead of the screen turning off")
                automaticCheck: false
                checked: Settings.nightshadeEnabled
                onClicked: Settings.nightshadeEnabled = !checked
            }
            ValueButton {
                objectName: "nightshadeFrom"
                visible: Settings.nightshadeEnabled
                label: qsTr("Starts")
                value: Format.formatDate(Logic.timeOfDay(Settings.nightshadeFrom), Formatter.TimeValue)
                onClicked: page.pickNightTime(Settings.nightshadeFrom, minutes => Settings.nightshadeFrom = minutes)
            }
            ValueButton {
                objectName: "nightshadeTo"
                visible: Settings.nightshadeEnabled
                label: qsTr("Ends")
                value: Format.formatDate(Logic.timeOfDay(Settings.nightshadeTo), Formatter.TimeValue)
                onClicked: page.pickNightTime(Settings.nightshadeTo, minutes => Settings.nightshadeTo = minutes)
            }
            ComboBox {
                objectName: "nightshadeTint"
                visible: Settings.nightshadeEnabled
                width: parent.width
                label: qsTr("Colour")
                description: qsTr("Red disturbs sleep and night vision least")
                Binding on currentIndex {
                    value: Math.max(0, Logic.nightshadeTints.findIndex(t => t.id === Settings.nightshadeTint))
                }
                menu: ContextMenu {
                    Repeater {
                        model: Logic.nightshadeTints

                        MenuItem {
                            required property var modelData

                            text: modelData.title
                            onClicked: Settings.nightshadeTint = modelData.id
                        }
                    }
                }
            }
            Repeater {
                model: Settings.nightshadeEnabled ? Logic.nightshadeItems : []

                TextSwitch {
                    required property var modelData

                    objectName: "nightshade-" + modelData.id
                    text: modelData.title
                    automaticCheck: false
                    checked: Settings.nightshadeItems.indexOf(modelData.id) >= 0
                    onClicked: Settings.nightshadeItems = Logic.toggledItems(Settings.nightshadeItems, modelData.id)
                }
            }

            SectionHeader {
                text: qsTr("Screen")
            }
            ComboBox {
                id: timeout

                objectName: "timeoutCombo"
                width: parent.width
                label: qsTr("Turn screen off after")
                Binding on currentIndex {
                    value: Logic.screenTimeouts.findIndex(option => option.ms === Settings.screenTimeout)
                }
                menu: ContextMenu {
                    Repeater {
                        model: Logic.screenTimeouts

                        MenuItem {
                            required property var modelData

                            text: modelData.title
                            onClicked: Settings.screenTimeout = modelData.ms
                        }
                    }
                }
            }
            TextSwitch {
                objectName: "rotationSwitch"
                visible: Display.rotationAvailable
                text: qsTr("Auto-rotate")
                description: qsTr("Turns the screen with the phone. Off keeps it as it is.")
                automaticCheck: false
                checked: !Display.rotationLocked
                onClicked: Display.rotationLocked = checked
            }

            SectionHeader {
                text: qsTr("Interface")
            }
            ComboBox {
                id: scaleCombo

                objectName: "scaleCombo"
                width: parent.width
                label: qsTr("Interface size")
                description: qsTr("Size of text and controls. Open apps change size when you reopen them.")
                Binding on currentIndex {
                    value: Logic.nearestIndex(Logic.scales.map(s => s.factor), Settings.userScaleFactor)
                }
                menu: ContextMenu {
                    Repeater {
                        model: Logic.scales

                        MenuItem {
                            required property var modelData

                            text: modelData.title + " · " + Logic.scaleDescription(modelData, Settings.defaultUserScaleFactor)
                            onClicked: Settings.userScaleFactor = modelData.factor
                        }
                    }
                }
            }
            TextSwitch {
                objectName: "navigationBarSwitch"
                visible: Power.hasNavigationKeys
                text: qsTr("Navigation bar")
                description: checked ? qsTr("The bar at the bottom of the screen: swipe for back, home and the switcher, and the search and keyboard buttons.") : qsTr("Hidden: the back key goes back, the menu key opens the app's menu (hold it for home), the end key opens the switcher, and apps use the whole screen.")
                automaticCheck: false
                checked: Settings.showNavigationBar
                onClicked: Settings.showNavigationBar = !checked
            }
            // E-paper has no motion to reduce.
            TextSwitch {
                objectName: "reduceMotionSwitch"
                visible: !Display.refreshControls
                text: qsTr("Reduce motion")
                description: qsTr("Replaces slides and springs with fades")
                automaticCheck: false
                checked: Settings.reduceMotion
                onClicked: Settings.reduceMotion = !checked
            }
        }

        VerticalScrollDecorator {}
    }
}
