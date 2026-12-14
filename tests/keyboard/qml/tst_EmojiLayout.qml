import QtQuick
import QtTest
import "../../../shell/qml/keyboard/Layouts"

// Every key on the emoji page is an emoji: an empty string draws a blank
// key, and a word ("cow") was drawn as text.
TestCase {
    name: "EmojiLayout"

    EmojiLayout {
        id: layout
    }

    function test_everyCategoryHoldsEmoji() {
        const categories = Object.keys(layout.categoryMap);
        verify(categories.length > 0);
        for (const category of categories) {
            const emojis = layout.categoryMap[category];
            verify(emojis.length > 0, category + " is empty");
            for (const emoji of emojis) {
                verify(emoji.length > 0, "a blank key in " + category);
                verify(!/[A-Za-z]/.test(emoji), "\"" + emoji + "\" in " + category + " is a word");
            }
        }
    }
}
