pragma ComponentBehavior: Bound

import QtQuick
import MarathonOS.Shell

Item {
    id: dynamicLayout

    property bool shifted: false
    property bool capsLock: false
    property var layoutData: null
    property bool rtl: dynamicLayout.layoutData ? dynamicLayout.layoutData.rtl : false
    property bool isLoading: dynamicLayout.layoutData === null

    signal keyClicked(string text)
    signal backspaceClicked
    signal enterClicked
    signal shiftClicked
    signal spaceClicked
    signal layoutSwitchClicked(string layout)
    signal dismissClicked
    signal languageSwitchClicked

    implicitHeight: layoutColumn.implicitHeight
    Component.onCompleted: {
        if (LanguageManager.currentLayout)
            dynamicLayout.layoutData = JSON.parse(LanguageManager.currentLayout);
    }
    onLayoutDataChanged: {
        if (dynamicLayout.layoutData)
            Dictionary.setLanguage(dynamicLayout.layoutData.dictionary || dynamicLayout.layoutData.id);
    }

    Column {
        id: layoutColumn

        width: parent.width
        spacing: 0

        Repeater {
            id: rowRepeater

            model: dynamicLayout.layoutData ? dynamicLayout.layoutData.rows : []

            delegate: Column {
                id: rowDelegate

                required property var modelData
                required property int index

                width: layoutColumn.width
                spacing: 0

                Row {
                    id: keyRow

                    property var rowData: rowDelegate.modelData
                    property bool isLastRow: rowDelegate.index === (dynamicLayout.layoutData.rows.length - 1)
                    property int charKeyCount: keyRow.rowData.keys.length
                    property real sideKeyWidth: isLastRow ? Math.floor(keyRow.width * 0.15) : 0
                    property real totalSideWidth: sideKeyWidth * 2
                    property int gapCount: isLastRow ? (charKeyCount + 1) : (charKeyCount - 1)
                    property real totalSpacing: keyRow.spacing * gapCount
                    property real availableForChars: keyRow.width - (isLastRow ? totalSideWidth : 0) - totalSpacing
                    property real keyWidth: availableForChars / charKeyCount

                    width: parent.width
                    spacing: Math.round(1 * Constants.scaleFactor)
                    layoutDirection: dynamicLayout.rtl ? Qt.RightToLeft : Qt.LeftToRight

                    Key {
                        visible: keyRow.isLastRow
                        width: keyRow.sideKeyWidth
                        text: "shift"  // i18n: not user-facing
                        iconName: dynamicLayout.capsLock ? "caret-double-up" : "chevron-up"
                        isSpecial: true
                        highlighted: dynamicLayout.shifted || dynamicLayout.capsLock
                        onClicked: {
                            dynamicLayout.shiftClicked();
                        }
                    }

                    Repeater {
                        model: keyRow.rowData.keys

                        delegate: Key {
                            id: keyDelegate

                            required property var modelData
                            required property int index
                            // The top row of ten holds the digits, as on a hardware keyboard.
                            readonly property string digit: rowDelegate.index === 0 && keyRow.charKeyCount === 10 ? String((keyDelegate.index + 1) % 10) : ""

                            width: keyRow.keyWidth
                            text: keyDelegate.modelData.char
                            displayText: dynamicLayout.shifted || dynamicLayout.capsLock ? keyDelegate.modelData.char.toUpperCase() : keyDelegate.modelData.char
                            alternateText: keyDelegate.digit
                            alternateChars: keyDelegate.digit !== "" ? [keyDelegate.digit].concat(keyDelegate.modelData.alts) : keyDelegate.modelData.alts
                            onClicked: {
                                dynamicLayout.keyClicked(keyDelegate.displayText);
                            }
                            onAlternateSelected: function (character) {
                                dynamicLayout.keyClicked(character);
                            }
                        }
                    }

                    Key {
                        id: backspaceKey

                        visible: keyRow.isLastRow
                        width: keyRow.sideKeyWidth
                        text: "backspace"  // i18n: not user-facing
                        iconName: "delete"
                        autoRepeat: true
                        isSpecial: true
                        onClicked: {
                            dynamicLayout.backspaceClicked();
                        }
                    }
                }

                Rectangle {
                    width: parent.width
                    height: 2
                    color: MColors.keyboardFret
                    visible: rowDelegate.index < (dynamicLayout.layoutData.rows.length - 1)
                }
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(2 * Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Row {
            id: row4

            property real availableWidth: row4.width - row4.spacing * 5

            width: parent.width
            spacing: Math.round(1 * Constants.scaleFactor)
            layoutDirection: dynamicLayout.rtl ? Qt.RightToLeft : Qt.LeftToRight

            Key {
                width: row4.availableWidth * 0.12
                text: "123"
                displayText: "123"
                isSpecial: true
                onClicked: {
                    dynamicLayout.layoutSwitchClicked("symbols");
                }
            }

            Key {
                width: row4.availableWidth * 0.08
                text: "emoji"  // i18n: not user-facing
                iconName: "smiley"
                isSpecial: true
                consumesHold: true
                onClicked: {
                    dynamicLayout.layoutSwitchClicked("emoji");
                }
                onPressAndHold: {
                    dynamicLayout.languageSwitchClicked();
                }
            }

            Key {
                width: row4.availableWidth * 0.5
                text: " "
                //: space bar key label
                displayText: qsTr("space")
                isSpecial: true
                onClicked: {
                    dynamicLayout.spaceClicked();
                }
            }

            Key {
                width: row4.availableWidth * 0.08
                text: "dismiss"  // i18n: not user-facing
                iconName: "chevron-down"
                isSpecial: true
                onClicked: {
                    dynamicLayout.dismissClicked();
                }
            }

            Key {
                width: row4.availableWidth * 0.08
                text: "."
                displayText: "."
                onClicked: {
                    dynamicLayout.keyClicked(".");
                }
            }

            Key {
                width: row4.availableWidth * 0.14
                text: "enter"  // i18n: not user-facing
                iconName: "corner-down-left"
                isSpecial: true
                onClicked: {
                    dynamicLayout.enterClicked();
                }
            }
        }
    }

    Connections {
        function onLayoutLoaded(layout) {
            dynamicLayout.layoutData = JSON.parse(layout);
        }

        target: LanguageManager
    }
}
