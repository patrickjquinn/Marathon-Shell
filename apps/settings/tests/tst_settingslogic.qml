import QtQuick
import QtTest
import "../SettingsLogic.js" as Logic

TestCase {
    name: "SettingsLogic"

    // NetworkManager's gsm.apn rule.
    function test_dataApnError() {
        compare(Logic.dataApnError(""), "");
        compare(Logic.dataApnError("data.mymeteor.ie"), "");
        compare(Logic.dataApnError("three.co.uk_mms"), "");
        compare(Logic.dataApnError("Internet-2"), "");
        verify(Logic.dataApnError("my apn") !== "");
        verify(Logic.dataApnError("user@apn") !== "");
        verify(Logic.dataApnError("a".repeat(65)) !== "");
    }

    function test_pageRow() {
        compare(Logic.pageRow("scale"), "scale");
        compare(Logic.pageRow("/screentimeout"), "timeout");
        compare(Logic.pageRow("display"), "");
        compare(Logic.pageRow("wifi"), "");
    }

    function test_privacySwitch() {
        compare(Logic.privacySwitchCovers("silent"), []);
        compare(Logic.privacySwitchCovers("location,microphone"), ["microphone", "location"]);
        compare(Logic.privacySwitchToggled("microphone,camera,location", "camera"), "microphone,location");
        compare(Logic.privacySwitchToggled("location", "microphone"), "microphone,location");
        compare(Logic.privacySwitchToggled("microphone", "microphone"), "");
        compare(Logic.privacySwitchSummary("microphone,camera"), "Microphones · Cameras");
        compare(Logic.privacySwitchSummary(""), "Cuts nothing");
        compare(Logic.privacySwitchSummary("silent"), "Silent switch");
    }

    function test_assistKeyWithoutPilot() {
        compare(Logic.assistKeyChoices(true).map(a => a.id), ["camera", "language", "pilot", "pilot-voice", "none"]);
        compare(Logic.assistKeyChoices(false).map(a => a.id), ["camera", "language", "none"]);
        compare(Logic.assistKeyAction("pilot-voice", true), "pilot-voice");
        compare(Logic.assistKeyAction("pilot-voice", false), "none");
        compare(Logic.assistKeyAction("pilot", false), "none");
        compare(Logic.assistKeyAction("camera", false), "camera");
        compare(Logic.assistKeyAction("language", false), "language");
    }

    function test_pageFile() {
        compare(Logic.pageFile("wifi"), "WiFiPage.qml");
        compare(Logic.pageFile("/about"), "AboutPage.qml");
        compare(Logic.pageFile("Bluetooth"), "BluetoothPage.qml");
        compare(Logic.pageFile("display/brightness"), "DisplayPage.qml");
        compare(Logic.pageFile("scale"), "DisplayPage.qml");
        compare(Logic.pageFile("ambience"), "AmbiencePage.qml");
        compare(Logic.pageFile("wallpaper"), "AmbiencePage.qml");
        compare(Logic.pageFile("savednetworks"), "SavedNetworksPage.qml");
        compare(Logic.pageFile("apn"), "ApnPage.qml");
        compare(Logic.pageFile("timezone"), "TimeZonePage.qml");
        compare(Logic.pageFile("speedkeys"), "SpeedKeysPage.qml");
        compare(Logic.pageFile("nope"), "");
        compare(Logic.pageFile(""), "");
        compare(Logic.pageFile(undefined), "");
    }

    function test_fingers() {
        compare(Logic.fingers.length, 10);
        compare(Logic.fingerName("left-little-finger"), "Left little finger");
        compare(Logic.fingerName("toe"), "toe");
        compare(Logic.fingersLeft(["right-thumb", "left-thumb"])[0], "right-index-finger");
        compare(Logic.fingersLeft(Logic.fingers), []);
    }

    function test_enrollGuidance() {
        compare(Logic.enrollGuidance("", 0, 10, "press").title, "Touch the sensor");
        compare(Logic.enrollGuidance("", 0, 10, "swipe").title, "Swipe your finger");
        compare(Logic.enrollGuidance("enroll-stage-passed", 4, 10, "press").title, "Lift, then touch again");
        // A press sensor's second half is touched with the grip that will unlock.
        compare(Logic.enrollGuidance("enroll-stage-passed", 5, 10, "press").title, "Lift, then touch again");
        compare(Logic.enrollGuidance("enroll-stage-passed", 4, 10, "press").detail, "Move your finger a little each time");
        compare(Logic.enrollGuidance("enroll-stage-passed", 5, 10, "press").detail, "Hold the phone as you do to unlock, and move your thumb along the key a little each touch");
        // The last quarter takes in the tip, then each side.
        compare(Logic.enrollGuidance("enroll-stage-passed", 29, 40, "press").title, "Lift, then touch again");
        compare(Logic.enrollGuidance("enroll-stage-passed", 30, 40, "press").detail, "Touch with the tip of your finger");
        compare(Logic.enrollGuidance("enroll-stage-passed", 34, 40, "press").detail, "Roll your finger a little onto one side");
        compare(Logic.enrollGuidance("enroll-stage-passed", 39, 40, "press").detail, "Roll it a little onto the other side");
        compare(Logic.enrollGuidance("enroll-stage-passed", 39, 40, "press").title, "Now the edges");
        compare(Logic.enrollGuidance("enroll-stage-passed", 5, 10, "swipe").title, "Swipe again");
        compare(Logic.enrollGuidance("enroll-stage-passed", 9, 10, "swipe").title, "Swipe again");
        verify(!Logic.enrollGuidance("enroll-stage-passed", 1, 10, "press").retry);
        for (const result of ["enroll-retry-scan", "enroll-swipe-too-short", "enroll-finger-not-centered", "enroll-remove-and-retry"])
            verify(Logic.enrollGuidance(result, 1, 10, "press").retry, result);
        compare(Logic.enrollGuidance("enroll-finger-not-centered", 1, 10, "press").title, "Cover the sensor");
        compare(Logic.enrollGuidance("enroll-finger-not-centered", 1, 10, "swipe").title, "Off center");
    }

    function test_everyEntryHasAPage() {
        Logic.sections.forEach(section => section.entries.forEach(entry => {
                verify(entry.app || Logic.pageFile(entry.page) !== "", entry.title);
                verify(entry.icon.indexOf("image://theme/icon-m-") === 0, entry.title);
            }));
    }

    function test_search() {
        compare(Logic.search(""), []);
        compare(Logic.search("   "), []);
        compare(Logic.search("wifi").map(e => e.page), ["wifi"]);
        compare(Logic.search("PIN").map(e => e.page), ["security"]);
        compare(Logic.search("volume")[0].page, "sound");
        compare(Logic.search("volume")[0].section, "Device");
        compare(Logic.search("tiles")[0].section, "Device");
        compare(Logic.search("accounts")[0].section, "Security and accounts");
        compare(Logic.search("accounts").map(e => e.page), ["accounts", "security", "permissions", "adblock"]);
        compare(Logic.search("time zone").map(e => e.page), ["datetime"]);
        compare(Logic.search("terminal")[0].app, "terminal");
        compare(Logic.search("pilot")[0].page, "pilot");
        compare(Logic.search("ai").map(e => e.page), ["pilot"]);
        verify(Logic.search("assistant").some(e => e.page === "pilot"));
        compare(Logic.search("ad blocker")[0].page, "adblock");
        compare(Logic.search("trackers").map(e => e.page), ["adblock"]);
        compare(Logic.search("zzz"), []);
    }

    function test_wlanIcon() {
        compare(Logic.wlanIcon(0), "image://theme/icon-m-wlan-0");
        compare(Logic.wlanIcon(20), "image://theme/icon-m-wlan-1");
        compare(Logic.wlanIcon(50), "image://theme/icon-m-wlan-2");
        compare(Logic.wlanIcon(90), "image://theme/icon-m-wlan-3");
        compare(Logic.wlanIcon(150), "image://theme/icon-m-wlan-3");
        compare(Logic.wlanIcon(undefined), "image://theme/icon-m-wlan-0");
    }

    function test_signalQuality() {
        compare(Logic.signalQuality(80), "Excellent");
        compare(Logic.signalQuality(55), "Good");
        compare(Logic.signalQuality(30), "Fair");
        compare(Logic.signalQuality(5), "Weak");
    }

    function test_batteryStatus() {
        compare(Logic.batteryStatus(true, true, 0), "Charging");
        compare(Logic.batteryStatus(false, true, 0), "Charged");
        compare(Logic.batteryStatus(false, false, 0), "Discharging");
        compare(Logic.batteryStatus(false, false, 2 * 60 + 5), "2 h 5 min left");
        compare(Logic.batteryStatus(false, false, 40), "40 min left");
        compare(Logic.batteryStatus(false, false, 1296), "21 h 36 min left");
    }

    function test_networkSubtitle() {
        compare(Logic.networkSubtitle({
            ssid: "Cafe",
            strength: 55,
            security: "Open",
            secured: false
        }), "Open · Good signal");
        compare(Logic.networkSubtitle({
            ssid: "Home",
            strength: 80,
            security: "WPA2",
            secured: true,
            known: true
        }), "Saved · Secured · Excellent signal");
        compare(Logic.networkSubtitle({
            ssid: "Lab",
            strength: 10,
            security: "WPA3"
        }), "Secured · Weak signal");
    }

    function test_deviceIcon() {
        compare(Logic.deviceIcon("headphones"), "image://theme/icon-m-headphone");
        compare(Logic.deviceIcon(" Keyboard "), "image://theme/icon-m-keyboard");
        compare(Logic.deviceIcon("volume-2"), "image://theme/icon-m-speaker");
        compare(Logic.deviceIcon(""), "image://theme/icon-m-bluetooth");
        compare(Logic.deviceIcon(undefined), "image://theme/icon-m-bluetooth");
    }

    function test_summaries() {
        compare(Logic.wifiSummary(false, false, ""), "Off");
        compare(Logic.wifiSummary(true, false, ""), "On");
        compare(Logic.wifiSummary(true, true, "Home"), "Home");
        compare(Logic.bluetoothSummary(false, [
            {
                name: "Buds",
                connected: true
            }
        ]), "Off");
        compare(Logic.bluetoothSummary(true, []), "On");
        compare(Logic.bluetoothSummary(true, [
            {
                name: "A"
            },
            {
                alias: "Buds",
                name: "x",
                connected: true
            }
        ]), "Buds");
        compare(Logic.batterySummary(55, false), "55%");
        compare(Logic.batterySummary(55, true), "55% · charging");
        compare(Logic.batterySummary(-1, false), "Battery level unavailable");
        compare(Logic.batterySummary(undefined, false), "Battery level unavailable");
        compare(Logic.percent(0.456), 46);
        compare(Logic.percent(2), 100);
        compare(Logic.zoneCity("America/Port_of_Spain"), "Port of Spain");
        compare(Logic.zoneCity(""), "UTC");
    }

    function test_nightLight() {
        compare(Logic.nightLightKelvin(0), 4500);
        compare(Logic.nightLightKelvin(100), 2700);
        compare(Logic.nightLightKelvin(61), 3400);
        compare(Logic.nightLightKelvin(150), 2700);
        compare(Logic.nightLightWarmth(3400), 61);
        compare(Logic.nightLightWarmth(6500), 0);
        const t = Logic.timeOfDay(22 * 60 + 5);
        compare(t.getHours(), 22);
        compare(t.getMinutes(), 5);
    }

    function test_setMember() {
        compare(Logic.setMember(["a", "b"], "c", true), ["a", "b", "c"]);
        compare(Logic.setMember(["a", "b"], "a", true), ["b", "a"]);
        compare(Logic.setMember(["a", "b"], "a", false), ["b"]);
        compare(Logic.setMember(undefined, "a", true), ["a"]);
    }

    function test_nearestIndex() {
        const factors = Logic.scales.map(s => s.factor);
        compare(Logic.nearestIndex(factors, 1), 2);
        compare(Logic.nearestIndex(factors, 1.0999), 3);
        compare(Logic.nearestIndex(factors, 3), factors.length - 1);
    }

    function test_scaleDescriptionNamesTheDevicesDefault() {
        const at = f => Logic.scales.find(s => s.factor === f);
        compare(Logic.scaleDescription(at(1), 1), "Default");
        compare(Logic.scaleDescription(at(1.25), 1), "Large");
        compare(Logic.scaleDescription(at(1.25), 1.25), "Default");
        compare(Logic.scaleDescription(at(1), 1.25), "Medium");
        // A Repeater's modelData is a copy of the entry, not the entry.
        compare(Logic.scaleDescription(Object.assign({}, at(1)), 1), "Default");
    }
}
