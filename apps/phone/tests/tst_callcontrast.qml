import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import ".."

// WCAG 2.1 contrast of the call buttons: each icon against its disc
// (1.4.11, 3:1), coloured and lit discs against the dark page, and a lit
// toggle against an unlit one (1.4.1, 3:1).
TestCase {
    id: testCase

    readonly property color page: "black"

    name: "CallContrast"
    when: windowShown
    visible: true
    width: 786
    height: 1615

    QtObject {
        id: seenStub

        property var value: 0
    }
    Component {
        id: appComponent

        PhoneApp {}
    }

    function init() {
        Telephony.reset();
        Contacts.reset();
        CallHistory.reset();
    }

    function over(top, bottom) {
        const a = top.a;
        return Qt.rgba(top.r * a + bottom.r * (1 - a), top.g * a + bottom.g * (1 - a), top.b * a + bottom.b * (1 - a), 1);
    }

    function luminance(c) {
        const lin = v => v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
        return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
    }

    function contrast(a, b) {
        const la = luminance(a), lb = luminance(b);
        return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
    }

    function app() {
        const a = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub,
            width: testCase.width,
            height: testCase.height
        });
        tryVerify(() => a.pageStack.currentPage !== null);
        return a;
    }

    function fill(page, name) {
        return over(findChild(page, name + "Disc").color, testCase.page);
    }

    function verifyIcon(page, name) {
        verify(findChild(page, name + "Button").Accessible.name.length > 0, name + " has an accessible name");
        const ratio = contrast(findChild(page, name + "Icon").color, fill(page, name));
        verify(ratio >= 3, name + " icon " + ratio.toFixed(2) + ":1");
    }

    function verifyFill(page, name) {
        const ratio = contrast(fill(page, name), testCase.page);
        verify(ratio >= 3, name + " disc " + ratio.toFixed(2) + ":1");
    }

    function test_togglesOffAndOn() {
        const a = app();
        a.call("5551234567");
        tryVerify(() => a.callPage !== null && !a.pageStack.busy);
        const page = a.callPage;
        for (const name of ["speaker", "keypad", "mute"]) {
            const off = fill(page, name);
            verifyIcon(page, name);
            findChild(page, name + "Button").clicked(null);
            verify(findChild(page, name + "Button").checked);
            verifyIcon(page, name);
            verifyFill(page, name);
            const ratio = contrast(fill(page, name), off);
            verify(ratio >= 3, name + " on against off " + ratio.toFixed(2) + ":1");
        }
        verifyIcon(page, "endCall");
        verifyFill(page, "endCall");
    }

    // Speaker and mute are switches: a ring when off, lit when on. Keypad
    // stays a filled button.
    function test_togglesAreRingsWhenOff() {
        const a = app();
        a.call("5551234567");
        tryVerify(() => a.callPage !== null && !a.pageStack.busy);
        const page = a.callPage;
        for (const name of ["speaker", "mute"]) {
            const disc = findChild(page, name + "Disc");
            compare(disc.color.a, 0, name + " off: no fill");
            verify(disc.border.width > 0, name + " off: a ring");
            findChild(page, name + "Button").clicked(null);
            compare(disc.border.width, 0, name + " on: no ring");
            compare(disc.color, Theme.highlightColor, name + " on: lit");
        }
        const keypad = findChild(page, "keypadDisc");
        verify(keypad.color.a > 0, "keypad: a filled disc");
        compare(keypad.border.width, 0);
    }

    function test_incomingButtons() {
        const a = app();
        Telephony.incomingCall("5551234567");
        tryVerify(() => a.incomingPage !== null && !a.pageStack.busy);
        const page = a.incomingPage;
        for (const name of ["decline", "message", "answer"])
            verifyIcon(page, name);
        verifyFill(page, "decline");
        verifyFill(page, "answer");
    }
}
