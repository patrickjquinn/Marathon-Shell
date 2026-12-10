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
        const heights = [];
        const record = () => {
            if (Qt.inputMethod.keyboardRectangle.height > 0)
                heights.push(Qt.inputMethod.keyboardRectangle.height);
        };
        Qt.inputMethod.keyboardRectangleChanged.connect(record);
        field.forceActiveFocus();
        tryVerify(() => keyboard().active && heights.length > 0);
        // Long enough for a lagging layout to report again.
        wait(100);
        Qt.inputMethod.keyboardRectangleChanged.disconnect(record);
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
