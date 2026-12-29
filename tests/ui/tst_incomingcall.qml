import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    name: "IncomingCall"
    when: windowShown

    Window {
        id: window

        width: 720
        height: 720
        visible: true

        MarathonLockScreen {}

        // As the shell: the call state changing unloads the overlay at once.
        Loader {
            id: host

            anchors.fill: parent
            active: false
            sourceComponent: IncomingCallOverlay {}
        }

        Connections {
            function onCallStateChanged() {
                host.active = false;
            }

            target: Modem
        }

        // As the shell does: a call wakes the screen when it rings and when it ends.
        Connections {
            function onCallStateChanged() {
                Display.turnScreenOn();
            }

            target: Modem
        }
    }

    SignalSpy {
        id: unlockSpy

        signalName: "unlockRequested"
    }

    function init() {
        window.width = 720;
        window.height = 720;
        UIStore.opened = [];
        UIStore.appWindowOpen = true;
        SessionStore.isLocked = false;
        SessionStore.showLockScreen = false;
        Modem.callState = "incoming";
        host.active = true;
        host.item.show("+1234567890", "");
        waitForRendering(host.item);
        failOnWarning(/invalid context|is not a function/);
    }

    function button(label) {
        const action = findChild(host.item, label === "Answer" ? "answerCall" : "declineCall");
        return action ? action.children[0] : null;
    }

    function test_answerOpensThePhoneEvenWhenAnsweringUnloadsTheOverlay() {
        const answer = button("Answer");
        verify(answer);
        mouseClick(answer);
        compare(Modem.callState, "active");
        compare(UIStore.opened, [], "the call is answered first");
        tryVerify(() => UIStore.opened.length === 1);
        compare(UIStore.opened, ["phone"]);
    }

    function test_aSecondCallIsHeldEndedOrDeclined() {
        const call = host.item;
        call.hide();
        Modem.log = [];
        const taps = [["answerCall", "answerWaiting:false"], ["endAndAnswer", "answerWaiting:true"], ["declineCall", "declineWaiting"]];
        for (const [name, asked] of taps) {
            call.showWaiting("+1234567890", "");
            waitForRendering(call);
            verify(call.isRinging);
            verify(!findChild(call, "silenceCall").visible);
            mouseClick(findChild(call, name).children[0]);
            verify(!call.isRinging);
            compare(Modem.log[Modem.log.length - 1], asked);
        }
        call.show("+1234567890", "");
        verify(!findChild(call, "endAndAnswer").visible);
        verify(findChild(call, "silenceCall").visible);
    }

    function test_aSecondCallAnsweredWhileLockedStaysOnScreen() {
        SessionStore.isLocked = true;
        const call = host.item;
        call.hide();
        Modem.callState = "active";
        host.active = true;
        host.item.showWaiting("+1234567890", "");
        host.item.answerWaiting(false);
        verify(host.item.inCall);
        verify(host.item.visible);
    }

    function test_aCallAnsweredElsewhereOpensThePhone() {
        host.item.connected();
        tryVerify(() => UIStore.opened.length === 1);
        compare(UIStore.opened, ["phone"]);
        verify(!host.item.isRinging);
    }

    function test_aCallAnsweredElsewhereWhileLockedStaysOnScreen() {
        SessionStore.isLocked = true;
        host.item.connected();
        verify(host.item.inCall);
        verify(host.item.visible);
    }

    function test_declineHangsUpEvenWhenHangingUpUnloadsTheOverlay() {
        const decline = button("Decline");
        verify(decline);
        mouseClick(decline);
        compare(Modem.callState, "idle");
        compare(UIStore.opened, []);
    }

    function test_declineWhileUnlockedReturnsToTheApp() {
        mouseClick(button("Decline"));
        verify(!SessionStore.isLocked);
        verify(!SessionStore.showLockScreen, "no lock screen after the call");
        verify(UIStore.appWindowOpen);
    }

    function test_declineWhileLockedStaysLocked() {
        SessionStore.isLocked = true;
        SessionStore.showLockScreen = true;
        mouseClick(button("Decline"));
        verify(SessionStore.isLocked);
        verify(SessionStore.showLockScreen);
    }

    function rect(name) {
        const item = findChild(host.item, name);
        return item.mapToItem(host.item, 0, 0, item.width, item.height);
    }

    // Discs centred on one line, labels on one baseline, each glyph centred
    // in its disc, left to right and on the screen.
    function verifyRow(names) {
        const discs = names.map(n => findChild(findChild(host.item, n), "disc"));
        const first = discs[0].mapToItem(host.item, 0, 0, discs[0].width, discs[0].height);
        let previous = null;
        for (let i = 0; i < names.length; ++i) {
            const button = findChild(host.item, names[i]);
            const disc = discs[i].mapToItem(host.item, 0, 0, discs[i].width, discs[i].height);
            const glyph = findChild(discs[i], "glyph");
            const caption = findChild(button, "caption");
            fuzzyCompare(disc.y + disc.height / 2, first.y + first.height / 2, 1, names[i] + " disc centre");
            compare(caption.mapToItem(host.item, 0, 0).y, findChild(findChild(host.item, names[0]), "caption").mapToItem(host.item, 0, 0).y, names[i] + " label");
            fuzzyCompare(glyph.x + glyph.width / 2, discs[i].width / 2, 1, names[i] + " glyph x");
            fuzzyCompare(glyph.y + glyph.height / 2, discs[i].height / 2, 1, names[i] + " glyph y");
            verify(glyph.size > 0 && glyph.size < discs[i].width, names[i] + " glyph inside");
            verify(disc.x >= 0 && disc.x + disc.width <= host.item.width, names[i] + " on the screen");
            if (previous)
                verify(disc.x > previous.x + previous.width, names[i] + " clear of " + names[i - 1]);
            previous = disc;
        }
        return first;
    }

    function test_ringButtonsLineUp_data() {
        return [
            {
                tag: "square",
                w: 720,
                h: 720
            },
            {
                tag: "tall",
                w: 1032,
                h: 2272
            }
        ];
    }

    function test_ringButtonsLineUp(data) {
        window.width = data.w;
        window.height = data.h;
        waitForRendering(host.item);
        const disc = verifyRow(["declineCall", "silenceCall", "answerCall"]);
        verify(host.item.height - disc.y - disc.height < host.item.height * 0.2, "in a thumb's reach");
        verify(findChild(host.item, "declineCall").x < host.item.width / 3, "Decline at the left edge");
        verify(findChild(host.item, "answerCall").x > host.item.width / 2, "Answer at the right edge");
    }

    function test_lockedCallLooksLikeThePhone_data() {
        return test_ringButtonsLineUp_data();
    }

    function test_lockedCallLooksLikeThePhone(data) {
        window.width = data.w;
        window.height = data.h;
        SessionStore.isLocked = true;
        host.item.connected();
        waitForRendering(host.item);
        const row = verifyRow(["speakerCall", "unlockForCall", "muteCall"]);
        const end = findChild(findChild(host.item, "endCall"), "disc");
        verify(end.mapToItem(host.item, 0, 0).y > row.y + row.height, "End call under the controls");
        unlockSpy.target = host.item;
        unlockSpy.clear();
        mouseClick(findChild(findChild(host.item, "unlockForCall"), "disc"));
        compare(unlockSpy.count, 1);
    }

    // Speaker and mute are switches, as Silica's: lit when on, a ring when off.
    function test_callTogglesAreRingsWhenOff() {
        SessionStore.isLocked = true;
        Modem.callMuted = false;
        Modem.speakerphone = false;
        host.item.connected();
        for (const name of ["muteCall", "speakerCall"]) {
            const disc = findChild(findChild(host.item, name), "disc");
            compare(disc.color.a, 0, name + " off: no fill");
            verify(disc.border.width > 0, name + " off: a ring");
        }
        const keypad = findChild(findChild(host.item, "unlockForCall"), "disc");
        compare(keypad.border.width, 0, "a button stays a filled disc");
        Modem.callMuted = true;
        const mute = findChild(findChild(host.item, "muteCall"), "disc");
        compare(mute.border.width, 0);
        verify(mute.color.a > 0, "on: lit");
        Modem.callMuted = false;
    }

    function luminance(c) {
        const lin = v => v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
        return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
    }

    // WCAG 2.1: a over b, both opaque after compositing on black.
    function contrast(a, b) {
        const flat = c => Qt.rgba(c.r * c.a, c.g * c.a, c.b * c.a, 1);
        const la = luminance(flat(a)), lb = luminance(flat(b));
        return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
    }

    // Each glyph against its disc (1.4.11), coloured and lit discs against
    // the dark screen, and a lit toggle against an unlit one (1.4.1).
    function verifyContrast(name, filled) {
        const disc = findChild(findChild(host.item, name), "disc");
        const glyph = findChild(disc, "glyph");
        const icon = contrast(glyph.color, disc.color);
        verify(icon >= 3, name + " glyph " + icon.toFixed(2) + ":1");
        if (filled) {
            const fill = contrast(disc.color, "black");
            verify(fill >= 3, name + " disc " + fill.toFixed(2) + ":1");
        }
        return Qt.rgba(disc.color.r, disc.color.g, disc.color.b, disc.color.a);
    }

    function test_ringButtonsContrast() {
        verifyContrast("declineCall", true);
        verifyContrast("silenceCall", false);
        verifyContrast("answerCall", true);
    }

    function test_lockedCallButtonsContrast() {
        SessionStore.isLocked = true;
        Modem.callMuted = false;
        Modem.speakerphone = false;
        host.item.connected();
        verifyContrast("endCall", true);
        verifyContrast("unlockForCall", false);
        const off = [verifyContrast("muteCall", false), verifyContrast("speakerCall", false)];
        Modem.callMuted = true;
        Modem.speakerphone = true;
        const on = [verifyContrast("muteCall", true), verifyContrast("speakerCall", true)];
        for (let i = 0; i < 2; ++i) {
            const ratio = contrast(on[i], off[i]);
            verify(ratio >= 3, "on against off " + ratio.toFixed(2) + ":1");
        }
        Modem.callMuted = false;
        Modem.speakerphone = false;
    }
}
