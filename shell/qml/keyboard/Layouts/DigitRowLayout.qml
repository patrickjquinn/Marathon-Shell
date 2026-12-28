pragma ComponentBehavior: Bound

import "../UI"
import MarathonOS.Shell
import QtQuick

// The on-screen keyboard's only row (2026-12-27, user request): digits 0-9
// with each digit's symbol shown on the key (long press types the symbol).
// The P26's hardware keyboard types the letters; this row gives the keys it
// lacks. The symbols are the ones used most in Chinese everyday text -
// full-width punctuation first, the ASCII forms as the slide-to-pick
// alternates on a long press.
Item {
    id: layout

    // 1-0 with their symbols, and the last slot a symbol key that opens the
    // whole symbol page (SymbolLayout); its back key returns here.
    readonly property var numberRowKeys: [
        { "char": "1", "alts": ["，", "!", ",", "@"] },
        { "char": "2", "alts": ["。", ".", "#"] },
        { "char": "3", "alts": ["？", "?"] },
        { "char": "4", "alts": ["！", "!"] },
        { "char": "5", "alts": ["、", "…", "-"] },
        { "char": "6", "alts": ["：", ":", "/"] },
        { "char": "7", "alts": ["；", ";", "&"] },
        { "char": "8", "alts": ["～", "~", "*", "%"] },
        { "char": "9", "alts": ["（", "(", "《", "「"] },
        { "char": "0", "alts": ["）", ")", "》", "」"] }
    ]

    signal keyClicked(string text)
    signal layoutSwitchClicked(string layout)

    readonly property real gap: Math.round(1 * Constants.scaleFactor)
    // 10 digits plus the #+= key.
    readonly property real unit: (width + gap) / 11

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

            Key {
                width: numberRow.keyWidth
                text: "#+="  // i18n: not user-facing
                displayText: "#+="
                isSpecial: true
                onClicked: layout.layoutSwitchClicked("symbols")
            }
        }
    }
}
