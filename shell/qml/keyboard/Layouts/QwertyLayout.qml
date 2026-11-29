pragma ComponentBehavior: Bound

import "../UI"
import MarathonOS.Shell
import QtQuick

Item {
    id: layout

    property bool shifted: false
    property bool capsLock: false
    // The top number row mirrors iOS's "Show number row" option and
    // Android's GBoard default. Tapping a digit emits keyClicked(digit)
    // without flipping the layout to symbols — saves a round trip for
    // PINs / dates / addresses typed inline with letters.
    readonly property var numberRowKeys: ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]
    readonly property var row1Keys: [
        {
            "char": "q",
            "alts": []
        },
        {
            "char": "w",
            "alts": []
        },
        {
            "char": "e",
            "alts": ["è", "é", "ê", "ë", "ē"]
        },
        {
            "char": "r",
            "alts": []
        },
        {
            "char": "t",
            "alts": ["þ"]
        },
        {
            "char": "y",
            "alts": ["ý", "ÿ"]
        },
        {
            "char": "u",
            "alts": ["ù", "ú", "û", "ü", "ū"]
        },
        {
            "char": "i",
            "alts": ["ì", "í", "î", "ï", "ī"]
        },
        {
            "char": "o",
            "alts": ["ò", "ó", "ô", "õ", "ö", "ø", "ō"]
        },
        {
            "char": "p",
            "alts": []
        }
    ]
    readonly property var row2Keys: [
        {
            "char": "a",
            "alts": ["à", "á", "â", "ã", "ä", "å", "æ", "ā"]
        },
        {
            "char": "s",
            "alts": ["ś", "š", "ş", "ß"]
        },
        {
            "char": "d",
            "alts": ["ð"]
        },
        {
            "char": "f",
            "alts": []
        },
        {
            "char": "g",
            "alts": []
        },
        {
            "char": "h",
            "alts": []
        },
        {
            "char": "j",
            "alts": []
        },
        {
            "char": "k",
            "alts": []
        },
        {
            "char": "l",
            "alts": ["ł"]
        }
    ]
    readonly property var row3Keys: [
        {
            "char": "z",
            "alts": ["ź", "ż", "ž"]
        },
        {
            "char": "x",
            "alts": []
        },
        {
            "char": "c",
            "alts": ["ç", "ć", "č"]
        },
        {
            "char": "v",
            "alts": []
        },
        {
            "char": "b",
            "alts": []
        },
        {
            "char": "n",
            "alts": ["ñ", "ń"]
        },
        {
            "char": "m",
            "alts": []
        }
    ]

    signal keyClicked(string text)
    signal backspaceClicked
    signal enterClicked
    signal shiftClicked
    signal spaceClicked
    signal layoutSwitchClicked(string layout)
    signal dismissClicked
    signal languageSwitchClicked

    // Every row on one grid of ten key widths, so keys stand under each
    // other: the nine of the middle row centred, shift and backspace one
    // and a half each.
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
                model: layout.numberRowKeys

                Key {
                    required property var modelData

                    width: numberRow.keyWidth
                    text: modelData
                    displayText: modelData
                    onClicked: {
                        layout.keyClicked(modelData);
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
                model: layout.row1Keys

                Key {
                    required property var modelData

                    width: row1.keyWidth
                    text: modelData.char
                    displayText: layout.shifted || layout.capsLock ? modelData.char.toUpperCase() : modelData.char
                    alternateChars: modelData.alts
                    onClicked: {
                        layout.keyClicked(displayText);
                    }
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
            id: row2
            readonly property real keyWidth: layout.unitsWide(1)

            width: parent.width
            spacing: layout.gap
            leftPadding: layout.unit / 2
            rightPadding: leftPadding

            Repeater {
                model: layout.row2Keys

                Key {
                    required property var modelData

                    width: row2.keyWidth
                    text: modelData.char
                    displayText: layout.shifted || layout.capsLock ? modelData.char.toUpperCase() : modelData.char
                    alternateChars: modelData.alts
                    onClicked: {
                        layout.keyClicked(displayText);
                    }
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
            id: row3

            width: parent.width
            spacing: layout.gap

            Key {
                width: layout.unitsWide(1.5)
                text: "shift"  // i18n: not user-facing
                iconName: layout.capsLock ? "caret-double-up" : "chevron-up"
                isSpecial: true
                highlighted: layout.shifted || layout.capsLock
                onClicked: {
                    layout.shiftClicked();
                }
            }

            Repeater {
                model: layout.row3Keys

                Key {
                    required property var modelData

                    width: layout.unitsWide(1)
                    text: modelData.char
                    displayText: layout.shifted || layout.capsLock ? modelData.char.toUpperCase() : modelData.char
                    alternateChars: modelData.alts
                    onClicked: {
                        layout.keyClicked(displayText);
                    }
                    onAlternateSelected: function (character) {
                        layout.keyClicked(character);
                    }
                }
            }

            Key {
                id: backspaceKey

                width: layout.unitsWide(1.5)
                text: "backspace"  // i18n: not user-facing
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
                text: "?123"
                displayText: "?123"
                isSpecial: true
                onClicked: {
                    layout.layoutSwitchClicked("symbols");
                }
            }

            Key {
                width: layout.unitsWide(1)
                text: "emoji"  // i18n: not user-facing
                iconName: "smiley"
                isSpecial: true
                consumesHold: true
                onClicked: {
                    layout.layoutSwitchClicked("emoji");
                }
                onPressAndHold: {
                    layout.languageSwitchClicked();
                }
            }

            Key {
                width: layout.unitsWide(4)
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
                text: "dismiss"  // i18n: not user-facing
                iconName: "chevron-down"
                isSpecial: true
                onClicked: {
                    layout.dismissClicked();
                }
            }

            Key {
                width: layout.unitsWide(1)
                text: "."
                displayText: "."
                onClicked: {
                    layout.keyClicked(".");
                }
            }

            Key {
                width: layout.unitsWide(1.5)
                text: "enter"  // i18n: not user-facing
                iconName: "corner-down-left"
                isSpecial: true
                onClicked: {
                    layout.enterClicked();
                }
            }
        }
    }
}
