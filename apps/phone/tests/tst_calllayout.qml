import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import ".."

// The call pages on the Jolla's tall screen and the Q25's square one: their
// app areas (1032x2120 at ratio 1.3125, 720x633 at 0.75) at this test's ratio 1.
TestCase {
    id: testCase

    name: "CallLayout"
    when: windowShown
    visible: true
    readonly property size tall: Qt.size(786, 1615)
    readonly property size square: Qt.size(960, 844)

    width: 960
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
        Contacts.contacts = [
            {
                id: 1,
                name: "Grace Hopper",
                phone: "+1 555 123 4567"
            }
        ];
    }

    function callPage(size) {
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub,
            width: size.width,
            height: size.height
        });
        tryVerify(() => app.pageStack.currentPage !== null);
        app.call("5551234567");
        tryVerify(() => app.callPage !== null && !app.pageStack.busy);
        waitForRendering(app.callPage);
        return app.callPage;
    }

    function rect(page, item) {
        return item.mapToItem(page, 0, 0, item.width, item.height);
    }

    // The discs' centres on one line, the labels on one baseline, each
    // icon centred in its disc, and all of it on the page.
    function verifyRow(page, names) {
        const discs = names.map(n => rect(page, findChild(page, n + "Disc")));
        const labels = names.map(n => rect(page, findChild(page, n + "Label")));
        for (let i = 0; i < names.length; ++i) {
            const disc = discs[i], icon = rect(page, findChild(page, names[i] + "Icon"));
            fuzzyCompare(disc.y + disc.height / 2, discs[0].y + discs[0].height / 2, 1, names[i] + " disc centre");
            fuzzyCompare(labels[i].y, labels[0].y, 1, names[i] + " label");
            fuzzyCompare(icon.x + icon.width / 2, disc.x + disc.width / 2, 1, names[i] + " icon x");
            fuzzyCompare(icon.y + icon.height / 2, disc.y + disc.height / 2, 1, names[i] + " icon y");
            verify(icon.width < disc.width && icon.height < disc.height, names[i] + " icon inside");
            verify(disc.x >= 0 && disc.x + disc.width <= page.width, names[i] + " on the page");
            verify(labels[i].y + labels[i].height <= page.height, names[i] + " label on the page");
            if (i > 0)
                verify(disc.x > discs[i - 1].x + discs[i - 1].width, names[i] + " clear of " + names[i - 1]);
        }
    }

    function test_tallControlsAtTheBottomCallerAbove() {
        const page = callPage(testCase.tall);
        verifyRow(page, ["speaker", "keypad", "mute"]);
        verifyRow(page, ["hold", "add"]);
        const end = rect(page, findChild(page, "endCallDisc"));
        const speaker = rect(page, findChild(page, "speakerDisc"));
        verify(end.y > speaker.y + speaker.height, "End call under the controls");
        verify(page.height - end.y - end.height < page.height * 0.1, "End call at the bottom");
        const avatar = findChild(page, "callerAvatar");
        verify(avatar.visible);
        const status = rect(page, findChild(page, "statusLabel"));
        verify(status.y + status.height < speaker.y, "the caller above the controls");
    }

    function test_tallKeypadFillsTheRoomAboveTheControls() {
        const page = callPage(testCase.tall);
        findChild(page, "keypadButton").clicked(null);
        waitForRendering(page);
        const keypad = findChild(page, "dtmfKeypad");
        verify(keypad.visible);
        verify(!findChild(page, "callerAvatar").visible);
        // Mapped through the keypad's scale: the keys as drawn.
        const keys = rect(page, keypad);
        const keysTop = keys.y;
        const keysBottom = keys.y + keys.height;
        const scaledWidth = keypad.naturalWidth * keypad.scale;
        const status = rect(page, findChild(page, "statusLabel"));
        const speaker = rect(page, findChild(page, "speakerDisc"));
        verify(keysTop > status.y + status.height, "keys under the caller");
        verify(keysBottom < speaker.y, "keys over the controls");
        // Fills the room or most of the width, whichever runs out first.
        verify(Math.abs(scaledWidth - page.width * 0.7) < 2 || keysTop - status.y - status.height < 4 * Theme.paddingLarge, "keypad sized to the space");
        verify(keypad.scale > 1, "larger than its natural size on a tall screen");
        verifyRow(page, ["speaker", "keypad", "mute"]);
    }

    function test_squareCallFits() {
        const page = callPage(testCase.square);
        verifyRow(page, ["speaker", "keypad", "mute", "hold", "add"]);
        const status = rect(page, findChild(page, "statusLabel"));
        const speaker = rect(page, findChild(page, "speakerDisc"));
        verify(status.y >= 0 && status.y + status.height < speaker.y, "the caller clear of the controls");
    }

    function test_squareKeypadBesideTheCall() {
        const page = callPage(testCase.square);
        findChild(page, "keypadButton").clicked(null);
        waitForRendering(page);
        const keypad = findChild(page, "dtmfKeypad");
        verify(page.keypadBeside);
        const keys = rect(page, keypad);
        const keysLeft = keys.x;
        verify(keys.y >= 0 && keys.y + keys.height <= page.height, "keys on the page");
        verify(keys.x + keys.width <= page.width, "keys inside the right edge");
        for (const name of ["speakerDisc", "muteDisc", "endCallDisc", "statusLabel"]) {
            const r = rect(page, findChild(page, name));
            verify(r.x + r.width < keysLeft, name + " left of the keys");
        }
        verifyRow(page, ["speaker", "keypad", "mute"]);
    }

    function test_incomingButtonsAtTheBottom() {
        for (const size of [testCase.tall, testCase.square]) {
            const app = createTemporaryObject(appComponent, testCase, {
                callLogSeen: seenStub,
                width: size.width,
                height: size.height
            });
            tryVerify(() => app.pageStack.currentPage !== null);
            Telephony.incomingCall("5551234567");
            tryVerify(() => app.incomingPage !== null && !app.pageStack.busy);
            const page = app.incomingPage;
            verifyRow(page, ["decline", "message", "answer"]);
            const caller = rect(page, findChild(page, "callerLabel"));
            verify(caller.y + caller.height < rect(page, findChild(page, "declineDisc")).y, "the caller above the buttons at " + size);
            Telephony.reset();
        }
    }
}
