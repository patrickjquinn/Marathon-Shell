pragma ComponentBehavior: Bound

import QtQuick
import MarathonOS.Shell
import "../../core/KeyBanks.js" as KeyBanks

Item {
    id: dynamicLayout

    property bool shifted: false
    property bool capsLock: false
    property var layoutData: null
    property bool rtl: dynamicLayout.layoutData ? dynamicLayout.layoutData.rtl : false
    property bool isLoading: dynamicLayout.layoutData === null
    // Two thumb groups on a wide screen, unless the user joined them.
    property bool joined: false
    readonly property var banks: KeyBanks.banks(dynamicLayout.width, Constants.scaleFactor, dynamicLayout.joined)
    // Only the grid shown, joined or split, has keys.
    readonly property bool split: dynamicLayout.banks.split
    readonly property var rows: dynamicLayout.layoutData ? dynamicLayout.layoutData.rows : []
    // Always-visible number row above the letters (long press a digit for its
    // symbol), as Gboard's number row: digits typed inline with letters
    // need no switch to the symbol page.
    readonly property var numberRowKeys: [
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
    signal languageSwitchClicked
    signal cursorStep(int direction)

    component LetterKey: Key {
        id: letterKey

        required property var modelData
        property string digit: ""

        text: letterKey.modelData.char
        displayText: dynamicLayout.shifted || dynamicLayout.capsLock ? letterKey.modelData.char.toUpperCase() : letterKey.modelData.char
        alternateText: letterKey.digit
        alternateChars: letterKey.digit !== "" ? [letterKey.digit].concat(letterKey.modelData.alts) : letterKey.modelData.alts
        onClicked: {
            dynamicLayout.keyClicked(letterKey.displayText);
        }
        onAlternateSelected: function (character) {
            dynamicLayout.keyClicked(character);
        }
    }

    component ShiftKey: Key {
        text: "shift"  // i18n: not user-facing
        iconName: dynamicLayout.capsLock ? "caret-double-up" : "chevron-up"
        isSpecial: true
        highlighted: dynamicLayout.shifted || dynamicLayout.capsLock
        onClicked: {
            dynamicLayout.shiftClicked();
        }
    }

    component BackspaceKey: Key {
        text: "backspace"  // i18n: not user-facing
        iconName: "delete"
        autoRepeat: true
        isSpecial: true
        onClicked: {
            dynamicLayout.backspaceClicked();
        }
    }

    component SpaceKey: Key {
        text: " "
        //: space bar key label
        displayText: qsTr("space")
        isSpecial: true
        onClicked: {
            dynamicLayout.spaceClicked();
        }
    }

    component SplitKey: Key {
        text: "split"  // i18n: not user-facing
        iconName: dynamicLayout.joined ? "arrows-out-line-horizontal" : "arrows-in-line-horizontal"
        isSpecial: true
        onClicked: {
            dynamicLayout.joined = !dynamicLayout.joined;
        }
    }

    component Fret: Rectangle {
        height: Math.round(Constants.scaleFactor)
        color: MColors.keyboardFret
    }

    // One thumb group: its half of every row on a grid of its own, then
    // its end of the space row.
    component Bank: Column {
        id: bank

        required property bool trailing
        readonly property real units: {
            let most = 6;
            for (let i = 0; i < dynamicLayout.rows.length; i++)
                most = Math.max(most, KeyBanks.half(dynamicLayout.rows[i].keys, bank.trailing).length + (i === dynamicLayout.rows.length - 1 ? 1.5 : 0));
            return most;
        }
        readonly property real unit: (width + dynamicLayout.gap) / units

        function unitsWide(count) {
            return count * bank.unit - dynamicLayout.gap;
        }

        width: bank.trailing ? dynamicLayout.banks.second : dynamicLayout.banks.first
        x: bank.trailing !== dynamicLayout.rtl ? dynamicLayout.width - width : 0
        spacing: 0

        Row {
            id: bankNumberRow

            readonly property var keys: KeyBanks.half(dynamicLayout.numberRowKeys, bank.trailing)
            readonly property real keyWidth: bank.unitsWide(1)

            width: bank.width
            spacing: dynamicLayout.gap
            layoutDirection: dynamicLayout.rtl ? Qt.RightToLeft : Qt.LeftToRight

            Repeater {
                model: bankNumberRow.keys

                Key {
                    required property var modelData

                    width: bankNumberRow.keyWidth
                    text: modelData.char
                    displayText: modelData.char
                    alternateText: modelData.alts.length > 0 ? modelData.alts[0] : ""
                    alternateChars: modelData.alts
                    onClicked: dynamicLayout.keyClicked(modelData.char)
                    onAlternateSelected: function (character) {
                        dynamicLayout.keyClicked(character);
                    }
                }
            }
        }

        Rectangle {
            width: bank.width
            height: Math.round(Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Repeater {
            model: dynamicLayout.split ? dynamicLayout.rows : []

            delegate: Column {
                id: bankRow

                required property var modelData
                required property int index
                readonly property bool isLastRow: bankRow.index === dynamicLayout.rows.length - 1
                readonly property var keys: KeyBanks.half(bankRow.modelData.keys, bank.trailing)
                readonly property real spare: bank.units - bankRow.keys.length - (bankRow.isLastRow ? 1.5 : 0)

                width: bank.width
                spacing: 0

                Row {
                    width: parent.width
                    spacing: dynamicLayout.gap
                    // Each group's letters sit toward the gap between them.
                    leftPadding: bank.x > 0 ? 0 : bankRow.spare * bank.unit
                    rightPadding: bank.x > 0 ? bankRow.spare * bank.unit : 0
                    layoutDirection: dynamicLayout.rtl ? Qt.RightToLeft : Qt.LeftToRight

                    ShiftKey {
                        visible: bankRow.isLastRow && !bank.trailing
                        width: bank.unitsWide(1.5)
                    }

                    Repeater {
                        model: bankRow.keys

                        delegate: LetterKey {
                            required property int index
                            readonly property int column: bank.trailing ? bankRow.modelData.keys.length - bankRow.keys.length + index : index

                            width: bank.unitsWide(1)
                            digit: bankRow.index === 0 && bankRow.modelData.keys.length === 10 ? String((column + 1) % 10) : ""
                        }
                    }

                    BackspaceKey {
                        visible: bankRow.isLastRow && bank.trailing
                        width: bank.unitsWide(1.5)
                    }
                }

                Fret {
                    width: parent.width
                }
            }
        }

        Row {
            width: parent.width
            spacing: dynamicLayout.gap
            layoutDirection: dynamicLayout.rtl ? Qt.RightToLeft : Qt.LeftToRight

            Key {
                visible: !bank.trailing
                width: bank.unitsWide(1.5)
                text: "123"
                displayText: "123"
                isSpecial: true
                onClicked: {
                    dynamicLayout.layoutSwitchClicked("symbols");
                }
            }

            Key {
                visible: !bank.trailing
                width: bank.unitsWide(1)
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

            SplitKey {
                visible: !bank.trailing
                width: bank.unitsWide(1)
            }

            SpaceKey {
                width: bank.unitsWide(bank.units - 3.5 - (bank.trailing ? 1 : 0))
            }

            Key {
                visible: bank.trailing
                width: bank.unitsWide(1)
                text: "left"  // i18n: not user-facing
                iconName: dynamicLayout.rtl ? "caret-right" : "caret-left"
                isSpecial: true
                onClicked: {
                    dynamicLayout.cursorStep(-1);
                }
            }

            Key {
                visible: bank.trailing
                width: bank.unitsWide(1)
                text: "right"  // i18n: not user-facing
                iconName: dynamicLayout.rtl ? "caret-left" : "caret-right"
                isSpecial: true
                onClicked: {
                    dynamicLayout.cursorStep(1);
                }
            }

            Key {
                visible: bank.trailing
                width: bank.unitsWide(1.5)
                text: "enter"  // i18n: not user-facing
                iconName: "corner-down-left"
                isSpecial: true
                onClicked: {
                    dynamicLayout.enterClicked();
                }
            }
        }
    }

    implicitHeight: dynamicLayout.banks.split ? leadingBank.implicitHeight : layoutColumn.implicitHeight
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

        visible: !dynamicLayout.banks.split
        width: parent.width
        spacing: 0

        Row {
            id: numberRow

            readonly property real keyWidth: dynamicLayout.unitsWide(1)

            width: parent.width
            spacing: dynamicLayout.gap
            layoutDirection: dynamicLayout.rtl ? Qt.RightToLeft : Qt.LeftToRight

            Repeater {
                model: dynamicLayout.numberRowKeys

                Key {
                    required property var modelData

                    width: numberRow.keyWidth
                    text: modelData.char
                    displayText: modelData.char
                    alternateText: modelData.alts.length > 0 ? modelData.alts[0] : ""
                    alternateChars: modelData.alts
                    onClicked: dynamicLayout.keyClicked(modelData.char)
                    onAlternateSelected: function (character) {
                        dynamicLayout.keyClicked(character);
                    }
                }
            }
        }

        Rectangle {
            width: parent.width
            height: Math.round(Constants.scaleFactor)
            color: MColors.keyboardFret
        }

        Repeater {
            id: rowRepeater

            model: dynamicLayout.split ? [] : dynamicLayout.rows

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

                    ShiftKey {
                        visible: keyRow.isLastRow
                        width: keyRow.sideKeyWidth
                    }

                    Repeater {
                        model: keyRow.rowData.keys

                        delegate: LetterKey {
                            required property int index

                            width: keyRow.keyWidth
                            // The top row of ten holds the digits, as on a hardware keyboard.
                            digit: rowDelegate.index === 0 && keyRow.charKeyCount === 10 ? String((index + 1) % 10) : ""
                        }
                    }

                    BackspaceKey {
                        visible: keyRow.isLastRow
                        width: keyRow.sideKeyWidth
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

            SplitKey {
                visible: dynamicLayout.banks.optional
                width: dynamicLayout.unitsWide(1)
            }

            SpaceKey {
                width: dynamicLayout.unitsWide(dynamicLayout.units - (dynamicLayout.banks.optional ? 6 : 5))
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

    Bank {
        id: leadingBank

        visible: dynamicLayout.banks.split
        trailing: false
    }

    Bank {
        visible: dynamicLayout.banks.split
        trailing: true
    }

    Connections {
        function onLayoutLoaded(layout) {
            dynamicLayout.layoutData = JSON.parse(layout);
        }

        target: LanguageManager
    }
}
