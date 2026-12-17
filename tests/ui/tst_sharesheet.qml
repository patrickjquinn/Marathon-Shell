import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    id: tc

    name: "ShareSheet"
    when: windowShown

    property var picked: []
    property int dismissals: 0
    property int pairings: 0

    Window {
        id: win

        width: 540
        height: 1140
        visible: true

        ShareSheet {
            id: sheet

            onChosen: id => tc.picked.push(id)
            onDismissed: tc.dismissals++
            onPairRequested: tc.pairings++
        }
    }

    function init() {
        picked = [];
        dismissals = 0;
        pairings = 0;
        BluetoothManagerCpp.enabled = true;
        BluetoothManagerCpp.pairedDevices = [
            {
                address: "AA:BB:CC:DD:EE:FF",
                alias: "Pixel",
                icon: "smartphone",
                connected: true,
                objectPush: true
            },
            {
                address: "11:22:33:44:55:66",
                alias: "Buds",
                icon: "music",
                objectPush: false
            }
        ];
    }

    function openFile() {
        sheet.open({
            title: "",
            count: 1,
            targets: [
                {
                    id: "bluetooth",
                    name: "Bluetooth",
                    glyph: "bluetooth"
                }
            ]
        });
        wait(50);
        mouseClick(findChild(sheet, "shareTarget-bluetooth"));
        wait(50);
    }

    function cleanup() {
        sheet.close(false);
        wait(20);
    }

    function test_aTargetTapHandsOverAndCloses() {
        sheet.open({
            title: "",
            text: "Buy milk",
            count: 1,
            targets: [
                {
                    id: "notes/text",
                    name: "Notes",
                    action: "New note",
                    icon: ""
                },
                {
                    id: "clipboard",
                    name: "Copy",
                    glyph: "copy"
                }
            ]
        });
        wait(50);
        compare(findChild(sheet, "sharePreviewText").text, "Buy milk");
        verify(!findChild(sheet, "shareNoTargets").visible);
        const notes = findChild(sheet, "shareTarget-notes/text");
        verify(notes.visible);
        verify(findChild(sheet, "sharePanel").y < win.height);
        mouseClick(notes);
        compare(picked, ["notes/text"]);
        compare(dismissals, 0);
        verify(!sheet.shown);
    }

    function test_aTapOutsideCancels() {
        sheet.open({
            title: "Share image",
            count: 1,
            targets: []
        });
        wait(50);
        verify(findChild(sheet, "shareNoTargets").visible);
        mouseClick(findChild(sheet, "shareScrim"), 10, 10);
        compare(dismissals, 1);
        compare(picked, []);
        verify(!sheet.shown);
    }

    function test_aPictureIsPreviewed() {
        sheet.open({
            title: "",
            image: "file:///nonexistent/beach.png",
            count: 1,
            targets: []
        });
        wait(50);
        verify(findChild(sheet, "sharePreviewImage").visible);
    }

    function test_androidAppsArriveAfter() {
        sheet.open({
            title: "",
            text: "x",
            count: 1,
            targets: [
                {
                    id: "clipboard",
                    name: "Copy",
                    glyph: "copy"
                }
            ]
        });
        sheet.addTargets([
            {
                id: "android:org.signal/.Share",
                name: "Signal",
                icon: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGBgAAAABQABpfZFQAAAAABJRU5ErkJggg=="
            }
        ]);
        wait(50);
        const signal = findChild(sheet, "shareTarget-android:org.signal/.Share");
        verify(signal && signal.visible);
        verify(findChild(signal, "shareTargetPicture").visible);
        mouseClick(signal);
        compare(picked, ["android:org.signal/.Share"]);
    }

    function test_targetsFitFourAcross() {
        const many = [];
        for (let i = 0; i < 6; ++i)
            many.push({
                id: "app" + i + "/m",
                name: "App " + i,
                icon: ""
            });
        sheet.open({
            title: "",
            count: 2,
            targets: many
        });
        wait(50);
        const first = findChild(sheet, "shareTarget-app0/m");
        const fifth = findChild(sheet, "shareTarget-app4/m");
        verify(first.width * 4 <= win.width);
        verify(fifth.y > first.y);
        compare(findChild(sheet, "sharePreviewText").text, "2 items");
    }

    function test_bluetoothSendsToAPairedDeviceThatTakesFiles() {
        openFile();
        verify(sheet.shown);
        compare(picked, []);
        verify(findChild(sheet, "shareDevices").visible);
        verify(!findChild(sheet, "shareTarget-bluetooth").visible);
        verify(!findChild(sheet, "shareDevice-11:22:33:44:55:66"));
        const pixel = findChild(sheet, "shareDevice-AA:BB:CC:DD:EE:FF");
        verify(pixel && pixel.visible);
        mouseClick(pixel);
        compare(picked, ["bluetooth:AA:BB:CC:DD:EE:FF"]);
        compare(dismissals, 0);
        verify(!sheet.shown);
    }

    function test_pairingKeepsTheShareForTheNewDevice() {
        openFile();
        mouseClick(findChild(sheet, "sharePairDevice"));
        compare(pairings, 1);
        compare(dismissals, 0);
        verify(!sheet.shown);
        BluetoothManagerCpp.pairingSucceeded("AA:BB:CC:DD:EE:FF");
        verify(sheet.shown);
        verify(sheet.pickingDevice);
    }

    function test_bluetoothOffOffersToTurnItOn() {
        BluetoothManagerCpp.enabled = false;
        openFile();
        const on = findChild(sheet, "shareBluetoothOn");
        verify(on.visible);
        verify(!findChild(sheet, "sharePairDevice").visible);
        mouseClick(on);
        verify(BluetoothManagerCpp.enabled);
        tryVerify(() => findChild(sheet, "shareDevice-AA:BB:CC:DD:EE:FF") !== null);
    }
}
