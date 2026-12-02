// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT
//
// A password field shows the character just typed, then masks it.
import QtQuick 2.6
import QtTest 1.0
import Sailfish.Silica 1.0

Item {
    id: root
    width: 540
    height: 400

    PasswordField { id: field }

    TestCase {
        name: "PasswordField"
        when: windowShown

        function editor() {
            return findChild(field, "textEditor")
        }

        function test_last_character_shows_then_masks() {
            field.forceActiveFocus()
            keyClick(Qt.Key_A)
            keyClick(Qt.Key_B)
            compare(field.text, "ab")
            compare(editor().displayText, "•b")
            tryCompare(editor(), "displayText", "••", 2000)
        }
    }
}
