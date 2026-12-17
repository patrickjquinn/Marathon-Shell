import QtQuick
import QtQuick.Window
import QtTest
import Sailfish.Silica 1.0 as Silica
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    id: tc

    name: "Nightshade"
    when: windowShown

    Window {
        width: 720
        height: 720
        visible: true

        MarathonNightshade {
            id: nightshade

            anchors.fill: parent
        }
    }

    function minuteNow(shift) {
        const now = new Date();
        return (now.getHours() * 60 + now.getMinutes() + shift + 1440) % 1440;
    }

    // Hours that hold now, from an hour ago to an hour on (across midnight
    // when now is near it).
    function inHours() {
        SettingsManagerCpp.nightshadeFrom = minuteNow(-60);
        SettingsManagerCpp.nightshadeTo = minuteNow(60);
    }

    function init() {
        Display.nightshade = false;
        Display.sleepScreen = false;
        Display.sleepScreenRedraws = 0;
        Display.screenOn = true;
        Display.offReasons = [];
        Power.isPluggedIn = true;
        Power.isCharging = true;
        Power.hasActiveCalls = false;
        AlarmManagerCpp.hasActiveAlarm = false;
        SessionStore.showLockScreen = false;
        SettingsManagerCpp.nightshadeEnabled = true;
        SettingsManagerCpp.nightshadeTint = "red";
        SettingsManagerCpp.nightshadeItems = ["clock", "battery", "weather", "notifications"];
        MMotion.reduceMotion = false;
        WeatherClient.forecast = WeatherClient.sample();
        NotificationService.unreadCount = 3;
        inHours();
    }

    function face() {
        let item = null;
        tryVerify(() => (item = findChild(nightshade, "nightshadeFace")) !== null);
        return item;
    }

    function test_offTheIdleTimerBlanks() {
        SettingsManagerCpp.nightshadeEnabled = false;
        nightshade.idle("idle timer");
        verify(!Display.nightshade);
        compare(Display.offReasons, ["idle timer"]);
    }

    // The panel wakes on the last frame drawn before it went off.
    function test_theLockScreenIsUpBeforeTheIdleBlank() {
        SettingsManagerCpp.nightshadeEnabled = false;
        let lockedAtOff = false;
        const watch = on => lockedAtOff = !on && SessionStore.showLockScreen;
        Display.screenStateChanged.connect(watch);
        nightshade.idle("idle timer");
        Display.screenStateChanged.disconnect(watch);
        verify(lockedAtOff, "the lock screen was up when the screen went off");
    }

    function test_onTheChargerAtNightItShows() {
        nightshade.idle("idle timer");
        verify(Display.nightshade);
        verify(Display.screenOn);
        verify(nightshade.visible);
        verify(SessionStore.showLockScreen, "the lock screen waits underneath");
        compare(Display.offReasons.length, 0);
    }

    function test_offTheChargerOrInACallItBlanks() {
        Power.isPluggedIn = false;
        nightshade.idle("idle timer");
        verify(!Display.nightshade);
        Display.screenOn = true;
        Power.isPluggedIn = true;
        Power.hasActiveCalls = true;
        nightshade.idle("idle timer");
        verify(!Display.nightshade);
        compare(Display.offReasons.length, 2);
    }

    function test_outsideItsHoursItBlanks() {
        SettingsManagerCpp.nightshadeFrom = minuteNow(60);
        SettingsManagerCpp.nightshadeTo = minuteNow(120);
        nightshade.idle("idle timer");
        verify(!Display.nightshade);
        compare(Display.offReasons.length, 1);
    }

    function test_unpluggingTurnsTheScreenOff() {
        nightshade.idle("idle timer");
        Power.isPluggedIn = false;
        verify(!Display.nightshade);
        verify(!Display.screenOn);
        compare(Display.offReasons, ["Nightshade unplugged"]);
    }

    function test_aCallOrAlarmBringsTheScreenBack() {
        nightshade.idle("idle timer");
        Power.hasActiveCalls = true;
        verify(!Display.nightshade);
        verify(Display.screenOn);
        Power.hasActiveCalls = false;
        nightshade.idle("idle timer");
        AlarmManagerCpp.hasActiveAlarm = true;
        verify(!Display.nightshade);
        verify(Display.screenOn);
    }

    function test_aTapLeavesForTheLockScreen() {
        nightshade.idle("idle timer");
        mouseClick(nightshade, 100, 100);
        verify(!Display.nightshade);
        verify(Display.screenOn);
        verify(!nightshade.visible);
    }

    function test_theHoursEndingTurnTheScreenOff() {
        nightshade.idle("idle timer");
        SettingsManagerCpp.nightshadeTo = minuteNow(-30);
        nightshade.tick();
        verify(!Display.nightshade);
        compare(Display.offReasons, ["Nightshade's hours are over"]);
    }

    function test_theScreenGoingOffEndsIt() {
        nightshade.idle("idle timer");
        Display.turnScreenOff("power key");
        verify(!Display.nightshade);
    }

    function test_theChosenTint() {
        nightshade.idle("idle timer");
        const clock = findChild(face(), "nightshadeClock");
        compare(clock.color, MColors.nightshadeTints.red);
        SettingsManagerCpp.nightshadeTint = "amber";
        compare(clock.color, MColors.nightshadeTints.amber);
        SettingsManagerCpp.nightshadeTint = "green";
        compare(clock.color, MColors.nightshadeTints.green);
        compare(findChild(face(), "nightshadeBattery").children[1].color, MColors.nightshadeTints.green);
    }

    function test_theChosenItems() {
        nightshade.idle("idle timer");
        const f = face();
        verify(findChild(f, "nightshadeClock").visible);
        verify(findChild(f, "nightshadeBattery").visible);
        verify(findChild(f, "nightshadeWeather").visible);
        verify(findChild(f, "nightshadeNotifications").visible);
        compare(findChild(f, "nightshadeBattery").children[1].text, "82%");

        SettingsManagerCpp.nightshadeItems = ["battery"];
        verify(!findChild(f, "nightshadeClock").visible);
        verify(findChild(f, "nightshadeBattery").visible);
        verify(!findChild(f, "nightshadeWeather").visible);
        verify(!findChild(f, "nightshadeNotifications").visible);
    }

    function test_noUnreadNoCount() {
        NotificationService.unreadCount = 0;
        nightshade.idle("idle timer");
        verify(!findChild(face(), "nightshadeNotifications").visible);
    }

    // E-paper's sleep screen: the same items, ink on paper, with the date
    // and without the drift, as the panel keeps it with the display off.
    function test_theSleepScreenIsInkOnPaper() {
        Display.sleepScreen = true;
        verify(nightshade.visible);
        const f = face();
        compare(findChild(nightshade, "nightshadeBackground").color, MColors.sleepScreenPaper);
        compare(findChild(f, "nightshadeClock").color, MColors.sleepScreenInk);
        verify(findChild(f, "nightshadeDate").visible);
        compare(findChild(f, "nightshadeDate").text, SystemStatusStore.dateString);
        compare(findChild(f, "nightshadeBattery").children[1].color, MColors.sleepScreenInk);
        verify(findChild(f, "nightshadeNotifications").visible);
        nightshade.step = 3;
        compare(f.x, Math.round((nightshade.width - f.width) / 2));
        compare(f.y, Math.round((nightshade.height - f.height) / 2));
    }

    // Minutes from now, at `minute` past the hour.
    function at(ahead, minute) {
        const t = new Date(Date.now() + ahead * 60000);
        t.setMinutes(minute, 0, 0);
        return t;
    }

    // With the screen off, the minute's turn puts the sleep screen on the
    // panel, and what else changed rides along; with it on, the panel draws
    // it anyway.
    function test_theSleepScreenRedrawsOnTheMinute() {
        Display.sleepScreen = true;
        face();
        SystemStatusStore.currentTime = new Date();
        compare(Display.sleepScreenRedraws, 0);
        Display.screenOn = false;
        Power.batteryLevel = 81;
        Power.isCharging = false;
        NotificationService.unreadCount = 4;
        WeatherClient.forecast = ({});
        compare(Display.sleepScreenRedraws, 0);
        SystemStatusStore.currentTime = at(1, 1);
        compare(Display.sleepScreenRedraws, 1);
        Power.batteryLevel = 82;
    }

    // An hour untouched, only every fifth minute.
    function test_anHourAsleepItRedrawsEveryFiveMinutes() {
        Display.sleepScreen = true;
        face();
        Display.screenOn = false;
        SystemStatusStore.currentTime = at(30, 7);
        compare(Display.sleepScreenRedraws, 1);
        SystemStatusStore.currentTime = at(180, 7);
        compare(Display.sleepScreenRedraws, 1);
        SystemStatusStore.currentTime = at(180, 10);
        compare(Display.sleepScreenRedraws, 2);
        SystemStatusStore.currentTime = at(180, 13);
        compare(Display.sleepScreenRedraws, 2);
        SystemStatusStore.currentTime = at(180, 15);
        compare(Display.sleepScreenRedraws, 3);

        Display.turnScreenOn("power key");
        Display.sleepScreen = true;
        Display.screenOn = false;
        SystemStatusStore.currentTime = at(30, 7);
        compare(Display.sleepScreenRedraws, 4, "a wake starts the hour again");
        SystemStatusStore.currentTime = new Date();
    }

    // Larger on e-paper, where the panel is read at arm's length.
    function test_theSleepScreenIsLarger() {
        nightshade.idle("idle timer");
        let f = face();
        const clock = findChild(f, "nightshadeClock").font.pixelSize;
        const battery = findChild(f, "nightshadeBattery").children[1].font.pixelSize;
        Display.nightshade = false;
        Display.sleepScreen = true;
        f = face();
        verify(findChild(f, "nightshadeClock").font.pixelSize > clock);
        compare(findChild(f, "nightshadeBattery").children[1].font.pixelSize, nightshade.textSize);
        verify(findChild(f, "nightshadeBattery").children[1].font.pixelSize > battery);
        compare(findChild(f, "nightshadeDate").font.pixelSize, nightshade.textSize);
        verify(nightshade.textSize > Silica.Theme.fontSizeExtraLarge);
    }

    function test_theBedsideClockHasNoDate() {
        nightshade.idle("idle timer");
        verify(!findChild(face(), "nightshadeDate").visible);
    }

    function test_aTapOnTheSleepScreenWakes() {
        Display.sleepScreen = true;
        face();
        mouseClick(nightshade, 100, 100);
        verify(!Display.sleepScreen);
        verify(Display.screenOn);
        verify(!nightshade.visible);
    }

    // Asleep, the minute's tick is not Nightshade's: it turns nothing off.
    function test_theSleepScreenIgnoresNightshadesHours() {
        Display.sleepScreen = true;
        SettingsManagerCpp.nightshadeTo = minuteNow(-30);
        SystemStatusStore.currentTimeChanged();
        Power.isPluggedIn = false;
        compare(Display.offReasons, []);
    }

    function test_theFaceDriftsEachStep() {
        nightshade.idle("idle timer");
        const f = face();
        nightshade.step = 0;
        tryCompare(f, "x", Math.round((nightshade.width - f.width) / 2));
        const x0 = f.x;
        const y0 = f.y;
        nightshade.step = 1;
        tryCompare(f, "x", x0 + nightshade.drift);
        compare(f.y, y0);
        nightshade.step = 2;
        tryCompare(f, "y", y0 + nightshade.drift);
    }

    function test_theFaceGlidesUnlessMotionIsReduced() {
        MMotion.durations = {
            "panel": 1000
        };
        nightshade.idle("idle timer");
        const f = face();
        nightshade.step = 0;
        tryCompare(f, "x", Math.round((nightshade.width - f.width) / 2));
        const x0 = f.x;
        nightshade.step = 1;
        verify(f.x < x0 + nightshade.drift, "it glides");
        tryCompare(f, "x", x0 + nightshade.drift, 3000);

        MMotion.reduceMotion = true;
        nightshade.step = 5;
        compare(f.x, x0 - nightshade.drift, "it jumps");
        MMotion.durations = {};
    }
}
