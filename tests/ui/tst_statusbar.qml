import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    name: "StatusBar"
    when: windowShown

    Window {
        width: 1032
        height: 80
        visible: true

        MarathonStatusBar {
            id: bar

            width: 1032
        }
    }

    function cleanup() {
        Constants.displayCutout = Qt.rect(0, 0, 0, 0);
        SystemStatusStore.isAirplaneMode = false;
        SystemStatusStore.isDndMode = false;
        SystemStatusStore.isBluetoothOn = false;
        SystemStatusStore.isWifiOn = false;
        SystemStatusStore.dataType = "";
        SystemStatusStore.ethernetConnected = false;
        SystemStatusStore.isPluggedIn = false;
        SystemStatusStore.batteryLevel = 82;
        AudioManagerCpp.output = "";
        Privacy.blocked = [];
        Power.isPowerSaveMode = false;
        Power.powerProfile = "balanced";
        KeyboardModifiers.shift = KeyboardModifiers.Off;
        KeyboardModifiers.alt = KeyboardModifiers.Off;
    }

    function allModesOn() {
        SystemStatusStore.isAirplaneMode = true;
        SystemStatusStore.isDndMode = true;
        SystemStatusStore.isBluetoothOn = true;
        AudioManagerCpp.output = "wired";
        Privacy.blocked = ["camera"];
    }

    function allRadiosOn() {
        SystemStatusStore.isWifiOn = true;
        SystemStatusStore.dataType = "5G";
        SystemStatusStore.ethernetConnected = true;
    }

    function test_clockCentredWithoutCutout() {
        const clock = findChild(bar, "statusClock");
        const battery = findChild(bar, "statusBattery");
        verify(!bar.aroundCutout);
        fuzzyCompare(clock.x + clock.width / 2, bar.width / 2, 1);
        verify(battery.x < clock.x);
    }

    function test_clockAndIndicatorsClearTheCutout() {
        Constants.displayCutout = Qt.rect(310, 0, 414, 66);
        verify(bar.aroundCutout);
        const clock = findChild(bar, "statusClock");
        const battery = findChild(bar, "statusBattery");
        const radios = findChild(bar, "statusRadios");
        verify(clock.width > 0);
        verify(clock.x + clock.width <= 310, "clock ends at " + (clock.x + clock.width));
        verify(radios.x >= 724, "radios start at " + radios.x);
        verify(battery.x >= radios.x + radios.width, "battery sits right of the radios");
        verify(battery.x + battery.width <= bar.width);
    }

    function test_nothingReachesTheCutout() {
        Constants.displayCutout = Qt.rect(310, 0, 414, 66);
        allModesOn();
        allRadiosOn();
        SystemStatusStore.isPluggedIn = true;
        SystemStatusStore.batteryLevel = 100;
        waitForRendering(bar);
        const modes = findChild(bar, "statusModes");
        const radios = findChild(bar, "statusRadios");
        const clock = findChild(bar, "statusClock");
        verify(modes.width > 0, "some modes are shown");
        verify(modes.x >= clock.x + clock.width, "modes follow the clock");
        verify(modes.x + modes.width <= 310, "modes end at " + (modes.x + modes.width));
        verify(radios.x >= 724, "radios start at " + radios.x);
    }

    function test_whatDoesNotFitBesideAWideNotchIsDropped() {
        Constants.displayCutout = Qt.rect(200, 0, 632, 66);
        allModesOn();
        allRadiosOn();
        waitForRendering(bar);
        const modes = findChild(bar, "statusModes");
        const radios = findChild(bar, "statusRadios");
        verify(bar.shownModes.length > 0 && bar.shownModes.length < bar.modes.length);
        compare(bar.shownModes[0].glyph, "headphones");
        verify(modes.x + modes.width <= 200, "modes end at " + (modes.x + modes.width));
        verify(!bar.showCable, "the wired link gives way first");
        verify(radios.x >= 832, "radios start at " + radios.x);
    }

    function test_withoutACutoutModesSitBeforeTheRadios() {
        allModesOn();
        SystemStatusStore.isWifiOn = true;
        waitForRendering(bar);
        const modes = findChild(bar, "statusModes");
        const radios = findChild(bar, "statusRadios");
        compare(bar.shownModes.length, bar.modes.length);
        verify(modes.x + modes.width <= radios.x);
    }

    function test_aTappedShiftOrAltShowsFirst() {
        allModesOn();
        compare(bar.modes[0].glyph, "headphones");
        KeyboardModifiers.alt = KeyboardModifiers.Latched;
        compare(bar.modes[0].glyph, "option");
        verify(!bar.modes[0].locked);
        KeyboardModifiers.shift = KeyboardModifiers.Locked;
        compare(bar.modes[0].glyph, "arrow-fat-line-up");
        verify(bar.modes[0].locked);
        compare(bar.modes[1].glyph, "option");
        KeyboardModifiers.shift = KeyboardModifiers.Latched;
        compare(bar.modes[0].glyph, "arrow-fat-up");
        KeyboardModifiers.alt = KeyboardModifiers.Locked;
        compare(bar.modes[1].label, "Alt locked");
        KeyboardModifiers.shift = KeyboardModifiers.Off;
        KeyboardModifiers.alt = KeyboardModifiers.Off;
        compare(bar.modes[0].glyph, "headphones");
    }

    function test_oneBatteryGlyphCarriesTheStates() {
        const glyph = findChild(bar, "batteryGlyph");
        compare(glyph.fillColor, glyph.color);
        Power.isPowerSaveMode = true;
        compare(glyph.mode, "power-saver");
        compare(glyph.fillColor, MColors.batterySaver);
        Power.isPowerSaveMode = false;
        Power.powerProfile = "performance";
        compare(glyph.fillColor, MColors.batteryPerformance);
        Power.powerProfile = "balanced";
        SystemStatusStore.batteryLevel = 12;
        compare(glyph.fillColor, MColors.error);
        SystemStatusStore.isPluggedIn = true;
        verify(glyph.charging);
        compare(glyph.fillColor, glyph.color);
        verify(glyph.Accessible.name.indexOf("charging") > 0);
    }

    function test_noBandWithoutACutout() {
        verify(!findChild(bar, "cutoutBand").visible);
    }

    function test_aCutoutSitsInABlackBand() {
        Constants.displayCutout = Qt.rect(310, 0, 414, 66);
        const band = findChild(bar, "cutoutBand");
        verify(band.visible);
        compare(band.height, bar.height);
        const image = grabImage(bar);
        compare(image.pixel(bar.width / 2, bar.height / 2), Qt.color("#000000"));
    }

    function test_offCentreCutoutKeepsTheLayout() {
        Constants.displayCutout = Qt.rect(40, 0, 60, 60);
        verify(!bar.aroundCutout);
        const clock = findChild(bar, "statusClock");
        fuzzyCompare(clock.x + clock.width / 2, bar.width / 2, 1);
    }
}
