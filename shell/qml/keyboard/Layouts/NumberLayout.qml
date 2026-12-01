pragma ComponentBehavior: Bound

import "../UI"
import MarathonOS.Shell
import QtQuick

Item {
    id: layout

    signal keyClicked(string text)
    signal backspaceClicked
    signal enterClicked
    signal spaceClicked
    signal layoutSwitchClicked(string layout)
    signal dismissClicked

    // Every row on one grid of 10 key widths, so the rows fill the width on
    // any screen.
    readonly property real gap: Math.round(1 * Constants.scaleFactor)
    readonly property real unit: (width + gap) / 10

    function unitsWide(count) {
        return count * layout.unit - layout.gap;
    }

    implicitHeight: layoutColumn.implicitHeight

    Column {
        id: layoutColumn

        width: parent.width
        spacing: 0

        Row {
            id: row1
            readonly property real keyWidth: layout.unitsWide(1)

            width: parent.width
            spacing: layout.gap

            Repeater {
                model: ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]

                Key {
                    required property string modelData

                    width: row1.keyWidth
                    text: modelData
                    displayText: modelData
                    onClicked: layout.keyClicked(displayText)
                }
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            id: row2
            readonly property real keyWidth: layout.unitsWide(1)

            width: parent.width
            spacing: layout.gap

            Repeater {
                model: ["@", "#", "$", "%", "&", "*", "(", ")", "-", "+"]

                Key {
                    required property string modelData

                    width: row2.keyWidth
                    text: modelData
                    displayText: modelData
                    onClicked: layout.keyClicked(displayText)
                }
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            width: parent.width
            spacing: layout.gap

            Repeater {
                model: ["=", "/", ":", ";", ",", ".", "?", "!"]

                Key {
                    required property string modelData

                    width: layout.unitsWide(1)
                    text: modelData
                    displayText: modelData
                    onClicked: layout.keyClicked(displayText)
                }
            }

            Key {
                width: layout.unitsWide(2)
                iconName: "delete"
                autoRepeat: true
                isSpecial: true
                onClicked: layout.backspaceClicked()
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            width: parent.width
            spacing: layout.gap

            Key {
                width: layout.unitsWide(1.5)
                text: "ABC"  // i18n: not user-facing
                //: Keyboard key that returns to the letter layout; use your script's first letters
                displayText: qsTr("ABC")
                isSpecial: true
                onClicked: layout.layoutSwitchClicked("qwerty")
            }

            Key {
                width: layout.unitsWide(7)
                text: " "
                //: space bar key label
                displayText: qsTr("space")
                onClicked: layout.spaceClicked()
            }

            Key {
                width: layout.unitsWide(1.5)
                iconName: "corner-down-left"
                isSpecial: true
                onClicked: layout.enterClicked()
            }
        }
    }
}
