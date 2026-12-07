import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components/oobe"

TestCase {
    name: "OobeOnline"
    when: windowShown

    Window {
        width: 540
        height: 1140
        visible: true

        OobeOnline {
            id: beat

            anchors.fill: parent
        }

        // The shell's on-screen keyboard: in the same window, over the beat.
        MultiPointTouchArea {
            id: keys

            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 300
            z: 3000
            visible: false
        }
    }

    SignalSpy {
        id: doneSpy

        target: beat
        signalName: "done"
    }

    function init() {
        doneSpy.clear();
    }

    function cleanup() {
        SystemStatusStore.isWifiOn = false;
        Network.availableNetworks = [];
        Network.wifiConnected = false;
        Network.wifiSsid = "";
    }

    function network(ssid, strength) {
        return {
            ssid: ssid,
            strength: strength,
            secured: true,
            security: "WPA2/WPA3",
            connected: false
        };
    }

    function test_connectedNetworkComesFirstAndLit() {
        SystemStatusStore.isWifiOn = true;
        Network.availableNetworks = [network("Cafe", 90), network("Home", 60)];
        Network.wifiConnected = true;
        Network.wifiSsid = "Home";
        let home = null;
        tryVerify(() => (home = findChild(beat, "oobeNetwork-Home")) && home.visible);
        const cafe = findChild(beat, "oobeNetwork-Cafe");
        verify(home.connected);
        verify(!home.enabled);
        verify(!cafe.connected);
        verify(home.lit);
        verify(!cafe.lit);
        tryVerify(() => home.y < cafe.y);
        verify(findChild(home, "oobeNetworkStatus").visible);
        verify(!findChild(cafe, "oobeNetworkStatus").visible);
    }

    function test_continueAdvances() {
        SystemStatusStore.isWifiOn = true;
        mouseClick(findChild(beat, "oobeContinue"));
        compare(doneSpy.count, 1);
    }

    function test_notNowAdvancesWithoutConnecting() {
        SystemStatusStore.isWifiOn = true;
        Network.availableNetworks = [network("Cafe", 90)];
        mouseClick(findChild(beat, "oobeNotNow"));
        compare(doneSpy.count, 1);
        verify(!Network.wifiConnected);
    }

    function test_wifiOffShowsTheSwitchAndNotNowWorks() {
        SystemStatusStore.isWifiOn = false;
        verify(findChild(beat, "oobeWifiSwitch").visible);
        verify(!findChild(beat, "oobeJoinOther").visible);
        mouseClick(findChild(beat, "oobeNotNow"));
        compare(doneSpy.count, 1);
    }

    Component {
        id: beatComponent

        OobeOnline {
            anchors.fill: parent
        }
    }

    function test_scansOnceWhenCreatedVisibleWithWifiOn() {
        SystemStatusStore.isWifiOn = true;
        const before = Network.scanCount;
        const b = createTemporaryObject(beatComponent, beat.parent);
        compare(Network.scanCount, before + 1);
        b.visible = false;
        compare(Network.scanCount, before + 1);
        b.visible = true;
        compare(Network.scanCount, before + 2);
    }

    // The shell's keyboard shares the window, so a key tap must not count
    // as a tap away from the field: that dropped the keyboard after a key.
    function test_typingOnTheKeyboardKeepsThePasswordFocused() {
        beat.Window.window.requestActivate();
        // active is also true while a transient parent has focus.
        tryVerify(() => beat.Window.window.activeFocusItem !== null);
        SystemStatusStore.isWifiOn = true;
        Network.availableNetworks = [network("Cafe", 90)];
        let row = null;
        tryVerify(() => (row = findChild(beat, "oobeNetwork-Cafe")) && row.width > 0);
        waitForPolish(row);
        mouseClick(row);
        let field = null;
        tryVerify(() => (field = findChild(beat, "passwordField")) && field.visible);
        tryVerify(() => field.activeFocus);
        keys.visible = true;
        for (let i = 0; i < 3; ++i) {
            touchEvent(keys).press(0, keys, 100 + 40 * i, 150).commit();
            touchEvent(keys).release(0, keys, 100 + 40 * i, 150).commit();
            wait(20);
            verify(field.activeFocus, "focus lost after key " + i);
        }
        keys.visible = false;
        keyClick(Qt.Key_Escape);
        tryVerify(() => !field.visible);
    }

    function test_noBackStateToConsume() {
        verify(!beat.handleBack());
    }
}
