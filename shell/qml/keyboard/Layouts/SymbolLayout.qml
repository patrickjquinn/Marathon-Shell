pragma ComponentBehavior: Bound

import "../UI"
import MarathonOS.Shell
import QtQuick

Item {
    id: layout

    property bool shifted: false
    readonly property var row1Keys: ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]
    readonly property var row2Keys: ["@", "#", "$", "_", "&", "-", "+", "(", ")", "/"]
    readonly property var row3Keys: ["*", "\"", "'", ":", ";", "!", "?", "~", "`"]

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
                model: layout.row1Keys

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
            readonly property real keyWidth: (width - spacing * 9) / 10

            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)

            Repeater {
                model: layout.row2Keys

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
            id: row3

            property real availableWidth: width - spacing * 10

            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)

            Key {
                width: row3.availableWidth * 0.15
                text: "=\\<"
                displayText: "=\\<"
                isSpecial: true
                onClicked: Logger.info("SymbolLayout", "Shift symbols - not yet implemented")
            }

            Repeater {
                model: layout.row3Keys

                Key {
                    required property string modelData

                    width: row3.availableWidth * 0.075
                    text: modelData
                    displayText: modelData
                    onClicked: layout.keyClicked(displayText)
                }
            }

            Key {
                width: row3.availableWidth * 0.175
                text: "backspace"  // i18n: not user-facing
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
            id: row4

            // The letters' space row: the same keys in the same places.
            readonly property real unit: (width + spacing) / 10

            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)

            Key {
                width: 1.5 * row4.unit - row4.spacing
                text: "ABC"  // i18n: not user-facing
                //: Keyboard key that returns to the letter layout; use your script's first letters
                displayText: qsTr("ABC")
                isSpecial: true
                onClicked: layout.layoutSwitchClicked("qwerty")
            }

            Key {
                width: row4.unit - row4.spacing
                text: ","
                displayText: ","
                onClicked: layout.keyClicked(",")
            }

            Key {
                width: 4 * row4.unit - row4.spacing
                text: " "
                //: space bar key label
                displayText: qsTr("space")
                isSpecial: true
                onClicked: layout.spaceClicked()
            }

            Key {
                width: row4.unit - row4.spacing
                text: "dismiss"  // i18n: not user-facing
                iconName: "chevron-down"
                isSpecial: true
                onClicked: layout.dismissClicked()
            }

            Key {
                width: row4.unit - row4.spacing
                text: "."
                displayText: "."
                onClicked: layout.keyClicked(".")
            }

            Key {
                width: 1.5 * row4.unit - row4.spacing
                text: "enter"  // i18n: not user-facing
                iconName: "corner-down-left"
                isSpecial: true
                onClicked: layout.enterClicked()
            }
        }
    }
}
