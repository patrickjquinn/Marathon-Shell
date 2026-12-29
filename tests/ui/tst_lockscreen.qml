import QtQuick
import QtQuick.Window
import QtTest
import Sailfish.Silica 1.0 as Silica
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    id: tc

    name: "LockScreen"
    when: windowShown

    Window {
        id: win

        width: 720
        height: 720
        visible: true

        MarathonLockScreen {
            id: lockScreen

            onIdleExpired: reason => Display.turnScreenOff(reason)
            onUnlockRequested: pad.enabled = true
        }

        // What the swipe brings up under the finger: the PIN pad or home.
        MouseArea {
            id: pad

            property int clicks: 0

            anchors.fill: parent
            enabled: false
            onClicked: clicks++
        }
    }

    SignalSpy {
        id: acceptedSpy

        target: lockScreen
        signalName: "unlockAccepted"
    }

    function init() {
        acceptedSpy.clear();
        HapticManager.played = [];
        Security.fingerprintTouching = false;
        lockScreen.fingerprintMatched = false;
        lockScreen.keyDown = false;
        lockScreen.fingerprintReading = false;
        lockScreen.fingerprintNote = "";
        lockScreen.fingerprintMissed = false;
        pad.enabled = false;
        pad.clicks = 0;
        lockScreen.swipeProgress = 0;
        lockScreen.opacity = 1;
        SessionStore.isLocked = false;
        Display.screenOn = true;
        Security.fingerprintAvailable = false;
        Security.fingerprintBlocked = "";
        NotificationService.clear();
        NotificationService.dismissed = [];
        lockScreen.openStack("");
        // The cards a test left go before the next one touches the screen.
        findChild(lockScreen, "lockNotifications").forceLayout();
    }

    function post(id, appId, minutesAgo) {
        NotificationService.append({
            id: id,
            appId: appId,
            title: appId + " " + id,
            body: "",
            icon: "",
            timestamp: Date.now() - minutesAgo * 60000,
            isRead: false
        });
    }

    function cards() {
        const list = findChild(lockScreen, "lockNotifications");
        list.forceLayout();
        const shown = [];
        for (let i = 0; i < list.count; i++)
            shown.push(list.itemAtIndex(i).notifId);
        return shown;
    }

    function card(id) {
        const list = findChild(lockScreen, "lockNotifications");
        list.forceLayout();
        for (let i = 0; i < list.count; i++) {
            if (list.itemAtIndex(i).notifId === id)
                return list.itemAtIndex(i);
        }
        return null;
    }

    // The app with the newest first; a closed stack shows its newest.
    function test_notificationsStackByAppNewestFirst() {
        post(1, "mail", 30);
        post(2, "messages", 20);
        post(3, "mail", 10);
        compare(cards(), [3, 2]);
        compare(card(3).stackSize, 2);
        compare(card(2).stackSize, 1);
    }

    function test_aNewNotificationKeepsTheCardsAlreadyMade() {
        post(1, "mail", 30);
        post(2, "messages", 20);
        const mail = card(1);
        const messages = card(2);
        post(3, "calendar", 0);
        compare(cards(), [3, 2, 1]);
        verify(card(1) === mail);
        verify(card(2) === messages);
    }

    function test_aTapOpensAStackAndShowLessClosesIt() {
        post(1, "mail", 30);
        post(2, "messages", 20);
        post(3, "mail", 10);
        mouseClick(card(3));
        compare(lockScreen.expandedApp, "mail");
        compare(cards(), [3, 1, 2]);
        const less = findChild(card(3), "lockStackLess");
        tryVerify(() => less.height > 0);
        mouseClick(less);
        compare(lockScreen.expandedApp, "");
        compare(cards(), [3, 2]);
    }

    function test_swipingAClosedStackDismissesAllOfIt() {
        post(1, "mail", 30);
        post(2, "messages", 20);
        post(3, "mail", 10);
        const top = card(3);
        const y = top.height / 2;
        mousePress(top, 2, y);
        for (let i = 1; i <= 10; i++)
            mouseMove(top, 2 + top.width * 0.06 * i, y);
        mouseRelease(top, 2 + top.width * 0.6, y);
        tryVerify(() => NotificationService.dismissed.slice().sort().join() === "1,3");
    }

    function test_aCardSwipedAwayComesBackWholeForTheNextOne() {
        post(1, "mail", 30);
        post(2, "messages", 20);
        const gone = card(2);
        const y = gone.height / 2;
        mousePress(gone, 2, y);
        for (let i = 1; i <= 10; i++)
            mouseMove(gone, 2 + gone.width * 0.06 * i, y);
        mouseRelease(gone, 2 + gone.width * 0.6, y);
        tryCompare(NotificationService, "dismissed", [2]);
        NotificationService.remove(1);
        post(3, "calendar", 0);
        compare(cards(), [3, 1]);
        compare(card(3).collapse, 1);
        verify(card(3).height > 0);
    }

    function test_onlyTheCardsInViewAreMade() {
        for (let i = 1; i <= 40; i++)
            post(i, "app" + i, 40 - i);
        const list = findChild(lockScreen, "lockNotifications");
        list.forceLayout();
        compare(list.count, 40);
        verify(list.itemAtIndex(0) !== null);
        verify(list.itemAtIndex(39) === null);
    }

    function test_hiddenItCatchesUpWhenShown() {
        post(1, "mail", 30);
        lockScreen.opacity = 0;
        post(2, "messages", 0);
        NotificationService.setProperty(0, "isRead", true);
        lockScreen.opacity = 1;
        compare(cards(), [2]);
    }

    // An app's own "..." where the preview is cut takes no "…" after it.
    function test_anAppsOwnEllipsisIsNotDoubled() {
        const preview = body => {
            NotificationService.clear();
            NotificationService.append({
                id: 1,
                appId: "mail",
                title: "Linear",
                body: body,
                icon: "",
                timestamp: Date.now(),
                isRead: false
            });
            const label = findChild(card(1), "lockNoteBody");
            verify(label.truncated, body);
            return label.elide;
        };
        compare(preview("Issue moved...\nSam replied...\nand more"), Text.ElideNone);
        compare(preview("Issue moved...\nSam replied\nand more"), Text.ElideRight);
        compare(preview("Sam:\n" + "wait... ".repeat(40)), Text.ElideNone);
        compare(preview("Sam:\n" + "wait ".repeat(40)), Text.ElideRight);
    }

    function test_theSensorIsOfferedWhileAFingerCanUnlock() {
        const label = findChild(lockScreen, "unlockLabel");
        const glyph = findChild(lockScreen, "unlockGlyph");
        const print = findChild(lockScreen, "unlockPrint");
        verify(!label.visible);
        verify(glyph.visible);
        verify(!print.visible);
        compare(glyph.Accessible.name, "Swipe up to unlock");
        Security.fingerprintAvailable = true;
        verify(!label.visible);
        verify(!glyph.visible);
        verify(print.visible);
        compare(print.coverage, 0);
        verify(!print.touching);
        compare(print.Accessible.name, "Touch the sensor or swipe up");
        Security.fingerprintBlocked = "restart";
        verify(glyph.visible);
        verify(!print.visible);
    }

    function test_aFingerOnTheSensorLightsAndFillsThePrint() {
        Security.fingerprintAvailable = true;
        const print = findChild(lockScreen, "unlockPrint");
        Security.fingerprintTouching = true;
        verify(print.touching);
        compare(print.glow, 1, "the glow snaps on");
        compare(print.coverage, 0.6);
        Security.fingerprintTouching = false;
        verify(print.touching, "a lift holds the reading for a moment");
        tryCompare(print, "touching", false, 2000);
        compare(print.coverage, 0);
        compare(HapticManager.played, ["light"], "one tick as the sensor feels the finger");
    }

    // The sensor is the power key: its press has buzzed already.
    function test_aPressedSensorDoesNotTickToo() {
        Security.fingerprintAvailable = true;
        lockScreen.keyDown = true;
        Security.fingerprintTouching = true;
        compare(HapticManager.played, []);
    }

    function test_tooManyMissesSayThatThePinIsNeeded() {
        Security.fingerprintAvailable = true;
        const label = findChild(lockScreen, "unlockLabel");
        verify(!label.visible);
        Security.fingerprintBlocked = "attempts";
        verify(label.visible);
        compare(label.text, "PIN needed to use fingerprint");
        verify(label.width < lockScreen.width, "on one line");
        Security.fingerprintBlocked = "";
        verify(!label.visible);
    }

    // The driver drops finger-present while it scores a held frame and
    // retakes: the reading stays lit through the gap.
    function test_theReadingHoldsThroughARetake() {
        Security.fingerprintAvailable = true;
        const print = findChild(lockScreen, "unlockPrint");
        Security.fingerprintTouching = true;
        Security.fingerprintTouching = false;
        wait(300);
        verify(print.touching);
        Security.fingerprintTouching = true;
        wait(900);
        verify(print.touching);
        compare(print.coverage, 0.6);
        Security.biometricPrompt("Try again");
        verify(!print.touching, "an answer from the sensor ends it");
    }

    function test_aMissBuzzesTwiceShakesRedAndDrains() {
        Security.fingerprintAvailable = true;
        const print = findChild(lockScreen, "unlockPrint");
        Security.fingerprintTouching = true;
        wait(50);
        const at = print.mapToItem(lockScreen, 0, 0).y;
        Security.fingerprintMismatch("Fingerprint not recognized");
        wait(50);
        compare(print.mapToItem(lockScreen, 0, 0).y, at, "the note leaves the print where it is");
        verify(print.error);
        compare(print.coverage, 0);
        compare(HapticManager.played, ["light", "heavy"]);
        tryCompare(HapticManager, "played", ["light", "heavy", "heavy"], 1000);
        // Lifting and touching again reads afresh.
        Security.fingerprintTouching = false;
        Security.fingerprintTouching = true;
        verify(!print.error);
        compare(print.coverage, 0.6);
    }

    // Unlock with a finger and lock again, three times over; also when the
    // lift has nothing left to move.
    function test_everyLockStartsAfresh() {
        Security.fingerprintAvailable = true;
        for (let i = 0; i < 3; ++i) {
            SessionStore.isLocked = true;
            if (i === 2)
                lockScreen.swipeProgress = 1;
            lockScreen.acceptUnlock();
            tryCompare(acceptedSpy, "count", i + 1, 3000);
            SessionStore.isLocked = false;
            lockScreen.swipeProgress = 0;
            SessionStore.isLocked = true;
            verify(!lockScreen.fingerprintMatched);
            verify(findChild(lockScreen, "unlockPrint").visible);
        }
        SessionStore.isLocked = false;
    }

    function test_aMatchFillsThePrintThenDissolves() {
        Security.fingerprintAvailable = true;
        const print = findChild(lockScreen, "unlockPrint");
        lockScreen.acceptUnlock();
        compare(HapticManager.played, ["medium"]);
        compare(print.coverage, 1);
        verify(!print.touching);
        compare(acceptedSpy.count, 0);
        tryCompare(acceptedSpy, "count", 1, 2000);
        compare(lockScreen.swipeProgress, 1);
        verify(!pad.enabled, "it unlocked without asking for the session");
        // Shown again on the next lock, the print is empty.
        lockScreen.opacity = 0;
        lockScreen.opacity = 1;
        verify(!lockScreen.fingerprintMatched);
        compare(print.coverage, 0);
    }

    function test_aMissShowsForAMoment() {
        Security.fingerprintAvailable = true;
        const label = findChild(lockScreen, "unlockLabel");
        Security.fingerprintMismatch("Fingerprint not recognized");
        compare(label.text, "Fingerprint not recognized");
        verify(lockScreen.fingerprintMissed);
        tryCompare(label, "visible", false, 4000);
        verify(!lockScreen.fingerprintMissed);
    }

    function test_unlockSwipeEndsWithoutAClick() {
        mousePress(lockScreen, 360, 620);
        for (let y = 600; y >= 300; y -= 20) {
            mouseMove(lockScreen, 360, y);
            wait(16);
        }
        mouseRelease(lockScreen, 360, 300);
        verify(pad.enabled, "the swipe unlocked");
        compare(pad.clicks, 0);
    }

    function test_aLiftingLockScreenCanBePushedBack() {
        lockScreen.swipeProgress = 0.5;
        mousePress(lockScreen, 360, 400);
        for (let y = 400; y <= 520; y += 20) {
            mouseMove(lockScreen, 360, y);
            wait(16);
        }
        mouseRelease(lockScreen, 360, 520);
        verify(lockScreen.swipeProgress < 0.2, "it followed the finger down");
        verify(!pad.enabled, "it stayed locked");
    }

    function test_screenTurnedOnWhileOnLeavesTheSessionAlone() {
        SessionStore.showLockScreen = false;
        Display.turnScreenOn();
        verify(!SessionStore.showLockScreen, "the lock screen stays down");
    }

    // An SMS or D-Bus Display1.Wake re-asserts the panel directly.
    function test_eventWakeOnALitScreenLeavesTheSessionAlone() {
        SessionStore.showLockScreen = false;
        Display.screenStateChanged(true);
        verify(!SessionStore.showLockScreen);
    }

    function test_wakingTheScreenShowsTheLockScreen() {
        Display.turnScreenOff("test");
        SessionStore.showLockScreen = false;
        Display.turnScreenOn();
        verify(SessionStore.showLockScreen);
    }

    function test_wakingTheScreenCountsTheAgesAfresh() {
        Display.screenOn = false;
        lockScreen.refreshedAt = 0;
        Display.screenOn = true;
        compare(lockScreen.relativeTime(Date.now() - 33.5 * 60 * 1000), "33m");
    }

    function test_resumeShowsTheLockScreen() {
        SessionStore.showLockScreen = false;
        Display.forceScreenOn();
        verify(SessionStore.showLockScreen);
    }

    function test_aRingingAlarmHoldsTheIdleBlank() {
        Display.offReasons = [];
        AlarmManagerCpp.hasActiveAlarm = true;
        SettingsManagerCpp.screenTimeout = 200;
        wait(500);
        compare(Display.offReasons.length, 0);
        AlarmManagerCpp.hasActiveAlarm = false;
        tryVerify(() => Display.offReasons.length === 1, 1000);
        SettingsManagerCpp.screenTimeout = 0;
    }

    function test_aCallHoldsOffTheIdleBlank() {
        SettingsManagerCpp.screenTimeout = 100;
        Power.hasActiveCalls = true;
        lockScreen.resetIdleTimer();
        wait(300);
        verify(Display.screenOn, "a ringing call keeps the screen on");
        Power.hasActiveCalls = false;
        tryVerify(() => !Display.screenOn, 1000);
        SettingsManagerCpp.screenTimeout = 0;
    }

    // Nightshade is the idle state itself: nothing times it out.
    function test_nightshadeHoldsTheIdleTimer() {
        Display.offReasons = [];
        Display.nightshade = true;
        SettingsManagerCpp.screenTimeout = 100;
        lockScreen.resetIdleTimer();
        wait(300);
        compare(Display.offReasons.length, 0);
        Display.nightshade = false;
        tryVerify(() => Display.offReasons.length === 1, 1000);
        SettingsManagerCpp.screenTimeout = 0;
    }

    // The PIN pad hides the lock screen; left there, the screen still blanks.
    function test_thePinPadStillBlanks() {
        Display.offReasons = [];
        SessionStore.isLocked = true;
        lockScreen.opacity = 0;
        SettingsManagerCpp.screenTimeout = 100;
        lockScreen.resetIdleTimer();
        tryVerify(() => Display.offReasons.length === 1, 1000);
        SettingsManagerCpp.screenTimeout = 0;
    }

    // A silent one, such as an Android notification updating in place,
    // leaves the screen off.
    function test_onlyASoundingNotificationWakesTheScreen() {
        Display.turnScreenOff("test");
        NotificationService.notificationReceived({
            "appId": "silent",
            "alerts": false
        });
        verify(!Display.screenOn);
        NotificationService.notificationReceived({
            "appId": "messages",
            "alerts": true
        });
        verify(Display.screenOn);
    }

    // As Android's notification wake: left alone, the screen goes back off
    // long before the screen timeout.
    function test_aNotificationWakeGoesBackOffSoon() {
        SettingsManagerCpp.screenTimeout = 60000;
        lockScreen.glanceMs = 100;
        Display.turnScreenOff("test");
        Display.offReasons = [];
        NotificationService.notificationReceived({
            "appId": "messages",
            "alerts": true
        });
        verify(Display.screenOn);
        tryVerify(() => Display.offReasons.length === 1, 1000);
        compare(Display.offReasons[0], "lock-screen idle timer (100ms)");
        lockScreen.glanceMs = 10000;
        SettingsManagerCpp.screenTimeout = 0;
    }

    // Setup is read, not glanced at: the shell's idle timer covers it.
    function test_noGlanceDuringSetup() {
        SettingsManagerCpp.screenTimeout = 60000;
        SessionStore.isLocked = true;
        lockScreen.inSetup = true;
        lockScreen.glanceMs = 100;
        Display.offReasons = [];
        Display.turnScreenOn();
        wait(400);
        verify(Display.screenOn);
        compare(Display.offReasons.length, 0);
        lockScreen.inSetup = false;
        lockScreen.glanceMs = 10000;
        SettingsManagerCpp.screenTimeout = 0;
    }

    // A pocket or a bag touches the screen too: a tap alone doesn't hold it.
    function test_aStrayTouchDoesNotHoldANotificationWake() {
        SettingsManagerCpp.screenTimeout = 60000;
        lockScreen.glanceMs = 300;
        Display.turnScreenOff("test");
        Display.offReasons = [];
        NotificationService.notificationReceived({
            "appId": "messages",
            "alerts": true
        });
        mousePress(lockScreen, 360, 400);
        mouseRelease(lockScreen, 360, 400);
        tryVerify(() => Display.offReasons.length === 1, 1000);
        compare(Display.offReasons[0], "lock-screen idle timer (300ms)");
        lockScreen.glanceMs = 10000;
        SettingsManagerCpp.screenTimeout = 0;
    }

    // Woken and used, the screen stays on while in use: each use starts
    // the glance again, and the screen goes off a glance after the last.
    function heldBy(use) {
        SettingsManagerCpp.screenTimeout = 60000;
        lockScreen.glanceMs = 500;
        Display.turnScreenOff("test");
        Display.offReasons = [];
        Display.turnScreenOn();
        wait(300);
        use();
        wait(300);
        verify(Display.screenOn, "in use at 600 ms, past the first glance");
        tryVerify(() => Display.offReasons.length === 1, 1000);
        compare(Display.offReasons[0], "lock-screen idle timer (500ms)");
        lockScreen.glanceMs = 10000;
        SettingsManagerCpp.screenTimeout = 0;
    }

    function test_theUnlockSwipeHoldsTheScreen() {
        heldBy(() => {
            mousePress(lockScreen, 360, 600);
            mouseMove(lockScreen, 360, 580);
            mouseMove(lockScreen, 360, 570);
            mouseRelease(lockScreen, 360, 570);
        });
    }

    function test_engagingHoldsTheScreen() {
        heldBy(() => lockScreen.engaged());
    }

    function test_scrollingTheNotificationsHoldsTheScreen() {
        heldBy(() => findChild(lockScreen, "lockNotifications").movementStarted());
    }

    function test_thePlayerHoldsTheScreen() {
        heldBy(() => findChild(lockScreen, "lockMedia").control(() => MPRIS2Controller.playPause()));
    }

    // Behind the PIN pad the lock screen is hidden; the pad's keys engage it.
    function test_thePinPadHoldsTheScreenWhileInUse() {
        SessionStore.isLocked = true;
        lockScreen.opacity = 0;
        heldBy(() => lockScreen.engaged());
    }

    // The power key wakes the phone; not unlocked, it goes back off soon,
    // not after the screen timeout, a tap or not.
    function test_aWakeNotFollowedByAnUnlockGoesOffSoon() {
        SettingsManagerCpp.screenTimeout = 60000;
        lockScreen.glanceMs = 100;
        Display.turnScreenOff("power key");
        Display.offReasons = [];
        Display.turnScreenOn();
        verify(Display.screenOn);
        mouseClick(lockScreen, 360, 400);
        tryVerify(() => Display.offReasons.length === 1, 1000);
        compare(Display.offReasons[0], "lock-screen idle timer (100ms)");
        lockScreen.glanceMs = 10000;
        SettingsManagerCpp.screenTimeout = 0;
    }

    function test_aShorterScreenTimeoutWins() {
        SettingsManagerCpp.screenTimeout = 100;
        Display.offReasons = [];
        lockScreen.resetIdleTimer();
        tryVerify(() => Display.offReasons.length === 1, 1000);
        compare(Display.offReasons[0], "lock-screen idle timer (100ms)");
        SettingsManagerCpp.screenTimeout = 0;
    }

    // A notification on a lit lock screen gives it a fresh glance to be read.
    function test_aNotificationOnALitScreenHoldsIt() {
        heldBy(() => NotificationService.notificationReceived({
                "appId": "messages",
                "alerts": true
            }));
    }

    function test_tapStillReachesWhatIsBelow() {
        pad.enabled = true;
        pad.z = -1;
        mouseClick(lockScreen, 360, 400);
        compare(pad.clicks, 1);
        pad.z = 0;
    }

    function test_theClockClearsTheCallStrip() {
        const clock = findChild(lockScreen, "lockClock");
        const strip = findChild(lockScreen, "callStrip");
        Modem.callState = "active";
        verify(strip.visible);
        tryVerify(() => clock.mapToItem(lockScreen, 0, 0).y >= strip.y + strip.height);
        Modem.callState = "idle";
    }

    function test_theClockTakesTheBackdropsTone() {
        const tone = findChild(lockScreen, "lockClockTone");
        const clock = findChild(lockScreen, "lockClock");
        tone.light = true;
        tryCompare(clock, "color", Silica.Theme.darkPrimaryColor);
        tone.light = false;
        tryCompare(clock, "color", Silica.Theme.lightPrimaryColor);
    }

    function test_theDateTakesItsOwnBackdropsTone() {
        const clockTone = findChild(lockScreen, "lockClockTone");
        const dateTone = findChild(lockScreen, "lockDateTone");
        const clock = findChild(lockScreen, "lockClock");
        const day = findChild(lockScreen, "lockDay");
        clockTone.light = true;
        dateTone.light = false;
        tryCompare(clock, "color", Silica.Theme.darkPrimaryColor);
        tryCompare(day, "color", Silica.Theme.lightPrimaryColor);
        verify(dateTone.y >= clockTone.y + clockTone.height - 1);
    }

    function test_theWeatherGlyphIsAsTallAsItsText() {
        WeatherClient.forecast = WeatherClient.sample();
        const glyph = findChild(lockScreen, "lockWeatherGlyph");
        const day = findChild(lockScreen, "lockDay");
        for (const tall of [false, true]) {
            Constants.isTallScreen = tall;
            verify(Math.abs(glyph.size - day.font.pixelSize) <= day.font.pixelSize / 4, glyph.size + " beside " + day.font.pixelSize);
        }
        Constants.isTallScreen = false;
        WeatherClient.forecast = {};
    }
}
