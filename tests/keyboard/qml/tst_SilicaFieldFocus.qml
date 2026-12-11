import QtQuick
import QtQuick.Window
import QtTest
import Sailfish.Silica 1.0 as Silica
import "../../../shell/qml/components"

// The shell's keyboard and a Silica field in one window, as in the shell:
// taps on the keys are not taps outside the field, so it keeps its focus and
// the keyboard stays up. A tap outside both still takes the focus.
TestCase {
    id: root

    function find(item, test) {
        const children = item.children || [];
        for (let i = 0; i < children.length; ++i) {
            const child = children[i];
            if (test(child))
                return child;
            const found = find(child, test);
            if (found)
                return found;
        }
        return null;
    }

    function keyboard() {
        return find(vkb, item => item.currentLayout !== undefined && item.inputContext !== undefined);
    }

    function key(text) {
        return find(keyboard(), item => item.visible && item.isKeyboardKey === true && item.text === text);
    }

    function tap(item, x, y) {
        touchEvent(item).press(0, item, x, y).commit();
        touchEvent(item).release(0, item, x, y).commit();
        // Silica clears the focus a moment after a tap outside.
        wait(20);
    }

    function tapKey(text) {
        const k = key(text);
        verify(k, "no key " + text);
        tap(k, k.width / 2, k.height / 2);
    }

    function init() {
        field.text = "";
        window.requestActivate();
        field.forceActiveFocus();
        tryVerify(() => vkb.active && keyboard() !== null && keyboard().active);
        keyboard().currentLayout = "qwerty";
        // The keys settle inside the panel once the layout is in.
        tryVerify(() => {
            const k = key("h");
            const centre = k ? k.mapToItem(vkb, k.width / 2, k.height / 2) : null;
            return centre && vkb.contains(centre) && keyboard().height === keyboard().implicitHeight;
        });
    }

    function test_keyboardAreaReachesTheInputMethod() {
        const area = vkb.mapToItem(null, 0, 0, vkb.width, vkb.height);
        verify(area.height > 0);
        verify(Qt.inputMethod.visible);
        compare(Qt.inputMethod.keyboardRectangle, area);
        field.focus = false;
        tryVerify(() => !vkb.active);
        compare(Qt.inputMethod.keyboardRectangle.height, 0);
    }

    // An app lays itself out from the first keyboard rect it hears, so a
    // keyboard coming up reports all of it at once, not just the
    // prediction bar first (issue #263).
    function test_firstRectangleIsTheWholeKeyboard() {
        field.focus = false;
        tryVerify(() => !vkb.active && !keyboard().active);
        wait(100);
        const context = keyboard().inputContext;
        const heights = [];
        const record = () => {
            if (context.keyboardRectangle.height > 0)
                heights.push(context.keyboardRectangle.height);
        };
        context.keyboardRectangleChanged.connect(record);
        window.requestActivate();
        field.forceActiveFocus();
        tryVerify(() => vkb.active && keyboard().active, 5000, "keyboard not up");
        tryVerify(() => heights.length > 0, 5000, "no keyboard rect");
        // Long enough for a lagging layout to report again.
        wait(100);
        context.keyboardRectangleChanged.disconnect(record);
        compare(heights.join(), String(keyboard().height));
    }

    function test_typingKeepsTheFieldFocused() {
        const keys = ["h", "i", "shift", "t"];
        for (let i = 0; i < keys.length; ++i) {
            tapKey(keys[i]);
            verify(field.activeFocus, "focus lost after " + keys[i]);
            verify(vkb.active, "keyboard down after " + keys[i]);
        }
        compare(field.text, "HiT");
    }

    function test_tapOutsideStillTakesTheFocus() {
        tapKey("h");
        verify(field.activeFocus);
        tap(window.contentItem, window.width / 2, field.y + field.height + 40);
        tryVerify(() => !field.activeFocus);
        tryVerify(() => !vkb.active);
    }

    name: "SilicaFieldFocus"
    when: windowShown

    Window {
        id: window

        width: 400
        height: 800
        visible: true

        // The shell's rule (MarathonShell.qml): the keyboard is up while a
        // text field has the focus.
        onActiveFocusItemChanged: {
            const item = String(activeFocusItem);
            vkb.active = item.indexOf("TextInput") !== -1 || item.indexOf("TextEdit") !== -1;
        }

        Silica.TextField {
            id: field

            y: 20
            width: parent.width
        }

        VirtualKeyboard {
            id: vkb
        }
    }
}
