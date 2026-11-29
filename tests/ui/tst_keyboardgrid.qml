import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell

// The letters' keyboard stands on one grid of key widths: every letter is as
// wide as the others, a shorter row is centred under the longer, and the
// space row's keys line up with shift and backspace.
TestCase {
    name: "KeyboardGrid"
    when: windowShown

    function row(chars) {
        return {
            "keys": chars.split("").map(function (c) {
                return {
                    "char": c,
                    "alts": []
                };
            })
        };
    }

    Window {
        width: 360
        height: 400
        visible: true

        DynamicLayout {
            id: dynamic
            width: 360
            layoutData: ({
                    "id": "en_US",
                    "rtl": false,
                    "rows": [row("qwertyuiop"), row("asdfghjkl"), row("zxcvbnm")]
                })
        }

        QwertyLayout {
            id: qwerty
            y: 200
            width: 360
        }
    }

    function keys(item, out) {
        for (var i = 0; i < item.children.length; i++) {
            var child = item.children[i];
            if (child.isKeyboardKey && child.visible)
                out.push(child);
            keys(child, out);
        }
        return out;
    }

    function key(layout, text) {
        var all = keys(layout, []);
        for (var i = 0; i < all.length; i++) {
            if (all[i].text === text)
                return all[i];
        }
        return null;
    }

    function leftOf(item) {
        return item.mapToItem(null, 0, 0).x;
    }

    function centreOf(item) {
        return item.mapToItem(null, item.width / 2, 0).x;
    }

    function rightOf(item) {
        return item.mapToItem(null, item.width, 0).x;
    }

    function test_rowsShareOneGrid_data() {
        return [
            {
                "tag": "dynamic",
                "layout": dynamic
            },
            {
                "tag": "qwerty",
                "layout": qwerty
            }
        ];
    }

    function test_rowsShareOneGrid(data) {
        var layout = data.layout;
        var q = key(layout, "q"), w = key(layout, "w"), a = key(layout, "a");
        var z = key(layout, "z"), s = key(layout, "s");
        verify(q && w && a && z && s);
        fuzzyCompare(a.width, q.width, 0.5);
        fuzzyCompare(z.width, q.width, 0.5);
        // a sits between q and w, z under s.
        fuzzyCompare(centreOf(a), (centreOf(q) + centreOf(w)) / 2, 0.5);
        fuzzyCompare(centreOf(z), centreOf(s), 0.5);
        fuzzyCompare(leftOf(q), 0, 0.5);
        fuzzyCompare(rightOf(key(layout, "p")), 360, 0.5);
    }

    function test_spaceRowLinesUpWithShiftAndBackspace_data() {
        return test_rowsShareOneGrid_data();
    }

    function test_spaceRowLinesUpWithShiftAndBackspace(data) {
        var layout = data.layout;
        var shift = key(layout, "shift"), back = key(layout, "backspace");
        var enter = key(layout, "enter"), space = key(layout, " ");
        var symbols = key(layout, layout === dynamic ? "123" : "?123");
        verify(shift && back && enter && space && symbols);
        fuzzyCompare(rightOf(symbols), rightOf(shift), 0.5);
        fuzzyCompare(leftOf(enter), leftOf(back), 0.5);
        fuzzyCompare(rightOf(enter), 360, 0.5);
        // Shift and backspace are a key and a half wide.
        fuzzyCompare(shift.width + shift.parent.spacing, 1.5 * (key(layout, "q").width + shift.parent.spacing), 0.5);
    }
}
