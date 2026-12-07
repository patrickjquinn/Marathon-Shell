import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/keyboard/Core"

// The keyboard is put away from the strip above the keys, not from the
// space row, on every layout.
TestCase {
    name: "KeyboardDismiss"
    when: windowShown

    Window {
        width: 540
        height: 500
        visible: true

        MarathonKeyboard {
            id: keyboard

            anchors.bottom: parent.bottom
            width: parent.width
        }
    }

    SignalSpy {
        id: dismissSpy

        target: keyboard
        signalName: "dismissRequested"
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

    function init() {
        keyboard.active = true;
        dismissSpy.clear();
    }

    function cleanup() {
        keyboard.active = false;
        keyboard.currentLayout = "dynamic";
    }

    function test_noHideKeyBesideSpace_data() {
        return ["dynamic", "qwerty", "symbols", "terminal"].map(l => ({
                    "tag": l,
                    "layout": l
                }));
    }

    function test_noHideKeyBesideSpace(data) {
        keyboard.currentLayout = data.layout;
        const all = keys(keyboard, []);
        verify(all.some(k => k.text === " "));
        verify(!all.some(k => k.text === "dismiss"));
    }

    function test_theStripsChevronClosesTheKeyboard() {
        const button = findChild(keyboard, "dismissButton");
        verify(button && button.visible);
        mouseClick(button);
        compare(dismissSpy.count, 1);
    }
}
