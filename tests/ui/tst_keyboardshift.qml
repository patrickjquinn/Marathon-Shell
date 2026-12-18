import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/keyboard/Core"

// What the letter keys show follows shift: capitals while it is on, and
// lower case again once the shifted letter is typed, on every layout that
// has a shift key.
TestCase {
    id: tc

    name: "KeyboardShift"
    when: windowShown

    Window {
        id: window

        width: 540
        height: 500
        visible: true

        MarathonKeyboard {
            id: keyboard

            anchors.bottom: parent.bottom
            width: parent.width
        }
    }

    function keys(item, out) {
        if (!item || !item.children)
            return out;
        for (let i = 0; i < item.children.length; i++) {
            const child = item.children[i];
            if (child.isKeyboardKey && child.visible)
                out.push(child);
            keys(child, out);
        }
        return out;
    }

    function key(text) {
        return keys(keyboard, []).find(k => k.text === text);
    }

    function shiftKey() {
        return keys(keyboard, []).find(k => k.iconName === "chevron-up" || k.iconName === "caret-double-up");
    }

    // The letter as drawn on the key.
    function label(k) {
        const drawn = find(k, c => c.visible && c.font !== undefined && c.text !== undefined && c.text !== "" && c.text !== k.alternateText);
        return drawn ? drawn.text : "";
    }

    function tap(item) {
        const touch = touchEvent(item);
        touch.press(0, item, item.width / 2, item.height / 2).commit();
        touch.release(0, item, item.width / 2, item.height / 2).commit();
    }

    function init() {
        keyboard.active = true;
        keyboard.capsLock = false;
        keyboard.shifted = false;
        keyboard.inputContext.text = "x";
    }

    function cleanup() {
        keyboard.active = false;
        keyboard.currentLayout = "dynamic";
        keyboard.inputContext.text = "";
        keyboard.inputContext.shouldAutoCapitalize = false;
    }

    function row(chars) {
        return {
            "keys": chars.split("").map(c => ({
                        "char": c,
                        "alts": []
                    }))
        };
    }

    function find(item, test) {
        if (!item || !item.children)
            return null;
        for (let i = 0; i < item.children.length; i++) {
            const c = item.children[i];
            if (test(c))
                return c;
            const f = find(c, test);
            if (f)
                return f;
        }
        return null;
    }

    function useLayout(name) {
        const dynamic = find(keyboard, c => c.layoutData !== undefined);
        if (!dynamic.layoutData)
            dynamic.layoutData = {
                "id": "en_US",
                "rtl": false,
                "rows": [row("qwertyuiop"), row("asdfghjkl"), row("zxcvbnm")]
            };
        keyboard.currentLayout = name;
        waitForRendering(keyboard);
        // Auto-shift settles after a layout change; a tap before it would be undone.
        const autoShift = keyboard.resources.find(r => r.objectName === "autoShiftTimer");
        verify(autoShift);
        tryVerify(() => !autoShift.running);
    }

    function all(item, test, out) {
        for (let i = 0; item && item.children && i < item.children.length; i++) {
            if (test(item.children[i]))
                out.push(item.children[i]);
            all(item.children[i], test, out);
        }
        return out;
    }

    // Only the layout shown follows shift, and the dynamic layout builds
    // only the grid it shows.
    function test_hiddenLayoutsKeepStill() {
        useLayout("dynamic");
        tap(shiftKey());
        verify(keyboard.shifted);
        const layouts = all(keyboard, c => c.shifted !== undefined && c.capsLock !== undefined && c.keyClicked !== undefined, []);
        verify(layouts.length >= 5);
        for (const layout of layouts)
            compare(layout.shifted, layout.visible);
        const dynamic = find(keyboard, c => c.layoutData !== undefined);
        compare(all(dynamic, c => c.isKeyboardKey && c.text === "q", []).length, 1);
    }

    function test_shiftShowsCapitals_data() {
        return [
            {
                tag: "qwerty"
            },
            {
                tag: "dynamic"
            },
            {
                tag: "email"
            },
            {
                tag: "url"
            }
        ];
    }

    function test_shiftShowsCapitals(data) {
        useLayout(data.tag);
        const q = key("q");
        verify(q, "q on " + data.tag);
        compare(label(q), "q");
        tap(shiftKey());
        tryCompare(q, "displayText", "Q");
        compare(label(q), "Q");
        tap(q);
        compare(keyboard.inputContext.text, "xQ");
        tryCompare(q, "displayText", "q");
        compare(label(q), "q");
    }

    function test_capsLockShowsCapitals_data() {
        return [
            {
                tag: "qwerty"
            },
            {
                tag: "dynamic"
            },
            {
                tag: "email"
            },
            {
                tag: "url"
            }
        ];
    }

    function test_capsLockShowsCapitals(data) {
        useLayout(data.tag);
        const q = key("q");
        tap(shiftKey());
        tap(shiftKey());
        verify(keyboard.capsLock);
        tap(q);
        tap(q);
        compare(keyboard.inputContext.text, "xQQ");
        compare(label(q), "Q");
    }

    function test_autoCapitalShowsCapitals_data() {
        return [
            {
                tag: "qwerty"
            },
            {
                tag: "dynamic"
            }
        ];
    }

    function test_autoCapitalShowsCapitals(data) {
        useLayout(data.tag);
        keyboard.inputContext.shouldAutoCapitalize = true;
        const q = key("q");
        tap(key("."));
        verify(keyboard.shifted);
        compare(label(q), "Q");
        tap(q);
        compare(keyboard.inputContext.text, "x.Q");
        compare(label(q), "q");
    }
}
