import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import ".."

TestCase {
    id: testCase

    name: "DevicePages"
    when: windowShown
    visible: true
    width: 540
    height: 1140

    Component {
        id: appComponent

        SettingsApp {
            width: 540
            height: 1140
        }
    }

    function init() {
        Settings.reset();
        Display.reset();
        Haptics.reset();
        Modem.reset();
        Audio.reset();
        Power.reset();
        KeyboardSettingsStore.reset();
        SettingsController.reset();
    }

    function open(name) {
        const app = createTemporaryObject(appComponent, testCase);
        tryVerify(() => app.pageStack.currentPage !== null);
        verify(app.openPage(name, PageStackAction.Immediate));
        const page = app.pageStack.currentPage;
        tryCompare(page, "status", PageStatus.Active);
        return {
            app: app,
            page: page
        };
    }

    function child(parent, name) {
        let item = null;
        tryVerify(() => (item = findChild(parent, name)) !== null, 3000, name);
        return item;
    }

    function pushed(app, from) {
        tryVerify(() => app.pageStack.currentPage !== from && app.pageStack.currentPage.status === PageStatus.Active, 3000);
        return app.pageStack.currentPage;
    }

    // Picks a ComboBox entry the way a tap on its menu item does.
    function pick(combo, index) {
        let n = 0;
        let found = null;
        combo.menu._foreachMenuItem(function (item) {
            if (n++ === index)
                found = item;
            return found === null;
        });
        verify(found !== null);
        found.clicked();
    }

    function menuText(combo, index) {
        let n = 0;
        let text = null;
        combo.menu._foreachMenuItem(function (item) {
            if (n++ === index)
                text = item.text;
            return text === null;
        });
        return text;
    }

    function test_display() {
        const s = open("display");
        const slider = child(s.page, "brightnessSlider");
        compare(slider.value, 50);
        Display.brightness = 0.8;
        compare(slider.value, 80);
        s.page.setBrightness(25);
        compare(Display.brightness, 0.25);

        child(s.page, "autoBrightnessSwitch").clicked(null);
        verify(Display.autoBrightnessEnabled);
        verify(child(s.page, "rotationSwitch").checked);
        child(s.page, "rotationSwitch").clicked(null);
        verify(Display.rotationLocked);
        verify(!child(s.page, "rotationSwitch").checked);
        child(s.page, "reduceMotionSwitch").clicked(null);
        verify(Settings.reduceMotion);

        const timeout = child(s.page, "timeoutCombo");
        compare(timeout.currentIndex, 1);
        pick(timeout, 3);
        compare(Settings.screenTimeout, 300000);
        Settings.screenTimeout = 30000;
        compare(timeout.currentIndex, 0);

        const scale = child(s.page, "scaleCombo");
        compare(scale.currentIndex, 2);
        compare(menuText(scale, 2), "100% · Default");
        Settings.defaultUserScaleFactor = 1.25;
        compare(menuText(scale, 2), "100% · Medium");
        compare(menuText(scale, 4), "125% · Default");
        pick(scale, 4);
        compare(Settings.userScaleFactor, 1.25);

        compare(findChild(s.page, "clockCombo"), null);

        compare(findChild(s.page, "wallpaperButton"), null);
    }

    // A drag along a slider's groove, as a finger does it.
    function drag(slider, from, to) {
        const x = f => slider.leftMargin + f * slider._grooveWidth;
        const y = slider.height / 2;
        waitForRendering(slider);
        mousePress(slider, x(from), y);
        wait(20);
        for (let i = 1; i <= 10; ++i) {
            mouseMove(slider, x(from + (to - from) * i / 10), y);
            wait(20);
        }
        mouseRelease(slider, x(to), y);
        wait(20);
    }

    // A slider the user has dragged still follows the system: the volume
    // keys, Quick Settings, automatic brightness.
    function test_slidersFollowTheSystemAfterADrag() {
        let s = open("display");
        const brightness = child(s.page, "brightnessSlider");
        drag(brightness, 0.2, 0.7);
        verify(Display.brightness > 0.6, "dragged to " + Display.brightness);
        Display.brightness = 0.1;
        compare(brightness.value, 10);
        child(s.page, "nightLightSwitch").clicked(null);
        const warmth = child(s.page, "nightLightWarmth");
        drag(warmth, 0.2, 0.7);
        Display.nightLightTemperature = 2700;
        compare(warmth.value, 100);

        s = open("sound");
        const volume = child(s.page, "volumeSlider");
        drag(volume, 0.2, 0.7);
        verify(Audio.volume > 0.6, "dragged to " + Audio.volume);
        Audio.volume = 0.1;
        compare(volume.value, 10);
        Audio.streams.append({
            streamId: 7,
            appName: "Music",
            volume: 0.5,
            muted: false
        });
        const stream = child(s.page, "streamVolumeSlider");
        let flick = stream.parent;
        while (flick.contentY === undefined)
            flick = flick.parent;
        waitForRendering(s.page);
        flick.contentY = flick.contentHeight - flick.height;
        drag(stream, 0.2, 0.7);
        verify(Audio.streams.get(0).volume > 0.6, "dragged to " + Audio.streams.get(0).volume);
        Audio.streams.setProperty(0, "volume", 0.1);
        compare(stream.value, 10);
    }

    function test_nightLight() {
        const s = open("display");
        verify(!child(s.page, "nightLightWarmth").enabled);
        child(s.page, "nightLightSwitch").clicked(null);
        verify(Display.nightLightEnabled);
        verify(child(s.page, "nightLightWarmth").enabled);

        const warmth = child(s.page, "nightLightWarmth");
        compare(warmth.value, 61);
        Display.nightLightTemperature = 2700;
        compare(warmth.value, 100);

        const from = child(s.page, "nightLightFrom");
        verify(!from.visible);
        const schedule = child(s.page, "nightLightSchedule");
        pick(schedule, 2);
        compare(Display.nightLightSchedule, "custom");
        verify(from.visible);
        verify(child(s.page, "nightLightTo").visible);

        Display.setNightLightTimes(21 * 60 + 30, 6 * 60);
        child(s.page, "nightLightTo").clicked(null);
        const dialog = pushed(s.app, s.page);
        compare(dialog.hour, 6);
        compare(dialog.minute, 0);
        Display.nightLightFrom = 0;
        dialog.accept();
        tryCompare(Display, "nightLightTo", 6 * 60);
        compare(Display.nightLightFrom, 0);
        tryCompare(s.page, "status", PageStatus.Active);

        pick(schedule, 1);
        compare(Display.nightLightSchedule, "sunset");
        verify(!from.visible);
    }

    // On a schedule Night light is off between its hours; its warmth stays settable.
    function test_nightLightWarmthOnSchedule() {
        const s = open("display");
        const warmth = child(s.page, "nightLightWarmth");
        verify(!warmth.enabled);
        pick(child(s.page, "nightLightSchedule"), 1);
        compare(Display.nightLightSchedule, "sunset");
        verify(!Display.nightLightEnabled);
        verify(warmth.enabled);
        compare(warmth.label, "Warmth");
    }

    // A warm front light: the same warmth, as a share of the warm LEDs.
    function test_nightLightWarmLight() {
        const s = open("display");
        const warmth = child(s.page, "nightLightWarmth");
        compare(warmth.valueText, "3400 K");
        Display.warmLightAvailable = true;
        compare(warmth.valueText, "61%");
        verify(child(s.page, "nightLightSwitch").description.indexOf("front light") >= 0);
    }

    function test_doubleTapToWake() {
        const s = open("display");
        const tap = child(s.page, "doubleTapSwitch");
        verify(tap.visible);
        verify(tap.checked);
        tap.clicked(null);
        verify(!Settings.doubleTapToWake);
        Power.hasTapToWake = false;
        verify(!tap.visible);
        Power.hasTapToWake = true;
    }

    function test_nightshade() {
        const s = open("display");
        const from = child(s.page, "nightshadeFrom");
        const tint = child(s.page, "nightshadeTint");
        verify(!from.visible);
        verify(!tint.visible);
        compare(findChild(s.page, "nightshade-clock"), null);

        child(s.page, "nightshadeSwitch").clicked(null);
        verify(Settings.nightshadeEnabled);
        verify(from.visible);
        verify(child(s.page, "nightshadeTo").visible);

        from.clicked(null);
        const dialog = pushed(s.app, s.page);
        compare(dialog.hour, 22);
        compare(dialog.minute, 0);
        Settings.nightshadeFrom = 0;
        dialog.accept();
        tryCompare(Settings, "nightshadeFrom", 22 * 60);
        compare(Settings.nightshadeTo, 7 * 60);
        tryCompare(s.page, "status", PageStatus.Active);

        compare(tint.currentIndex, 0);
        pick(tint, 1);
        compare(Settings.nightshadeTint, "amber");
        Settings.nightshadeTint = "green";
        compare(tint.currentIndex, 2);

        const weather = child(s.page, "nightshade-weather");
        verify(weather.checked);
        weather.clicked(null);
        compare(Settings.nightshadeItems, ["clock", "battery", "notifications"]);
        verify(!weather.checked);
        weather.clicked(null);
        compare(Settings.nightshadeItems, ["clock", "battery", "weather", "notifications"]);
    }

    function test_displayHidesAbsentSensors() {
        Display.lightSensorAvailable = false;
        Display.rotationAvailable = false;
        const s = open("display");
        verify(!child(s.page, "autoBrightnessSwitch").visible);
        verify(!child(s.page, "rotationSwitch").visible);
        verify(child(s.page, "reduceMotionSwitch").visible);
        verify(!child(s.page, "restingRefreshCombo").visible);
        verify(!child(s.page, "autoClearSwitch").visible);
        verify(!child(s.page, "fullRefreshButton").visible);
    }

    // An e-paper panel's refresh: where it rests, automatic clears and a
    // clear now. Reduce motion has nothing to reduce there.
    function test_displayEpaper() {
        Display.refreshControls = true;
        const s = open("display");
        verify(!child(s.page, "reduceMotionSwitch").visible);
        const resting = child(s.page, "restingRefreshCombo");
        verify(resting.visible);
        compare(resting.currentIndex, 0);
        pick(resting, 1);
        compare(Display.restingRefreshMode, "text");
        Display.restingRefreshMode = "quality";
        compare(resting.currentIndex, 0);

        const autoClear = child(s.page, "autoClearSwitch");
        verify(autoClear.checked);
        autoClear.clicked(null);
        verify(!Display.autoClear);
        verify(!autoClear.checked);

        child(s.page, "fullRefreshButton").clicked(null);
        compare(Display.fullRefreshes, 1);
    }

    function test_noModemNoRingtone() {
        Modem.available = false;
        const page = open("sound").page;
        verify(!child(page, "ringtoneButton").visible);
        verify(child(page, "notificationSoundButton").visible);
    }

    function test_noVibrator() {
        Haptics.available = false;
        verify(!child(open("sound").page, "vibrationSwitch").visible);
        verify(!child(open("keyboard").page, "hapticSwitch").visible);
    }

    function test_swipeTypingCanBeTurnedOff() {
        const swipe = child(open("keyboard").page, "swipeTypingSwitch");
        verify(swipe.checked);
        swipe.clicked(null);
        verify(!KeyboardSettingsStore.swipeTypingEnabled);
        verify(!swipe.checked);
    }

    function test_ambience() {
        const page = open("ambience").page;
        const grid = child(page, "ambienceGrid");
        compare(grid.count, 2);
        verify(!child(page, "placeholder").enabled);
        verify(child(page, "ambience-Slate Aurora").current);
        const dawn = child(page, "ambience-Dawn");
        verify(!dawn.current);
        dawn.clicked(null);
        compare(Settings.wallpaperPath, "file:///wallpapers/dawn.svg");
        verify(dawn.current);
    }

    function test_theBackCoverBringsAnAmbience() {
        const sw = child(open("ambience").page, "coverSwitch");
        verify(!sw.visible);
        Settings.coverName = "Inari Blue";
        verify(sw.visible && sw.checked);
        verify(sw.description.startsWith("Inari Blue"));
        sw.clicked(null);
        verify(!Settings.followCover && !sw.checked);
    }

    function test_notificationLight() {
        const button = child(open("notifications").page, "lightButton");
        verify(button.visible);
        Settings.hasNotificationLight = false;
        verify(!button.visible);
        AndroidApps.apps = [
            {
                "id": "deckard.com.example.chat",
                "name": "Aardvark chat"
            }
        ];
        const page = open("notificationlight").page;
        const list = child(page, "appList");
        const count = list.count;
        verify(count > 1);
        const chat = child(page, "light-deckard.com.example.chat");
        verify(chat.checked);
        chat.clicked(null);
        compare(Settings.unlitApps, ["deckard.com.example.chat"]);
        verify(!chat.checked);
        chat.clicked(null);
        compare(Settings.unlitApps, []);
        child(page, "lightSwitch").clicked(null);
        verify(!Settings.notificationLight);
        compare(list.count, 0);
    }

    function test_sounds() {
        const s = open("sound");
        const volume = child(s.page, "volumeSlider");
        compare(volume.value, 40);
        s.page.setVolume(70);
        compare(Audio.volume, 0.7);
        const muteSwitch = child(s.page, "muteSwitch");
        verify(!muteSwitch.checked);
        muteSwitch.clicked(null);
        verify(Audio.muted);
        verify(muteSwitch.checked);
        compare(volume.valueText, "Muted");
        muteSwitch.clicked(null);
        verify(!Audio.muted);
        compare(child(s.page, "ringtoneButton").value, "Classic");

        // The tones' own levels, apart from the media volume.
        compare(child(s.page, "alarmVolumeSlider").value, 90);
        compare(child(s.page, "notificationVolumeSlider").value, 70);
        s.page.setToneVolume("alarmVolume", 15);
        compare(Settings.alarmVolume, 0.15);
        compare(child(s.page, "alarmVolumeSlider").value, 15);
        s.page.setToneVolume("ringtoneVolume", 120);
        compare(Settings.ringtoneVolume, 1);
        const vibration = child(s.page, "vibrationSwitch");
        verify(vibration.checked);
        vibration.clicked(null);
        verify(!Settings.vibrationEnabled);
        verify(!vibration.checked);

        Audio.streams.append({
            streamId: 7,
            appName: "Music",
            volume: 0.5,
            muted: false
        });
        const mute = child(s.page, "muteButton");
        mute.clicked(null);
        verify(Audio.streams.get(0).muted);

        child(s.page, "ringtoneButton").clicked(null);
        const picker = pushed(s.app, s.page);
        compare(child(picker, "soundList").count, 2);
        child(picker, "sound-Bright").clicked(null);
        compare(Settings.ringtone, "/sounds/ring_bright.wav");
        compare(Audio.previewed, ["/sounds/ring_bright.wav"]);
        verify(child(picker, "sound-Bright").selected);
    }

    function test_alarmSoundPicker() {
        const s = open("sound");
        child(s.page, "alarmSoundButton").clicked(null);
        const picker = pushed(s.app, s.page);
        compare(picker.title, "Alarm sound");
        child(picker, "sound-Bell").clicked(null);
        compare(Settings.alarmSound, "/sounds/alarm_bell.wav");
        compare(Settings.ringtone, "/sounds/ring_classic.wav");
    }

    function test_timerSoundPicker() {
        const s = open("sound");
        compare(child(s.page, "timerSoundButton").value, "Hourglass");
        child(s.page, "timerSoundButton").clicked(null);
        const picker = pushed(s.app, s.page);
        compare(picker.title, "Timer sound");
        compare(child(picker, "soundList").count, 2);
        child(picker, "sound-Finish").clicked(null);
        compare(Settings.timerSound, "/sounds/timer_finish.ogg");
        compare(Settings.alarmSound, "/sounds/alarm_dawn.wav");
    }

    function test_notifications() {
        const s = open("notifications");
        child(s.page, "dndSwitch").clicked(null);
        verify(Settings.dndEnabled);
        verify(Audio.doNotDisturb);
        child(s.page, "lockScreenSwitch").clicked(null);
        verify(!Settings.showNotificationsOnLockScreen);
        compare(child(s.page, "appSwitches").count, 2);
        const weather = child(s.page, "notify-weather");
        verify(!weather.checked);
        weather.clicked(null);
        compare(SettingsController.calls, [["notify", "weather", true]]);
        verify(child(s.page, "notify-weather").checked);
        child(s.page, "soundButton").clicked(null);
        const picker = pushed(s.app, s.page);
        compare(picker.soundType, "notification");
        child(picker, "sound-Pop").clicked(null);
        compare(Settings.notificationSound, "/sounds/pop.wav");
    }

    function test_dateTime() {
        const s = open("datetime");
        const clock = child(s.page, "clockSwitch");
        verify(clock.checked);
        clock.clicked(null);
        compare(Settings.timeFormat, "12h");
        const units = child(s.page, "unitsCombo");
        compare(units.currentIndex, 0);
        pick(units, 1);
        compare(Settings.units, "metric");
        compare(units.description, "°C, km/h and mm");
        compare(child(s.page, "zoneButton").value, "London (UTC+00:00)");
        child(s.page, "zoneButton").clicked(null);
        const zones = pushed(s.app, s.page);
        const list = child(zones, "zoneList");
        compare(list.count, 3);
        child(zones, "searchField").text = "new";
        compare(list.count, 1);
        child(zones, "searchField").text = "zzz";
        verify(child(zones, "placeholder").enabled);
        child(zones, "searchField").text = "ber";
        child(zones, "zone-Europe/Berlin").clicked(null);
        compare(Settings.timeZone, "Europe/Berlin");
        tryVerify(() => s.app.pageStack.currentPage === s.page);
        compare(child(s.page, "zoneButton").value, "Berlin (UTC+01:00)");
    }

    function test_automaticTimeZone() {
        const s = open("datetime");
        const auto = child(s.page, "automaticZoneSwitch");
        verify(auto.checked);
        verify(!child(s.page, "zoneButton").enabled);
        auto.clicked(null);
        verify(!Settings.automaticTimeZone);
        verify(!auto.checked);
        verify(child(s.page, "zoneButton").enabled);
        auto.clicked(null);
        verify(Settings.automaticTimeZone);
    }

    function test_timeZoneSearchTakesKeys() {
        const s = open("datetime");
        child(s.page, "zoneButton").clicked(null);
        const zones = pushed(s.app, s.page);
        const field = child(zones, "searchField");
        const list = child(zones, "zoneList");
        mouseClick(field);
        keyClick(Qt.Key_B);
        keyClick(Qt.Key_E);
        keyClick(Qt.Key_R);
        compare(field.text, "ber");
        compare(list.count, 1);
        verify(field.activeFocus);
    }

    function test_automaticAndManualTime() {
        const s = open("datetime");
        const auto = child(s.page, "automaticSwitch");
        verify(auto.checked);
        verify(!child(s.page, "timeButton").enabled);
        verify(!child(s.page, "dateButton").enabled);
        auto.clicked(null);
        verify(!Settings.automaticTime);
        verify(child(s.page, "timeButton").enabled);
        child(s.page, "timeButton").clicked(null);
        const picker = pushed(s.app, s.page);
        compare(picker.hour, s.page.now.getHours());
        picker.reject();
        tryVerify(() => s.app.pageStack.currentPage === s.page && s.page.status === PageStatus.Active);
        compare(Settings.systemTimes.length, 0);
        const wanted = new Date();
        wanted.setHours(7, 45, 0, 0);
        s.page.setClock(wanted);
        compare(Settings.systemTimes.length, 1);
        const set = new Date(Settings.systemTimes[0]);
        compare(set.getHours(), 7);
        compare(set.getMinutes(), 45);
        compare(child(s.page, "timeButton").value, "07:45");
        Settings.dateTimeChangeFailed("denied");
        verify(Math.abs(s.page.now.getTime() - Date.now()) < 5000);
    }

    function test_battery() {
        const s = open("battery");
        compare(child(s.page, "levelLabel").text, "80%");
        compare(child(s.page, "statusLabel").text, "Discharging");
        compare(child(s.page, "voltageItem").value, "3.87 V");
        compare(child(s.page, "currentItem").label, "Current");
        compare(child(s.page, "currentItem").value, "173 mA");
        compare(child(s.page, "powerItem").value, "0.67 W");
        verify(!child(s.page, "temperatureItem").visible);
        Power.isCharging = true;
        compare(child(s.page, "statusLabel").text, "Charging");
        compare(child(s.page, "currentItem").label, "Charging current");
        compare(findChild(s.page, "saverSwitch"), null);
        const profile = child(s.page, "profileCombo");
        compare(profile.currentIndex, 1);
        pick(profile, 2);
        verify(Power.isPowerSaveMode);
        compare(profile.currentIndex, 2);
        pick(profile, 0);
        verify(!Power.isPowerSaveMode);
        compare(Power.powerProfile, "performance");
        compare(profile.currentIndex, 0);
        Power.setPowerSaveMode(true);
        compare(profile.currentIndex, 2);
        Power.powerProfilesSupported = false;
        verify(!profile.visible);
    }

    function test_unknownBatteryLevel() {
        Power.batteryLevel = -1;
        const s = open("battery");
        compare(child(s.page, "levelLabel").text, "Battery level unavailable");
        compare(child(s.page, "statusLabel").visible, Power.isCharging || Power.isPluggedIn);
    }

    function test_storage() {
        const s = open("storage");
        compare(child(s.page, "usageBar").value, 0.625);
        compare(child(s.page, "usedItem").value, "40.0 GB");
        compare(child(s.page, "availableItem").value, "24.0 GB");
        compare(child(s.page, "totalItem").value, "64.0 GB");
    }

    function test_keyboard() {
        const s = open("keyboard");
        const language = child(s.page, "languageCombo");
        compare(language.currentIndex, 0);
        pick(language, 1);
        compare(KeyboardSettingsStore.currentLanguage, "de_DE");
        ["autoCorrectSwitch", "autoCapitalizeSwitch", "predictionsSwitch", "hapticSwitch"].forEach(name => child(s.page, name).clicked(null));
        verify(!KeyboardSettingsStore.autoCorrectEnabled);
        verify(!KeyboardSettingsStore.autoCapitalizeEnabled);
        verify(!KeyboardSettingsStore.predictionsEnabled);
        verify(!KeyboardSettingsStore.hapticFeedbackEnabled);
        Settings.vibrationEnabled = false;
        verify(!child(s.page, "hapticSwitch").enabled);
        compare(child(s.page, "hapticSwitch").description, "Turn on Vibration in Sounds first");
    }

    function test_trackpadScrollDirection() {
        Settings.trackpadMode = "gesture";
        Settings.trackpadNaturalScroll = true;
        const s = open("trackpad");
        const natural = child(s.page, "trackpadNaturalScroll");
        verify(natural.visible);
        verify(natural.checked);
        natural.clicked(null);
        verify(!Settings.trackpadNaturalScroll);
        verify(!natural.checked);
        Settings.trackpadMode = "mouse";
        verify(!natural.visible);
        Settings.trackpadMode = "gesture";
        Settings.trackpadNaturalScroll = true;
    }

    function test_trackpadSpeed() {
        Settings.trackpadMode = "gesture";
        Settings.trackpadSpeed = 3;
        const s = open("trackpad");
        const speed = child(s.page, "trackpadSpeed");
        verify(speed.visible);
        compare(speed.value, 3);
        compare(speed.valueText, "Normal");
        speed.value = 2;
        compare(Settings.trackpadSpeed, 2);
        compare(speed.valueText, "Slower");
        Settings.trackpadMode = "mouse";
        verify(!speed.visible);
        Settings.trackpadMode = "gesture";
        Settings.trackpadSpeed = 3;
    }

    function test_trackpadAndroidArrows() {
        Settings.trackpadMode = "gesture";
        const s = open("trackpad");
        const arrows = child(s.page, "trackpadAndroidArrows");
        verify(arrows.visible);
        verify(!arrows.checked);
        arrows.clicked(null);
        verify(Settings.trackpadAndroidArrows);
        Settings.trackpadMode = "mouse";
        verify(!arrows.visible);
        Settings.trackpadMode = "gesture";
        Settings.trackpadAndroidArrows = false;
    }

    function test_navigationBarSwitch() {
        const s = open("display");
        const bar = child(s.page, "navigationBarSwitch");
        verify(bar.visible);
        verify(bar.checked);
        bar.clicked(null);
        verify(!Settings.showNavigationBar);
        verify(!bar.checked);
        Power.hasNavigationKeys = false;
        verify(!bar.visible);
    }

    function test_speedKeysAssignByPressingAKey() {
        Settings.speedKeys = {
            "c": "camera"
        };
        const s = open("speedkeys");
        verify(child(s.page, "speedKey-c") !== null);
        child(s.page, "assignSpeedKey").clicked(null);
        const capture = pushed(s.app, s.page);
        compare(capture.objectName, "speedKeyCapture");
        keyClick(Qt.Key_F);
        const apps = pushed(s.app, capture);
        compare(apps.objectName, "speedKeyApps");
        compare(apps.letter, "f");
    }

    function test_speedKeysOpenAndroidApps() {
        AndroidApps.apps = [
            {
                id: "deckard.org.example.aardvark",
                pkg: "org.example.aardvark",
                name: "Aardvark"
            }
        ];
        Settings.speedKeys = {};
        const s = open("speedkeys");
        child(s.page, "assignSpeedKey").clicked(null);
        const capture = pushed(s.app, s.page);
        keyClick(Qt.Key_A);
        const apps = pushed(s.app, capture);
        child(apps, "speedKeyApp-deckard.org.example.aardvark").clicked(null);
        compare(Settings.speedKeys.a, "deckard.org.example.aardvark");
        compare(s.page.nameOf("deckard.org.example.aardvark"), "Aardvark");
        AndroidApps.reset();
    }

    function test_keyRemapCapturedKeyToAction() {
        Settings.keyRemaps = {};
        const s = open("keyremap");
        child(s.page, "addKeyRemap").clicked(null);
        const capture = pushed(s.app, s.page);
        compare(capture.objectName, "keyRemapCapture");
        tryCompare(Settings, "keyCapture", true);
        Settings.keyCaptured(100);
        const targets = pushed(s.app, s.page);
        compare(targets.objectName, "keyRemapTargets");
        compare(targets.code, 100);
        verify(!Settings.keyCapture);
        child(targets, "keyRemapTarget-action:flashlight").clicked(null);
        compare(Settings.keyRemaps["100"], "action:flashlight");
        verify(child(s.page, "keyRemap-100") !== null);
    }

    function test_keyRemapPressAnotherKey() {
        Settings.keyRemaps = {
            "100": "action:flashlight"
        };
        const s = open("keyremap");
        child(s.page, "keyRemap-100").clicked(null);
        const targets = pushed(s.app, s.page);
        child(targets, "keyRemapTargetList").positionViewAtEnd();
        child(targets, "keyRemapTarget-press").clicked(null);
        const capture = pushed(s.app, targets);
        compare(capture.forCode, 100);
        tryCompare(Settings, "keyCapture", true);
        Settings.keyCaptured(100);
        compare(Settings.keyRemaps["100"], "action:flashlight");
        Settings.keyCaptured(1);
        compare(Settings.keyRemaps["100"], "key:1");
    }

    function test_keyRemapToAppAndBack() {
        AndroidApps.apps = [
            {
                id: "deckard.org.example.aardvark",
                pkg: "org.example.aardvark",
                name: "Aardvark"
            }
        ];
        Settings.keyRemaps = {
            "41": "key:1"
        };
        const s = open("keyremap");
        child(s.page, "keyRemap-41").clicked(null);
        const targets = pushed(s.app, s.page);
        child(targets, "keyRemapTarget-app").clicked(null);
        const apps = pushed(s.app, targets);
        compare(apps.objectName, "keyRemapApps");
        child(apps, "keyRemapApp-deckard.org.example.aardvark").clicked(null);
        compare(Settings.keyRemaps["41"], "app:deckard.org.example.aardvark");
        child(s.page, "keyRemap-41").clicked(null);
        const again = pushed(s.app, s.page);
        child(again, "keyRemapTarget-none").clicked(null);
        compare(Object.keys(Settings.keyRemaps).length, 0);
        Settings.keyRemaps = {};
        AndroidApps.reset();
    }
}
