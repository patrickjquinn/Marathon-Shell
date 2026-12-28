pragma ComponentBehavior: Bound

import "../UI"
import MarathonOS.Shell
import QtQuick

Item {
    id: layout

    property bool shifted: false
    property bool capsLock: false

    signal keyClicked(string text)
    signal backspaceClicked
    signal enterClicked
    signal shiftClicked
    signal spaceClicked
    signal layoutSwitchClicked(string layout)
    signal dismissClicked

    // Every row on one grid of ten key widths, so keys stand under each
    // other, as on the letters' keyboard.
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
            id: numberRow

            readonly property real keyWidth: layout.unitsWide(1)

            width: parent.width
            spacing: layout.gap

            Repeater {
                model: [
                    { "char": "1", "alts": ["!"] },
                    { "char": "2", "alts": ["@"] },
                    { "char": "3", "alts": ["#"] },
                    { "char": "4", "alts": ["$"] },
                    { "char": "5", "alts": ["%"] },
                    { "char": "6", "alts": ["^"] },
                    { "char": "7", "alts": ["&"] },
                    { "char": "8", "alts": ["*"] },
                    { "char": "9", "alts": ["("] },
                    { "char": "0", "alts": [")"] }
                ]

                Key {
                    required property var modelData

                    width: numberRow.keyWidth
                    text: modelData.char
                    displayText: modelData.char
                    alternateText: modelData.alts.length > 0 ? modelData.alts[0] : ""
                    alternateChars: modelData.alts
                    onClicked: layout.keyClicked(modelData.char)
                    onAlternateSelected: function (character) {
                        layout.keyClicked(character);
                    }
                }
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            id: row1
            readonly property real keyWidth: layout.unitsWide(1)

            width: parent.width
            spacing: layout.gap

            Repeater {
                model: ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"]

                Key {
                    required property string modelData

                    width: row1.keyWidth
                    text: modelData
                    displayText: layout.shifted || layout.capsLock ? modelData.toUpperCase() : modelData
                    onClicked: {
                        layout.keyClicked(displayText);
                    }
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
                model: ["a", "s", "d", "f", "g", "h", "j", "k", "l", "@"]

                Key {
                    required property string modelData

                    width: row2.keyWidth
                    text: modelData
                    displayText: modelData !== "@" && (layout.shifted || layout.capsLock) ? modelData.toUpperCase() : modelData
                    isSpecial: modelData === "@"
                    onClicked: {
                        layout.keyClicked(displayText);
                    }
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
            readonly property real unitWidth: layout.unitsWide(1)
            readonly property real sideKeyWidth: layout.unitsWide(1.5)

            width: parent.width
            spacing: layout.gap

            Key {
                width: row3.sideKeyWidth
                iconName: layout.capsLock ? "caret-double-up" : "chevron-up"
                isSpecial: true
                highlighted: layout.shifted || layout.capsLock
                onClicked: {
                    layout.shiftClicked();
                }
            }

            Repeater {
                model: ["z", "x", "c", "v", "b", "n", "m"]

                Key {
                    required property string modelData

                    width: row3.unitWidth
                    text: modelData
                    displayText: layout.shifted || layout.capsLock ? modelData.toUpperCase() : modelData
                    onClicked: {
                        layout.keyClicked(displayText);
                    }
                }
            }

            Key {
                width: row3.sideKeyWidth
                iconName: "delete"
                autoRepeat: true
                isSpecial: true
                onClicked: {
                    layout.backspaceClicked();
                }
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            id: row4
            width: parent.width
            spacing: layout.gap

            Key {
                width: layout.unitsWide(1.5)
                text: "123"
                displayText: "123"
                isSpecial: true
                onClicked: {
                    layout.layoutSwitchClicked("symbols");
                }
            }

            Key {
                width: layout.unitsWide(1)
                text: "."
                displayText: "."
            }

            Key {
                width: layout.unitsWide(1)
                text: "_"
                displayText: "_"
            }

            Key {
                width: layout.unitsWide(1)
                text: "-"
                displayText: "-"
            }

            Key {
                width: layout.unitsWide(2)
                text: " "
                //: space bar key label
                displayText: qsTr("space")
                isSpecial: true
                onClicked: {
                    layout.spaceClicked();
                }
            }

            Key {
                width: layout.unitsWide(1)
                text: ".com"  // i18n: literal
                displayText: ".com"
                isSpecial: true
                onClicked: {
                    layout.keyClicked(".com");
                }
            }

            Key {
                width: layout.unitsWide(1)
                text: ".net"  // i18n: literal
                displayText: ".net"
                isSpecial: true
                onClicked: {
                    layout.keyClicked(".net");
                }
            }

            Key {
                width: layout.unitsWide(1.5)
                iconName: "corner-down-left"
                isSpecial: true
                onClicked: {
                    layout.enterClicked();
                }
            }
        }
    }
}
