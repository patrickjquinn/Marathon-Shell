import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/core/KeyBanks.js" as KeyBanks

// On a wide screen the letters part into two thumb groups, each in reach.
TestCase {
    name: "KeyboardSplit"
    when: windowShown

    function row(chars) {
        return {
            "keys": chars.split("").map(function (c) {
                return {
                    "char": c,
                    "alts": c === "p" || c === "q" ? ["1", "2", "3", "4", "5", "6"] : []
                };
            })
        };
    }

    Window {
        width: 1280
        height: 500
        visible: true

        DynamicLayout {
            id: dynamic

            width: 1280
            layoutData: ({
                    "id": "en_US",
                    "rtl": false,
                    "rows": [row("qwertyuiop"), row("asdfghjkl"), row("zxcvbnm")]
                })
        }
    }

    Window {
        width: 360
        height: 500
        visible: true

        DynamicLayout {
            id: phone

            width: 360
            layoutData: dynamic.layoutData
        }
    }

    SignalSpy {
        id: cursorSpy

        target: dynamic
        signalName: "cursorStep"
    }

    function init() {
        dynamic.width = 1280;
        dynamic.joined = false;
        cursorSpy.clear();
    }

    function keys(item, out) {
        for (var i = 0; i < item.children.length; i++) {
            var child = item.children[i];
            if (!child.visible)
                continue;
            if (child.isKeyboardKey)
                out.push(child);
            keys(child, out);
        }
        return out;
    }

    function key(text, layout) {
        var all = keys(layout || dynamic, []);
        for (var i = 0; i < all.length; i++) {
            if (all[i].text === text)
                return all[i];
        }
        return null;
    }

    function leftOf(item) {
        return item.mapToItem(null, 0, 0).x;
    }

    function rightOf(item) {
        return item.mapToItem(null, item.width, 0).x;
    }

    function test_banks() {
        compare(KeyBanks.banks(600, 1, false).split, false);
        compare(KeyBanks.banks(600, 1, false).optional, false);
        compare(KeyBanks.banks(720, 2, false).split, false);
        compare(KeyBanks.banks(1280, 1, false).split, true);
        compare(KeyBanks.banks(1280, 1, false).first, 424);
        compare(KeyBanks.banks(1280, 1, true).split, false);
        compare(KeyBanks.banks(1280, 1, true).optional, true);
        compare(KeyBanks.banks(700, 1, false).first, 308);
        compare(KeyBanks.half(["a", "b", "c"], false), ["a", "b"]);
        compare(KeyBanks.half(["a", "b", "c"], true), ["c"]);
    }

    function test_aPhoneKeepsOneKeyboard() {
        verify(!phone.banks.split);
        compare(key("split", phone), null);
        compare(key("left", phone), null);
        verify(leftOf(key("q", phone)) < 40);
        verify(rightOf(key("p", phone)) > 320);
    }

    function test_everyLetterOnce() {
        var letters = keys(dynamic, []).filter(k => k.isLetter).map(k => k.text).sort().join("");
        compare(letters, "abcdefghijklmnopqrstuvwxyz");
    }

    function test_theGroupsStayInThumbReach() {
        verify(dynamic.banks.split);
        for (var c of ["q", "t", "g", "z", "v", "shift", "123"])
            verify(rightOf(key(c)) <= 424, c + " at " + rightOf(key(c)));
        for (var d of ["y", "p", "h", "l", "b", "m", "backspace", "enter"])
            verify(leftOf(key(d)) >= 1280 - 424, d + " at " + leftOf(key(d)));
    }

    function test_theSplitKeyJoinsAndParts() {
        mouseClick(key("split"));
        tryCompare(dynamic, "joined", true);
        verify(!dynamic.banks.split);
        // The grid shown is built on the switch and laid out at the next polish.
        tryVerify(() => rightOf(key("t")) > 424);
        verify(key("left") === null);
        mouseClick(key("split"));
        tryCompare(dynamic, "joined", false);
        tryVerify(() => rightOf(key("t")) <= 424);
    }

    function test_arrowsMoveTheCursor() {
        mouseClick(key("left"));
        mouseClick(key("right"));
        compare(cursorSpy.count, 2);
        compare(cursorSpy.signalArguments[0][0], -1);
        compare(cursorSpy.signalArguments[1][0], 1);
    }

    function test_accentsStayOnScreen_data() {
        return [
            {
                "tag": "split",
                "layout": dynamic,
                "width": 1280
            },
            {
                "tag": "phone",
                "layout": phone,
                "width": 360
            }
        ];
    }

    function test_accentsStayOnScreen(data) {
        for (var c of ["q", "p"]) {
            var k = key(c, data.layout);
            k.showingAlternates = true;
            var popup = findChild(k, "alternates");
            tryVerify(() => popup.item !== null);
            verify(leftOf(popup) >= 0, c + " popup left " + leftOf(popup));
            verify(rightOf(popup) <= data.width, c + " popup right " + rightOf(popup));
            k.showingAlternates = false;
        }
    }
}
