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

    implicitHeight: layoutColumn.implicitHeight

    Column {
        id: layoutColumn

        width: parent.width
        spacing: 0

        Row {
            id: row1
            readonly property real keyWidth: (width - spacing * 9) / 10

            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)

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
            height: Math.round(1 * Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            id: row2
            readonly property real keyWidth: (width - spacing * 9) / 10

            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)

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
            height: Math.round(1 * Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)

            Repeater {
                model: ["=", "/", ":", ";", ",", ".", "?", "!"]

                Key {
                    required property string modelData

                    width: Math.round(50 * Constants.scaleFactor)
                    text: modelData
                    displayText: modelData
                    onClicked: layout.keyClicked(displayText)
                }
            }

            Key {
                width: Math.round(80 * Constants.scaleFactor)
                iconName: "delete"
                autoRepeat: true
                isSpecial: true
                onClicked: layout.backspaceClicked()
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(1 * Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)

            Key {
                width: Math.round(80 * Constants.scaleFactor)
                text: "ABC"  // i18n: not user-facing
                //: Keyboard key that returns to the letter layout; use your script's first letters
                displayText: qsTr("ABC")
                isSpecial: true
                onClicked: layout.layoutSwitchClicked("qwerty")
            }

            Key {
                width: Math.round(280 * Constants.scaleFactor)
                text: " "
                //: space bar key label
                displayText: qsTr("space")
                onClicked: layout.spaceClicked()
            }

            Key {
                width: Math.round(80 * Constants.scaleFactor)
                iconName: "corner-down-left"
                isSpecial: true
                onClicked: layout.enterClicked()
            }
        }
    }
}
