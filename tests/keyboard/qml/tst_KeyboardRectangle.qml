import QtQuick
import QtQuick.Window
import QtTest
import Sailfish.Silica 1.0 as Silica
import "../../../shell/qml/components"

// An app lays itself out from the first keyboard rect it hears, so the
// keyboard's first showing reports all of it, not just the prediction bar
// (issue #263).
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

    function test_firstRectangleIsTheWholeKeyboard() {
        window.requestActivate();
        tryVerify(() => window.active && keyboard() !== null);
        keyboard().currentLayout = "qwerty";
        // Settled while down: only the prediction bar counts.
        wait(100);
        // What the input context hands to the shell and the apps.
        const context = keyboard().inputContext;
        const heights = [];
        const record = () => {
            if (context.keyboardRectangle.height > 0)
                heights.push(context.keyboardRectangle.height);
        };
        context.keyboardRectangleChanged.connect(record);
        field.forceActiveFocus();
        // Another test's window can hold the activation in this runner, so
        // the shell's focus rule may not run: raise the keyboard as it would.
        tryVerify(() => field.activeFocus, 5000, "field not focused");
        vkb.active = true;
        tryVerify(() => vkb.active && keyboard().active, 5000, "keyboard not up");
        tryVerify(() => heights.length > 0, 5000, "no keyboard rect");
        // Long enough for a lagging layout to report again.
        wait(100);
        context.keyboardRectangleChanged.disconnect(record);
        compare(heights.join(), String(keyboard().height));
    }

    name: "KeyboardRectangle"
    when: windowShown

    Window {
        id: window

        width: 400
        height: 800
        visible: true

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
