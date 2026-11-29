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
    // Every row on one grid of key widths, so keys stand under each other:
    // the longest row of letters fills it, a shorter one is centred, and
    // the letters' row with shift and backspace gives them what is left.
    readonly property int units: {
        const rows = dynamicLayout.layoutData ? dynamicLayout.layoutData.rows : [];
        let most = 10;
        for (let i = 0; i < rows.length; i++)
            most = Math.max(most, rows[i].keys.length + (i === rows.length - 1 ? 3 : 0));
        return most;
    }
    readonly property real gap: Math.round(1 * Constants.scaleFactor)
    readonly property real unit: (width + gap) / units

    function unitsWide(count) {
        return count * dynamicLayout.unit - dynamicLayout.gap;
    }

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
                    // Half the grid's spare units on either side: shift and
                    // backspace on the last row, an inset on the others.
                    readonly property real spare: (dynamicLayout.units - charKeyCount) / 2
                    property real sideKeyWidth: isLastRow ? dynamicLayout.unitsWide(spare) : 0
                    property real keyWidth: dynamicLayout.unitsWide(1)

                    width: parent.width
                    spacing: dynamicLayout.gap
                    leftPadding: isLastRow ? 0 : spare * dynamicLayout.unit
                    rightPadding: leftPadding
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
                    height: Math.round(Constants.scaleFactor)
                    color: MColors.keyboardFret
                    visible: rowDelegate.index < (dynamicLayout.layoutData.rows.length - 1)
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
            spacing: dynamicLayout.gap
            layoutDirection: dynamicLayout.rtl ? Qt.RightToLeft : Qt.LeftToRight

            Key {
                width: dynamicLayout.unitsWide(1.5)
                text: "123"
                displayText: "123"
                isSpecial: true
                onClicked: {
                    dynamicLayout.layoutSwitchClicked("symbols");
                }
            }

            Key {
                width: dynamicLayout.unitsWide(1)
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
                width: dynamicLayout.unitsWide(dynamicLayout.units - 6)
                text: " "
                //: space bar key label
                displayText: qsTr("space")
                isSpecial: true
                onClicked: {
                    dynamicLayout.spaceClicked();
                }
            }

            Key {
                width: dynamicLayout.unitsWide(1)
                text: "dismiss"  // i18n: not user-facing
                iconName: "chevron-down"
                isSpecial: true
                onClicked: {
                    dynamicLayout.dismissClicked();
                }
            }

            Key {
                width: dynamicLayout.unitsWide(1)
                text: "."
                displayText: "."
                onClicked: {
                    dynamicLayout.keyClicked(".");
                }
            }

            Key {
                width: dynamicLayout.unitsWide(1.5)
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
