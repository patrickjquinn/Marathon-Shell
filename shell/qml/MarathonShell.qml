import "./components" as Comp
import MarathonOS.Shell 1.0
import Nemo.Configuration 1.0
import QtQuick
import QtQuick.Window
import Sailfish.Silica 1.0 as Silica

Item {
    id: shell

    property var compositor: null
    property alias appWindowContainer: appWindowContainer
    property bool showPinScreen: false
    // Whether unlocking skips the PIN. The grace after locking is a clock,
    // not a property, so it is read again on locking, waking and swiping.
    property bool sessionOpen: false
    property bool isTransitioningToActiveFrames: false
    readonly property bool _locked: state === "locked" || state === "pinEntry"
    // The app last minimised. While the switcher shows it, Deckard pauses an
    // Android app rather than stopping it: it keeps its window for the card
    // and opens again without a restart.
    property string minimizedAppId: ""
    property string openAppId: ""
    readonly property string switcherApp: pageView.currentIndex === 1 && !UIStore.appWindowOpen ? minimizedAppId : ""
    onSwitcherAppChanged: Tasks.setSwitcherApp(switcherApp)

    Connections {
        function onCurrentIndexChanged() {
            if (pageView.currentIndex !== 1)
                shell.minimizedAppId = "";
        }
        target: pageView
    }
    Connections {
        function onCurrentAppIdChanged() {
            if (UIStore.appWindowOpen && UIStore.currentAppId !== "")
                shell.openAppId = UIStore.currentAppId;
        }
        function onAppWindowOpenChanged() {
            if (UIStore.appWindowOpen) {
                shell.openAppId = UIStore.currentAppId;
                shell.minimizedAppId = "";
            } else {
                shell.minimizedAppId = shell.openAppId;
            }
        }
        target: UIStore
    }
    // The lock and PIN screens paint their own full-screen backdrop. While
    // one of them is at rest, the shell wallpaper below is never seen but
    // would still be drawn and blended every frame. It is hidden with
    // opacity, not visible: an invisible Image gets no texture, so the shell
    // (which starts locked) uploaded the full-screen wallpaper mid-way
    // through the first unlock swipe, and lima tiles uploads on the CPU.
    readonly property bool wallpaperCovered: (state === "locked" && lockScreen.swipeProgress === 0) || (state === "pinEntry" && pinScreen.opacity === 1)
    // An app at rest covers everything but the status bar, whose glass lets
    // the wallpaper show through. The wallpaper is clipped to that strip
    // then, instead of being shaded full-screen under every app frame.
    readonly property bool appCoversWallpaper: state === "app" && !isTransitioningToActiveFrames && navBar.gestureProgress === 0 && appWindowContainer.dock === 0 && appWindowContainer.opacity === 1 && !appWindow.zooming && appWindow.scale === 1 && appWindow.opacity === 1
    property int currentPage: 0
    property int totalPages: 1
    property var pendingNotification: null
    property IncomingCallOverlay incomingCallOverlay: null
    property var shellWindow: Window.window
    // A tall shade opens only as far as its content.
    readonly property real quickSettingsSpace: shell.height - Constants.statusBarHeight - Constants.safeAreaBottom
    // The shade frosts the whole screen: no edge part-way down it.
    readonly property real maxQuickSettingsHeight: quickSettingsSpace
    // How far the shade covers: the status bar's band gives way to it as the dim comes in.
    readonly property real quickSettingsCover: Math.min(1, quickSettings.drawnHeight / Math.max(1, quickSettingsThreshold))
    // Over the shade, which reaches under it.
    // The app in front has the whole screen (a video, a game): the bars step
    // aside until something of Marathon's, or a finger on the pill, needs them.
    readonly property bool appFullscreen: UIStore.appWindowOpen && Tasks.fullscreenApp !== "" && Tasks.fullscreenApp === UIStore.currentAppId && !SessionStore.isLocked && !backExit.running && !navBar.touched && appWindowContainer.dock === 0 && !quickSettings.visible && !virtualKeyboard.active && !promptActive && !shareSheet.visible && !appChooser.visible && !filePicker.visible
    readonly property int statusBarZ: quickSettings.visible ? Constants.zIndexQuickSettings + 1 : Constants.zIndexStatusBarApp
    readonly property real quickSettingsThreshold: maxQuickSettingsHeight * Constants.quickSettingsDismissThreshold
    property var pendingLaunch: null
    property bool volumeUpPressed: false
    // The convenience key opened a speed key while held: its release is not a press.
    property bool assistOpenedApp: false
    // Pilot for the assistant key, waiting for the PIN: "pilot" or "pilot-voice".
    property string pendingAssist: ""
    property bool powerButtonPressed: false
    // Locked with the screen on, a finger on the sensor unlocks: Security
    // listens until one matches, the PIN is needed, or this goes false.
    readonly property bool fingerprintListening: fingerprintKey.listening
    // A Marathon app's permission prompt or a portal's question is up.
    readonly property bool promptActive: PermissionManager.promptActive || accessDialog.shown

    // Closes the topmost shell overlay; false when none was open.
    function closeOverlay() {
        var overlayClosed = false;
        if (pageView.appEditing && !confirmDialog.shown) {
            pageView.appEditing = false;
            overlayClosed = true;
        } else if (showPinScreen) {
            showPinScreen = false;
            lockScreen.swipeProgress = 0;
            pinScreen.reset();
            overlayClosed = true;
        } else if (confirmDialog.shown) {
            confirmDialog.cancel();
            overlayClosed = true;
        } else if (shareSheet.shown) {
            if (shareSheet.pickingDevice)
                shareSheet.pickingDevice = false;
            else
                shareSheet.close(true);
            overlayClosed = true;
        } else if (appChooser.shown) {
            appChooser.close(true);
            overlayClosed = true;
        } else if (filePicker.shown) {
            filePicker.cancel();
            overlayClosed = true;
        } else if (UIStore.searchOpen) {
            UIStore.closeSearch();
            overlayClosed = true;
        } else if (UIStore.clipboardManagerOpen) {
            UIStore.closeClipboardManager();
            overlayClosed = true;
        } else if (peekFlow.peekProgress > 0) {
            if (!peekFlow.closeHubOverlay())
                peekFlow.closePeek();
            overlayClosed = true;
        } else if (UIStore.quickSettingsOpen) {
            UIStore.closeQuickSettings();
            overlayClosed = true;
        } else if (keelDialogs.back()) {
            overlayClosed = true;
        } else if (pageView.currentIndex === 0 && pageView.closeHubOverlay()) {
            overlayClosed = true;
        }
        return overlayClosed;
    }

    function handleBackKey() {
        if (shell.promptActive) {
            denyPermissionPrompt();
            return;
        }
        if (closeOverlay()) {
            Logger.info("Shell", "Back Key closed overlay");
            return;
        }
        Logger.info("Shell", "Back Key Triggered - Calling handleSystemBack");
        var handled = shell.systemBack();
        if (!handled) {
            Logger.info("Shell", "Back not handled by app, closing");
            if (UIStore.appWindowOpen)
                UIStore.closeApp();
        }
    }

    // An app out of process answers itself; an in-shell one here.
    function systemBack() {
        const window = appWindow.appContainer ? appWindow.appContainer["appInstance"] : null;
        if (window && window.backGoing !== undefined)
            window.backGoing();
        if (Tasks.handleSystemBack())
            return true;
        const instance = AppInstances.get(UIStore.currentAppId);
        return !!instance && typeof instance.handleBack === "function" && instance.handleBack();
    }

    function systemForward() {
        if (Tasks.handleSystemForward())
            return true;
        const instance = AppInstances.get(UIStore.currentAppId);
        return !!instance && typeof instance.handleForward === "function" && instance.handleForward();
    }

    function dismissPermissionPrompt() {
        if (PermissionManager.promptActive)
            PermissionManager.dismissAll();
        if (accessDialog.shown)
            accessDialog.dismiss();
        dismissSheets();
    }

    // What an app asked for and nobody can come back to. (A file picker of a
    // Marathon app waits with its window; one Android asked for has none.)
    function dismissSheets() {
        shareSheet.close(true);
        appChooser.close(true);
        if (filePicker.shown && filePicker.ownerAppId === "")
            filePicker.cancel();
    }

    // Back on a permission prompt is Deny; on Android's, Android's back.
    function denyPermissionPrompt() {
        if (accessDialog.shown)
            accessDialog.answer(false);
        else
            PermissionManager.respondToBack();
    }

    function handleHomeKey() {
        dismissPermissionPrompt();
        pageView.resetSearchPull();
        if (pageView.appEditing) {
            pageView.appEditing = false;
            return;
        }
        virtualKeyboard.active = false;
        if (UIStore.appWindowOpen) {
            Tasks.minimizeForegroundApp();

            var appInstance = appWindow.detachCurrentApp();
            if (appInstance) {
                if (appInstance.isMinimized !== undefined)
                    appInstance.isMinimized = true;

                appInstance.parent = backgroundAppsContainer;
                appInstance.visible = true;
            }
            appWindow.hide();
            UIStore.minimizeApp();
        }
        pageView.currentIndex = 1;
    }

    // The BlackBerry key: the menu of the app in front, else home.
    function handleMenuKey() {
        if (SessionStore.isLocked)
            return;
        if (!UIStore.appWindowOpen || !Tasks.handleSystemMenu())
            handleHomeKey();
    }

    // A hardware home key does nothing on the lock screen.
    function handleHomeKeyPress() {
        if (!SessionStore.isLocked)
            handleHomeKey();
    }

    // Opens an app, through the PIN first while locked.
    function launchUnlocked(appId, name) {
        if (!SessionStore.isLocked) {
            Tasks.launchApp(appId);
        } else if (SessionStore.checkSession()) {
            SessionStore.unlock();
            UIStore.openApp(appId, name || appId, "");
        } else {
            shell.pendingLaunch = {
                "appId": appId,
                "appName": name || appId
            };
            shell.showPinScreen = true;
            pinScreen.show();
        }
    }

    // A phone keyboard's green key: answers a ringing call, else opens Phone.
    function handleCallKey() {
        if (incomingCallOverlay && incomingCallOverlay.isRinging) {
            incomingCallOverlay.answer();
            return;
        }
        if (SessionStore.isLocked)
            return;
        UIStore.openApp("phone", qsTr("Phone"), "");
    }

    // Declines a ringing call or ends the one in progress; false if none.
    function endCall() {
        if (incomingCallOverlay && incomingCallOverlay.isRinging) {
            incomingCallOverlay.decline();
            return true;
        }
        if (Modem.callState !== "idle" && Modem.callState !== "terminated") {
            HapticManager.medium();
            Modem.hangup();
            return true;
        }
        return false;
    }

    // A red key: declines or ends a call, else goes home.
    function handleEndKey() {
        if (!endCall() && !SessionStore.isLocked)
            handleHomeKey();
    }

    // The Q25's end key: declines or ends a call, else the switcher.
    function handleHangupKey() {
        if (!endCall())
            handleSwitcherKey();
    }

    // Super shortcuts from an external keyboard.
    // A letter pressed with the speed key modifier (the convenience key, or
    // Super), from any app: its speed key's app.
    function openSpeedKey(letter) {
        if (compositor && compositor.speedModifierHeld) {
            shell.assistOpenedApp = true;
            assistHoldTimer.stop();
        }
        const id = speedKey.app(letter);
        if (id === "" || SessionStore.isLocked)
            return;
        const entry = AppModel.findById(id);
        HapticManager.medium();
        UIStore.openApp(id, entry && entry.name ? entry.name : id, entry && entry.icon ? entry.icon : "");
    }

    // Settings > Keyboard > Key remapping: a key's app or action.
    function runKeyRemap(target) {
        if (target.startsWith("app:")) {
            const id = target.slice(4);
            const entry = AppModel.findById(id);
            HapticManager.medium();
            UIStore.openApp(id, entry && entry.name ? entry.name : id, entry && entry.icon ? entry.icon : "");
            return;
        }
        switch (target.slice(7)) {
        case "back":
            handleBackKey();
            break;
        case "home":
            handleHomeKeyPress();
            break;
        case "switcher":
            handleSwitcherKey();
            break;
        case "search":
        case "quicksettings":
        case "lock":
            handleShortcut(target.slice(7));
            break;
        case "screenshot":
            handleScreenshotKey();
            break;
        case "flashlight":
            SystemControlStore.toggleFlashlight();
            HapticManager.light();
            break;
        case "silent":
            SystemControlStore.toggleSilent();
            HapticManager.light();
            break;
        case "brightness-up":
            SystemControlStore.setBrightnessFromUser(SystemControlStore.brightness + 10);
            break;
        case "brightness-down":
            SystemControlStore.setBrightnessFromUser(SystemControlStore.brightness - 10);
            break;
        }
    }

    function handleShortcut(name) {
        if (SessionStore.isLocked)
            return;
        switch (name) {
        case "search":
            UIStore.toggleSearch();
            break;
        case "switcher":
            handleSwitcherKey();
            break;
        case "lock":
            fingerprintKey.blankAsked();
            SessionStore.lock();
            Display.turnScreenOff("keyboard shortcut");
            break;
        case "quicksettings":
            if (UIStore.quickSettingsOpen)
                UIStore.closeQuickSettings();
            else
                UIStore.openQuickSettings();
            break;
        case "close":
            if (UIStore.appWindowOpen)
                appWindow.closeApp(false);
            break;
        case "keyboard":
            virtualKeyboard.active = !virtualKeyboard.active;
            break;
        case "clipboard":
            UIStore.openClipboardManager();
            break;
        // The Sym key alone, while typing: emoji, the keyboard's own page.
        case "emoji":
            if (compositor && compositor.focusedTextInputEnabled())
                virtualKeyboard.toggleEmoji();
            else
                return;
            break;
        }
        HapticManager.light();
    }

    function handleScreenshotKey() {
        screenshotFlash.trigger();
        ScreenshotService.captureScreen(shell);
        HapticManager.medium();
    }

    // Active Frames from an app, and between them and the grid.
    function handleSwitcherKey() {
        if (SessionStore.isLocked)
            return;
        if (UIStore.appWindowOpen)
            handleHomeKey();
        else
            pageView.currentIndex = pageView.currentIndex === 1 ? 2 : 1;
    }

    // Back lands on home when the foreground app has no page to pop.
    function revealHomeUnderApp() {
        if (pageView.currentIndex < 2) {
            pageView.jumpToIndex(2);
        }
    }

    // The back gesture as it is drawn: the app's page gives way, or, where
    // the back would leave the app, the window draws in towards home.
    property bool backDragging: false
    property bool backLeavesApp: false
    function dragBack(progress) {
        if (!UIStore.appWindowOpen || backExit.running || MMotion.reduceMotion || virtualKeyboard.active || promptActive || powerMenu.showing || shareSheet.shown || appChooser.shown || filePicker.visible || keelDialogs.front())
            return;
        if (!backDragging) {
            backDragging = true;
            backLeavesApp = false;
            backReturn.stop();
        }
        // An Android app does not say what back will do: its window gives way
        // either way, and comes back with the screen before.
        if (UIStore.currentAppId.startsWith("deckard.")) {
            if (!backLeavesApp)
                revealHomeUnderApp();
            backLeavesApp = true;
        } else {
            Tasks.dragBack(progress);
        }
        if (backLeavesApp)
            appWindow.scale = 1 - (1 - MMotion.backExitScaleEnd) * 0.6 * progress;
    }
    // Let go of without going back.
    function releaseBack() {
        if (!backDragging)
            return;
        backDragging = false;
        Tasks.dragBack(-1);
        if (appWindow.scale !== 1 && !backExit.running)
            backReturn.start();
    }
    Connections {
        function onBackDragAnswered(outcome) {
            if (!shell.backDragging || shell.backLeavesApp || outcome !== 0)
                return;
            shell.revealHomeUnderApp();
            shell.backLeavesApp = true;
        }

        target: Tasks
    }
    // An app that said it would be left, and stayed after all.
    Timer {
        id: backSettle

        interval: 400
        onTriggered: if (appWindow.scale !== 1 && !backExit.running && !shell.backDragging)
            backReturn.start()
    }
    NumberAnimation {
        id: backReturn

        target: appWindow
        property: "scale"
        to: 1
        duration: MMotion.durationFor("predictiveBack")
        easing.type: Easing.OutCubic
    }

    // Back on an app's root page: fade it to the home grid, from wherever
    // the gesture left it.
    function backOutOfApp() {
        if (!UIStore.appWindowOpen || backExit.running)
            return;
        backReturn.stop();
        // An app another one opened (its permission page, a link) goes back
        // to that app, as on Android; otherwise home.
        backExit.returnTo = Tasks.takeCaller(UIStore.currentAppId);
        if (!backExit.returnTo)
            revealHomeUnderApp();
        backExit.start();
    }

    // A volume key while a call rings silences it, as on every phone.
    // Deferred: the overlay's own handlers end up here while they still run.
    function unloadCallOverlay() {
        Qt.callLater(() => incomingCallOverlayLoader.active = false);
    }

    function silenceRinging() {
        if (!incomingCallOverlay || !incomingCallOverlay.isRinging)
            return false;
        incomingCallOverlay.silence();
        return true;
    }

    function showPowerMenu() {
        Logger.info("Shell", "Showing power menu from quick settings");
        powerMenu.show();
    }

    function stepVolume(key) {
        SystemControlStore.setVolume(SystemControlStore.volume + (key === "volumeUp" ? 10 : -10));
        systemHUD.showVolume(AudioManagerCpp.volume);
    }

    // The key between the volume keys: `action` is SettingsManagerCpp's
    // assistKeyPress or assistKeyHold. Locked, it waits for the PIN.
    function runAssistAction(action) {
        if (action === "none" || !SettingsManagerCpp.firstRunComplete)
            return;
        if (action !== "camera" && !PilotClient.available) {
            Logger.warn("Shell", "Assistant key: Pilot is not available");
            return;
        }
        if (!Display.screenOn)
            Display.turnScreenOn("assist key");
        HapticManager.medium();
        if (SessionStore.isLocked) {
            if (!SessionStore.checkSession()) {
                if (action === "camera")
                    shell.pendingLaunch = {
                        "appId": "camera",
                        "appName": qsTr("Camera")
                    };
                else
                    shell.pendingAssist = action;
                shell.showPinScreen = true;
                pinScreen.show();
                return;
            }
            SessionStore.unlock();
        }
        if (action === "camera")
            UIStore.openApp("camera", qsTr("Camera"), "");
        else
            askPilot(action === "pilot-voice");
    }

    function askPilot(listening) {
        pilotGlow.light();
        // The Wayland client is the app itself, not its sandbox or Keel host.
        const s = UIStore.appWindowOpen && appWindow.waylandSurface ? (appWindow.waylandSurface.surface || appWindow.waylandSurface) : null;
        const pid = s && s.client ? s.client.processId : 0;
        if (listening)
            PilotClient.listenFor(pid);
        else
            PilotClient.showSheetFor(pid);
    }

    focus: true
    Component.onCompleted: {
        shell.forceActiveFocus();
        if (Security.bootUnlocked && SessionStore.isLocked)
            SessionStore.unlock();
        MHaptics.backend = HapticManager;
        compositor = shellInitialization.initialize(shell, shellWindow);
        if (typeof TrackpadInput !== "undefined")
            TrackpadInput.compositor = compositor;
        // Wire the *actual* QQuickWindow (not the root Item) so the
        // synchronous saveScreenshotTo() path works. Existing call
        // sites still pass `shell` explicitly when they want a frame
        // capture, which falls through to the Item.grabToImage() async
        // path inside captureScreen().
        ScreenshotService.shellWindow = shellWindow;
        ScreenshotService.compositor = compositor;
        SessionStore.reset();
        showPinScreen = false;
        pinScreen.reset();
        lockScreen.swipeProgress = 0;
        if (compositor) {
            compositor.systemBackTriggered.connect(handleBackKey);
            compositor.systemHomeTriggered.connect(handleHomeKeyPress);
            compositor.systemMenuTriggered.connect(handleMenuKey);
            compositor.systemCallTriggered.connect(handleCallKey);
            compositor.systemEndTriggered.connect(handleEndKey);
            compositor.systemSwitcherTriggered.connect(handleSwitcherKey);
            compositor.systemHangupTriggered.connect(handleHangupKey);
            compositor.systemScreenshotTriggered.connect(handleScreenshotKey);
            compositor.systemShortcut.connect(handleShortcut);
            compositor.speedKeyRequested.connect(openSpeedKey);
            compositor.keyRemapTriggered.connect(runKeyRemap);
            compositor.keyCaptured.connect(SettingsManagerCpp.keyCaptured);
            // Also reset the idle-screen-off timer when the compositor
            // sees ANY input — without this the timer only resets on
            // events that bubble up to the shell's own cursorTracker
            // MouseArea, which never fires while an app's wayland
            // surface holds input focus. Result before this line: the
            // device blanks + locks after exactly screenTimeout ms of
            // inactivity in the shell *coordinate space* regardless of
            // how much the user is actively typing/scrolling inside the
            // foreground app. Was task #338.
            compositor.userActivity.connect(idleScreenTimer.rearm);
        }
        // --start-on=<surface> for visual-validation harness only.
        // Honoured alongside --skip-lock; no-op without it.
        // --demo-notifications seeds five canonical notifications matching
        // the JSX reference (Maya, Calendar, Linear, Cassandra, Missed call)
        // so lock + hub captures aren't empty in dev.
        // --screenshot-after=N --screenshot-to=PATH grabs the composited
        // shell window (including any embedded WebEngine surfaces) after
        // N seconds and writes a PNG, then quits. The shell IS the
        // Wayland compositor, so this captures everything its
        // QQuickWindow has painted — bypassing the host compositor's
        // screenshot policy (GNOME requires portal consent).
        const args = Qt.application.arguments;
        let screenshotPath = "";
        let screenshotAfterMs = 0;
        for (let i = 0; i < args.length; ++i) {
            const a = args[i];
            if (a.indexOf("--start-on=") === 0) {
                const surface = a.substring("--start-on=".length);
                startOnTimer.surface = surface;
                startOnTimer.start();
            }
            if (a === "--demo-notifications") {
                startOnTimer.seedDemo = true;
                if (!startOnTimer.running)
                    startOnTimer.start();
            }
            if (a === "--demo-call") {
                startOnTimer.seedCall = true;
                if (!startOnTimer.running)
                    startOnTimer.start();
            }
            // Visually validate the PermissionDialog without booting an
            // app-runner. Fakes a request for a single permission against
            // a known app id so the dialog's layout (app icon + name + by-
            // line + inline permission row + 2 actions) renders against
            // real shell data. Production paths never hit this.
            if (a.indexOf("--demo-permission") === 0) {
                let perm = "storage";
                let app = "notes";
                const eq = a.indexOf("=");
                if (eq > 0) {
                    const spec = a.substring(eq + 1).split(":");
                    if (spec.length >= 1 && spec[0].length > 0)
                        app = spec[0];
                    if (spec.length >= 2 && spec[1].length > 0)
                        perm = spec[1];
                }
                startOnTimer.demoPermissionApp = app;
                startOnTimer.demoPermissionId = perm;
                if (!startOnTimer.running)
                    startOnTimer.start();
            }
            if (a.indexOf("--screenshot-after=") === 0) {
                const secs = parseFloat(a.substring("--screenshot-after=".length));
                if (!isNaN(secs) && secs > 0)
                    screenshotAfterMs = Math.round(secs * 1000);
            }
            if (a.indexOf("--screenshot-to=") === 0) {
                screenshotPath = a.substring("--screenshot-to=".length);
            }
        }
        if (screenshotPath.length > 0 && screenshotAfterMs > 0) {
            screenshotTimer.path = screenshotPath;
            screenshotTimer.interval = screenshotAfterMs;
            screenshotTimer.start();
        }
    }
    AmbienceController {
        service: AmbienceService
        settings: SettingsManagerCpp
    }

    // E-paper: the whole frame on the panel's 16 greys, two levels while it
    // draws with the fast waveform, so the controller never drives a pixel
    // for a change it cannot show (eink.frag).
    layer.enabled: MColors.eink
    // The switch to fast is not a frame of its own: two levels come with
    // the next frame drawn anyway, so a tap's answer is the controller's
    // first burst rather than waiting behind a redraw of the same picture.
    layer.effect: ShaderEffect {
        id: einkOutput

        property real binary: 0
        property real nudge: 0

        fragmentShader: "qrc:/marathon/shaders/eink.frag.qsb"

        // A settle back to quality first shows every pixel a level off, so
        // the pixels the fast frame left in place are driven again.
        Timer {
            id: nudgeTimer

            interval: DeviceProfile.einkNudgeMs
            onTriggered: einkOutput.nudge = 0
        }
        Connections {
            function onRefreshModeChanged() {
                if (Display.refreshMode !== "fast") {
                    if (einkOutput.binary > 0 && Display.refreshMode === "quality" && DeviceProfile.einkNudgeMs > 0) {
                        einkOutput.nudge = 1;
                        nudgeTimer.restart();
                    }
                    einkOutput.binary = 0;
                }
            }

            target: Display
        }
        Connections {
            function onAfterAnimating() {
                einkOutput.binary = Display.refreshMode === "fast" ? 1 : 0;
            }

            target: einkOutput.Window.window
        }
    }

    // Most of the screen changes on a state change: the panel clears its
    // ghosts once it rests. Not for the PIN pad, which is typed on at once;
    // unlocking clears.
    onStateChanged: {
        if (MColors.eink && state !== "pinEntry")
            Display.contentReplaced();
    }
    on_LockedChanged: if (MColors.eink && !_locked)
        Display.unlocked()
    // The PIN pad came up (a swipe, a banner tapped): the lock screen is in use.
    onShowPinScreenChanged: if (showPinScreen)
        lockScreen.engaged()

    Connections {
        function onCurrentAppIdChanged() {
            Display.contentReplaced();
        }

        enabled: MColors.eink
        target: UIStore
    }
    Timer {
        id: screenshotTimer
        property string path: ""
        repeat: false
        onTriggered: {
            if (!path) {
                Qt.quit();
                return;
            }
            if (typeof ScreenshotService !== "undefined" && ScreenshotService) {
                // ScreenshotService.shellWindow was already set on
                // root Component.onCompleted (see line ~132), so the
                // C++ side knows which QQuickWindow to grab. The grab
                // captures every layer the shell is rendering,
                // including embedded WebEngineView surfaces from app
                // processes.
                const ok = ScreenshotService.saveScreenshotTo(path);
                if (!ok)
                    Logger.warn("Shell", "saveScreenshotTo returned false for " + path);
            } else {
                Logger.warn("Shell", "ScreenshotService unavailable for headless capture");
            }
            // Give the file write a beat before quitting so the harness
            // doesn't race the truncated file.
            Qt.callLater(() => Qt.callLater(() => Qt.quit()));
        }
    }

    Timer {
        id: startOnTimer
        property string surface: ""
        property bool seedDemo: false
        property bool seedCall: false
        property string demoPermissionApp: ""
        property string demoPermissionId: ""
        interval: 600
        repeat: false
        onTriggered: {
            if (demoPermissionApp.length > 0 && demoPermissionId.length > 0 && typeof PermissionManager !== "undefined" && PermissionManager) {
                SessionStore.unlock();
                // Revoke first so a stored answer doesn't short-circuit the
                // prompt. Protected apps never prompt: pass an unprotected one.
                if (PermissionManager.revokePermission)
                    PermissionManager.revokePermission(demoPermissionApp, demoPermissionId);
                PermissionManager.requestPermission(demoPermissionApp, demoPermissionId);
                Logger.info("Shell", "demo-permission triggered: " + demoPermissionApp + ":" + demoPermissionId);
            }
            if (seedCall) {
                // Fake an active call so the lock-screen NowBar renders
                // for visual validation. Production paths never hit this.
                // Seed a matching contact first so the NowBar resolves to
                // "Maya Chen" rather than the raw number — the contact-
                // lookup path runs against ContactsManager via
                // PhoneApp.resolveContactName.
                if (typeof ContactsManager !== "undefined" && ContactsManager) {
                    const existing = ContactsManager.getContactByNumber ? ContactsManager.getContactByNumber("+1 415 555 0142") : null;
                    if (!existing || !existing.id)
                        ContactsManager.addContact("Maya Chen", "+1 415 555 0142", "maya@example.com");
                }
                Modem.simulateIncomingCall("+1 415 555 0142");
                Modem.simulateCallStateChange("active");
            }
            if (seedDemo) {
                NotificationService.addNotification("imessage", "Maya Chen", "Heading out, see you at 8 — saved a spot near the back.", "message");
                NotificationService.addNotification("calendar", "Design review", "Studio B · in 22m", "calendar");
                NotificationService.addNotification("linear", "Linear", "Devon assigned: investigate compositor frame timing when keyboard is shown over video.", "briefcase");
                NotificationService.addNotification("mail", "Cassandra Reyes", "Q4 retro — agenda + pre-reads attached. Lmk what you think.", "mail");
                NotificationService.addNotification("phone", "Missed call · Devon", "No voicemail left", "phone");
                // Toast subscribes to NotificationService.notificationReceived,
                // so seeding fires the toast queue. Suppress it for validation.
                notificationToast.toastQueue = [];
                notificationToast.currentToast = null;
                notificationToast.visible = false;
            }
            // Force-unlock so peekFlow / quickSettings overlays become
            // visible (their gates are `!SessionStore.isLocked`).
            if (surface) {
                SessionStore.unlock();
                if (surface === "hub") {
                    peekFlow.openPeek();
                } else if (surface === "quicksettings") {
                    UIStore.openQuickSettings();
                } else if (surface.indexOf("app:") === 0) {
                    const appId = surface.substring(4);
                    const app = AppModel.findById ? AppModel.findById(appId) : null;
                    const appName = app && app.name ? app.name : appId;
                    const appIcon = app && app.icon ? app.icon : "";
                    UIStore.openApp(appId, appName, appIcon);
                } else if (surface.indexOf("switcher:") === 0) {
                    startOnSwitcher.apps = surface.substring(9).split(",");
                    startOnSwitcher.start();
                }
                Logger.info("Shell", "start-on=" + surface + " triggered");
            }
        }
    }
    // --start-on=switcher:<id>,<id>,...: open each app in turn, then the switcher.
    Timer {
        id: startOnSwitcher
        property var apps: []
        interval: 3000
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            if (apps.length === 0) {
                stop();
                shell.handleHomeKey();
                return;
            }
            const app = AppModel.findById ? AppModel.findById(apps[0]) : null;
            UIStore.openApp(apps[0], app && app.name ? app.name : apps[0], app && app.icon ? app.icon : "");
            apps = apps.slice(1);
        }
    }
    onWidthChanged: {
        if (Constants.screenWidth > 0)
            resizeDebounceTimer.restart();
    }
    onHeightChanged: {
        if (Constants.screenHeight > 0)
            resizeDebounceTimer.restart();
    }
    // Pass --skip-lock on the command line to force shell straight to
    // "home" state — used during the Active Frames home redesign while
    // the lock+unlock interaction is being revisited. Production paths
    // (no flag) are unchanged.
    readonly property bool _skipLock: Qt.application.arguments.indexOf("--skip-lock") >= 0
    // --skip-lock is the validation-harness shortcut around the lock+OOBE path.
    // Earlier it hard-pinned to "home" which silently broke --start-on=app:<id>
    // captures (UIStore.openApp toggles appWindowOpen but the state binding
    // ignored it). Honor the app-window state even under skip-lock.
    state: _skipLock ? (UIStore.appWindowOpen ? "app" : "home") : (SettingsManagerCpp.firstRunComplete ? (SessionStore.showLockScreen ? (showPinScreen ? "pinEntry" : "locked") : (UIStore.appWindowOpen ? "app" : "home")) : "home")
    Keys.onPressed: event => {
        if ((event.key === Qt.Key_Space) && (event.modifiers & Qt.ControlModifier)) {
            Logger.debug("Shell", "Cmd+Space pressed - Opening Universal Search");
            UIStore.toggleSearch();
            HapticManager.light();
            event.accepted = true;
        } else if ((event.key === Qt.Key_K) && (event.modifiers & Qt.ControlModifier)) {
            Logger.debug("Shell", "Cmd+K pressed - Toggling Virtual Keyboard");
            virtualKeyboard.active = !virtualKeyboard.active;
            HapticManager.light();
            event.accepted = true;
        } else if (event.key === Qt.Key_Menu) {
            Logger.debug("Shell", "Menu key pressed - Toggling Virtual Keyboard");
            virtualKeyboard.active = !virtualKeyboard.active;
            HapticManager.light();
            event.accepted = true;
        } else if ((event.key === Qt.Key_3) && (event.modifiers & Qt.ControlModifier) && (event.modifiers & Qt.ShiftModifier)) {
            Logger.debug("Shell", "Ctrl+Shift+3 pressed - Taking Screenshot");
            screenshotFlash.trigger();
            ScreenshotService.captureScreen(shell);
            HapticManager.medium();
            event.accepted = true;
        } else if ((event.key === Qt.Key_V) && (event.modifiers & Qt.ControlModifier) && (event.modifiers & Qt.ShiftModifier)) {
            Logger.debug("Shell", "Cmd+Shift+V pressed - Opening Clipboard Manager");
            UIStore.openClipboardManager();
            HapticManager.light();
            event.accepted = true;
        } else if (shell.state === "home" && !UIStore.searchOpen && !UIStore.appWindowOpen) {
            if (speedKey.letter !== "") {
                // Another key while one is held: that was typing, not a hold.
                if (!event.isAutoRepeat)
                    speedKey.search(event.text);
                event.accepted = true;
            } else if (event.text.length === 1 && /[a-z]/i.test(event.text) && !(event.modifiers & Qt.AltModifier) && speedKey.app(event.text) !== "") {
                speedKey.letter = event.text;
                speedKey.restart();
                event.accepted = true;
            } else if (event.text.length > 0 && event.text.match(/[a-zA-Z0-9]/)) {
                Logger.info("Shell", "Global search triggered with: '" + event.text + "'");
                UIStore.openSearch();
                Qt.callLater(function () {
                    universalSearch.appendToSearch(event.text);
                });
                event.accepted = true;
            }
        }
    }
    Keys.onReleased: event => {
        if (speedKey.letter !== "" && !event.isAutoRepeat && event.text.toLowerCase() === speedKey.letter.toLowerCase()) {
            speedKey.search("");
            event.accepted = true;
        }
    }

    // Holding a letter on the home screen opens its app, as BlackBerry's
    // speed keys did; a tap still starts a search with it.
    Timer {
        id: speedKey

        property string letter: ""

        function app(key) {
            const id = String((SettingsManagerCpp.speedKeys || {})[key.toLowerCase()] || "");
            return id !== "" && AppModel.findById && AppModel.findById(id) ? id : "";
        }

        function search(more) {
            const text = letter + more;
            stop();
            letter = "";
            UIStore.openSearch();
            Qt.callLater(() => universalSearch.appendToSearch(text));
        }

        interval: 450
        onTriggered: {
            const id = app(letter);
            letter = "";
            const entry = AppModel.findById(id);
            HapticManager.medium();
            UIStore.openApp(id, entry && entry.name ? entry.name : id, entry && entry.icon ? entry.icon : "");
        }
    }
    states: [
        State {
            name: "locked"

            PropertyChanges {
                lockScreen.visible: true
                lockScreen.enabled: true
            }

            StateChangeScript {
                script: {
                    lockScreen.swipeProgress = 0;
                    shell.sessionOpen = SessionStore.checkSession();
                }
            }

            // With a PIN to enter, the pad fades in as the lock screen lifts.
            PropertyChanges {
                pinScreen.visible: !shell.sessionOpen
                pinScreen.enabled: false
                pinScreen.opacity: shell.sessionOpen ? 0 : Math.pow(lockScreen.swipeProgress, 0.7)
            }

            PropertyChanges {
                mainContent.visible: shell.sessionOpen
                mainContent.enabled: false
                mainContent.opacity: shell.sessionOpen ? Math.pow(lockScreen.swipeProgress, 0.7) : 0
                // Home rises into place under the lifting lock screen.
                mainContent.scale: 0.94 + 0.06 * lockScreen.swipeProgress
            }

            PropertyChanges {
                appWindow.visible: false
            }

            // Only Quick Settings over the lock screen: the bar closes it.
            // The swipe brings it in with the home screen, still to the
            // touch until the swipe is done; the PIN pad has none.
            PropertyChanges {
                navBar.visible: Constants.navBarShown && (UIStore.quickSettingsHeight > 0 || (lockScreen.swipeProgress > 0 && shell.sessionOpen))
                navBar.opacity: UIStore.quickSettingsHeight > 0 ? 1 : Math.pow(lockScreen.swipeProgress, 0.7)
                navBar.enabled: UIStore.quickSettingsHeight > 0
                navBar.pinScreenMode: lockScreen.swipeProgress > 0 && !shell.sessionOpen
            }
        },
        State {
            name: "pinEntry"

            PropertyChanges {
                lockScreen.visible: false
                lockScreen.enabled: false
            }

            PropertyChanges {
                pinScreen.visible: true
                pinScreen.enabled: true
                pinScreen.opacity: 1
            }

            PropertyChanges {
                mainContent.visible: false
                mainContent.enabled: false
                mainContent.opacity: 0
            }

            PropertyChanges {
                appWindow.visible: false
            }

            // The pad has the whole screen, as at boot. The bar comes only to
            // close Quick Settings or the password's keyboard.
            PropertyChanges {
                navBar.visible: Constants.navBarShown && (UIStore.quickSettingsHeight > 0 || virtualKeyboard.active)
                navBar.pinScreenMode: true
            }
        },
        State {
            name: "home"

            StateChangeScript {
                script: {
                    shell.forceActiveFocus();
                }
            }

            PropertyChanges {
                lockScreen.visible: false
                lockScreen.enabled: false
            }

            PropertyChanges {
                pinScreen.visible: false
                pinScreen.enabled: false
                pinScreen.opacity: 0
            }

            PropertyChanges {
                mainContent.visible: true
                mainContent.enabled: true
                mainContent.opacity: 1
            }

            PropertyChanges {
                appWindow.visible: false
            }

            PropertyChanges {
                navBar.visible: Constants.navBarShown
                navBar.pinScreenMode: false
            }
        },
        State {
            name: "app"

            // Back from home, the switcher or the lock screen: the window in
            // front takes the keyboard again.
            StateChangeScript {
                script: {
                    appWindow.focusApp();
                }
            }

            PropertyChanges {
                lockScreen.visible: false
                lockScreen.enabled: false
            }

            PropertyChanges {
                pinScreen.visible: false
                pinScreen.enabled: false
            }

            PropertyChanges {
                // Home and the switcher stay drawn while a window grows out of them or shrinks onto a card.
                // They come up as the finger lands on the bar, before it moves the window.
                mainContent.visible: backExit.running || appWindow.zooming || appWindowContainer.dock > 0 || ((navBar.touched || navBar.backProgress > 0) && !MMotion.instant)
                mainContent.enabled: false
            }

            PropertyChanges {
                appWindow.visible: true
            }

            PropertyChanges {
                statusBar.visible: true
                statusBar.z: shell.statusBarZ
            }

            PropertyChanges {
                navBar.visible: Constants.navBarShown
                navBar.pinScreenMode: false
            }
        }
    ]
    transitions: [
        Transition {
            from: "locked"
            to: "home"

            // An unlock that skipped the swipe (PIN, D-Bus) still lifts the
            // lock screen off a rising home instead of cutting to it.
            SequentialAnimation {
                ParallelAnimation {
                    NumberAnimation {
                        target: lockScreen
                        property: "swipeProgress"
                        to: 1
                        duration: MMotion.reduceMotion || lockScreen.swipeProgress >= 1 ? 0 : MMotion.moderate
                        easing.type: Easing.OutCubic
                    }
                    NumberAnimation {
                        targets: [mainContent, navBar]
                        properties: "opacity,scale"
                        duration: MMotion.reduceMotion || lockScreen.swipeProgress >= 1 ? 0 : MMotion.moderate
                        easing.type: Easing.OutCubic
                    }
                }
                PropertyAction {
                    target: lockScreen
                    property: "visible"
                    value: false
                }
            }
        },
        Transition {
            from: "locked"
            to: "pinEntry"

            // The lock screen stays up until the pad has faded in over it.
            SequentialAnimation {
                ParallelAnimation {
                    NumberAnimation {
                        target: lockScreen
                        property: "swipeProgress"
                        to: 1
                        duration: MMotion.reduceMotion || lockScreen.swipeProgress >= 1 ? 0 : MMotion.moderate
                        easing.type: Easing.OutCubic
                    }
                    NumberAnimation {
                        target: pinScreen
                        property: "opacity"
                        duration: MMotion.reduceMotion || pinScreen.opacity >= 1 ? 0 : MMotion.moderate
                        easing.type: Easing.OutCubic
                    }
                }
                PropertyAction {
                    target: lockScreen
                    property: "visible"
                    value: false
                }
            }
        },
        Transition {
            from: "pinEntry"
            to: "home"

            // Home rises under the fading pad, as it does under the swipe.
            SequentialAnimation {
                ParallelAnimation {
                    NumberAnimation {
                        target: pinScreen
                        property: "opacity"
                        to: 0
                        duration: MMotion.ms(MMotion.moderate)
                        easing.type: Easing.OutCubic
                    }
                    NumberAnimation {
                        target: mainContent
                        property: "opacity"
                        from: 0
                        duration: MMotion.ms(MMotion.moderate)
                        easing.type: Easing.OutCubic
                    }
                    NumberAnimation {
                        target: mainContent
                        property: "scale"
                        from: 0.94
                        to: 1
                        duration: MMotion.ms(MMotion.moderate)
                        easing.type: Easing.OutCubic
                    }
                }

                PropertyAction {
                    target: pinScreen
                    property: "visible"
                    value: false
                }
            }
        }
    ]

    MouseArea {
        id: cursorTracker

        anchors.fill: parent
        z: 10000
        acceptedButtons: Qt.NoButton
        hoverEnabled: true
        enabled: true
        focus: false
        onPositionChanged: mouse => {
            idleScreenTimer.rearm();
            mouse.accepted = false;
        }
        onPressed: mouse => {
            idleScreenTimer.rearm();
            mouse.accepted = false;
        }
        onReleased: mouse => {
            mouse.accepted = false;
        }
        onClicked: mouse => {
            mouse.accepted = false;
        }
    }

    // Global idle screen-off + lock. SettingsManager.screenTimeout defaults
    // to 30 s; if the user is past the lock screen and the device sits idle
    // for that long, blank the panel and re-lock. Once locked, the lock
    // screen's own idleTimer takes over: a wake that isn't followed by an
    // unlock goes back off after its 10 s glance.
    //
    // Reset triggers (cursorTracker.onPositionChanged + onPressed) fire on
    // ANY touch / pointer activity inside the shell's coordinate space — the
    // MouseArea sits at z: 10000 and propagates events down (mouse.accepted
    // = false) so apps still see the input. Inhibitors (video playback via
    // zwp_idle_inhibit_manager_v1, active calls) postpone the blank by one
    // full cycle so we don't blank during a YouTube video or mid-call.
    Timer {
        id: idleScreenTimer

        property int defaultIntervalMs: 30000
        // 0 = Never (user-selectable in Settings → Display & Brightness).
        // QML Timer with interval 0 fires on next tick, so gate `running`
        // on a positive interval — otherwise selecting "Never" would
        // blank the screen immediately.
        readonly property int screenTimeout: SettingsManagerCpp ? SettingsManagerCpp.screenTimeout : defaultIntervalMs
        // Setup is read, not glanced at: it blanks after ten minutes at the soonest.
        readonly property bool inSetup: SettingsManagerCpp && !SettingsManagerCpp.firstRunComplete
        readonly property int effectiveInterval: inSetup && screenTimeout > 0 ? Math.max(screenTimeout, 600000) : screenTimeout

        readonly property bool armed: effectiveInterval > 0 && Display.screenOn && (!SessionStore.isLocked || inSetup) && !AlarmManagerCpp.hasActiveAlarm

        // restart() on activity would start a timer whose `running` binding
        // says no ("Never", locked, screen off) and break that binding for
        // good, so every start and reset goes through rearm().
        function rearm() {
            if (armed)
                restart();
            else
                stop();
        }

        // The next cycle dims first again, unless the hold is still there.
        function postpone() {
            dimState.restore();
            rearm();
            if (running)
                idleDimTimer.restart();
        }

        interval: effectiveInterval > 0 ? effectiveInterval : defaultIntervalMs
        repeat: false
        onArmedChanged: rearm()
        Component.onCompleted: rearm()
        onTriggered: {
            const inhibitor = shell.compositor ? shell.compositor.idleInhibitor() : "";
            if (inhibitor) {
                Logger.warn("Shell", "Idle blank postponed: " + inhibitor + " inhibits idle");
                idleScreenTimer.postpone();
                return;
            }
            if (Power.hasActiveCalls) {
                Logger.warn("Shell", "Idle blank postponed: a call is active");
                idleScreenTimer.postpone();
                return;
            }
            SessionStore.isLocked = true;
            nightshade.idle("idle timer (" + idleScreenTimer.interval + "ms)");
        }
    }

    Binding {
        target: SessionStore
        property: "lockDelay"
        value: SettingsManagerCpp ? SettingsManagerCpp.autoLockTimeout : 0
    }

    // ── Idle DIM warning (PWR-5) ────────────────────────────────
    // Fires `dimAdvanceMs` BEFORE idleScreenTimer to dim the backlight
    // to a fraction of its current level. Gives the user a visible
    // warning that the screen is about to blank, and saves continuous
    // backlight power even before the full screen-off engages — the L5
    // panel at 255/255 draws ~0.5 W; at 64/255 it's ~0.2 W. A third of
    // the timeout, at most 30 s: 10 s before the default 30 s blank.
    //
    // On any user activity, dimRestore() returns the backlight to its
    // pre-dim level and re-arms idleScreenTimer. The dim is purely
    // ephemeral state — it does NOT touch SettingsManagerCpp/the
    // persisted user brightness preference.
    QtObject {
        id: dimState

        property real preDimBrightness: -1
        property bool dimmed: false

        readonly property real dimFraction: 0.25
        readonly property int dimAdvanceMs: Math.min(30000, idleScreenTimer.effectiveInterval / 3)

        function dim() {
            if (dimmed || !SystemControlStore || !Display.screenOn)
                return;
            preDimBrightness = SystemControlStore.brightness;
            if (preDimBrightness <= 0)
                return;
            const target = Math.max(5, Math.round(preDimBrightness * dimFraction));
            Logger.info("Shell", "Idle dim — " + preDimBrightness + " → " + target);
            SystemControlStore.setBrightness(target);
            dimmed = true;
        }
        function restore() {
            if (!dimmed)
                return;
            Logger.info("Shell", "Idle dim restore — " + preDimBrightness);
            if (preDimBrightness > 0 && SystemControlStore)
                SystemControlStore.setBrightness(preDimBrightness);
            preDimBrightness = -1;
            dimmed = false;
        }
    }

    Timer {
        id: idleDimTimer

        readonly property int effectiveInterval: Math.max(5000, idleScreenTimer.effectiveInterval - dimState.dimAdvanceMs)

        interval: effectiveInterval
        // Only run when the main screen-off timer is armed AND we
        // haven't already dimmed (avoid re-firing during the dim
        // window).
        running: idleScreenTimer.running && !dimState.dimmed
        repeat: false
        // What postpones the blank keeps the screen bright too.
        onTriggered: {
            if ((shell.compositor && shell.compositor.idleInhibitor()) || Power.hasActiveCalls)
                return;
            dimState.dim();
        }
    }

    // Restore on any input. compositor.userActivity already wires to
    // idleScreenTimer.restart in the Component.onCompleted block — we
    // hook the same signal here for the dim restore. Re-arming the
    // restart on activity is the existing behaviour; we add the dim
    // un-dim alongside.
    Connections {
        target: shell.compositor
        ignoreUnknownSignals: true
        function onUserActivity() {
            dimState.restore();
        }

        function onKeyPressed() {
            nightshade.leave("");
            Display.keyboardUsed();
        }
    }

    // Power-key + system-level screen-on must ALSO restore the dim.
    // compositor.userActivity only fires for touch / wayland input, not
    // for KEY_POWER (which Power reads from /dev/input, and which turns
    // the screen on through Display). Without this hook, pressing the power key
    // restored bl_power=0 (screen on) but brightness stayed pinned at
    // the dim value (5-25%) — user perceived the screen as dead.
    Connections {
        target: Display
        ignoreUnknownSignals: true
        // A wake while the screen is already on (D-Bus, a call, an alarm)
        // is activity too: the idle timer would blank it moments later.
        function onScreenStateChanged(on) {
            if (on)
                idleScreenTimer.postpone();
        }
        function onScreenOnChanged() {
            if (Display.screenOn) {
                dimState.restore();
                // Re-arm idle timers from the moment of wake.
                idleScreenTimer.rearm();
            } else {
                // Off the app's surface: the window's reactivation at the
                // wake would hand the app the keyboard, and with it its
                // camera, behind the lock screen. Unlocking gives it back.
                shell.forceActiveFocus();
                UIStore.closeQuickSettings();
            }
        }
    }

    Timer {
        id: resizeDebounceTimer

        interval: 100
        onTriggered: {
            // Prefer ScreenMetricsCpp.dpi when available -- it honors the
            // MARATHON_FORCE_DPI override used for QEMU validation. Fall
            // back to Qt's pixelDensity-derived DPI on real hardware where
            // the env stays unset.
            var deviceDpi = (typeof ScreenMetricsCpp !== 'undefined' && ScreenMetricsCpp && ScreenMetricsCpp.dpi > 0) ? ScreenMetricsCpp.dpi : Screen.pixelDensity * 25.4;
            Constants.updateScreenSize(shell.width, shell.height, deviceDpi);
        }
    }

    Connections {
        function onDeepLinkRequested(appId, route, params) {
            if (!Tasks.launchAppWithRoute(appId, route, JSON.stringify(params || {})))
                Logger.warn("Shell", "Deep link not opened: " + appId + " " + route);
        }

        target: NavigationRouter
    }

    // Back to an out-of-process app is answered asynchronously; a refusal
    // closes the app, as an in-process "not handled" does in onSwipeBack.
    Connections {
        function onSystemBackUnhandled() {
            shell.backOutOfApp();
        }

        // The BlackBerry key in an app with no menu goes home.
        function onSystemMenuUnhandled() {
            if (!SessionStore.isLocked)
                shell.handleHomeKey();
        }

        // A step that moved the app's selection ticks; one left past its
        // edge goes on to Frames, as on the home grid.
        function onTrackpadStepAnswered(dx, dy, result) {
            if (result > 0) {
                HapticManager.light();
            } else if (result < 0 && dx < 0 && UIStore.appWindowOpen && !SessionStore.isLocked) {
                shell.handleHomeKey();
                pageView.trackpadStep(0, 0);
                pageView.holdTrackpad();
                HapticManager.light();
            }
        }
        target: Tasks
    }

    Comp.BatteryNotices {}

    Connections {
        function onLowStorage(freeBytes) {
            NotificationService.sendNotification("settings", qsTr("Storage almost full"), qsTr("%1 free. Open Settings to free up space.").arg(Qt.locale().formattedDataSize(freeBytes, 1)), {
                "category": "system",
                "priority": "high",
                "icon": "hard-drive",
                "persistent": true,
                "tag": "low-storage",
                "route": "storage"
            });
        }
        function onStorageRecovered() {
            NotificationService.dismissTagged("settings", "low-storage");
        }

        target: StorageMonitor
    }

    // A field in the previous app can't report losing focus, so switching apps drops the keyboard.
    Connections {
        function onCurrentAppIdChanged() {
            virtualKeyboard.active = false;
        }
        function onAppWindowOpenChanged() {
            if (!UIStore.appWindowOpen)
                virtualKeyboard.active = false;
        }
        target: UIStore
    }

    // Single-modal rule (iOS HIG / Material): only one backdropped
    // surface visible at a time. Wire new system modals here too.
    Connections {
        function onPromptActiveChanged() {
            if (PermissionManager.promptActive && UIStore.quickSettingsOpen)
                UIStore.closeQuickSettings();
        }
        target: PermissionManager
    }

    // The volume and assistant keys, read from /dev/input whichever window
    // has focus, locked or not. Volume works with the screen off without
    // waking it; held, it repeats.
    Connections {
        function onSideKeyPressed(key) {
            if (key === "assist") {
                if (shell.compositor)
                    shell.compositor.speedModifierHeld = DeviceProfile.speedKey === "assist";
                assistHoldTimer.restart();
                return;
            }
            if (key === "volumeUp") {
                shell.volumeUpPressed = true;
                if (shell.powerButtonPressed) {
                    // The power key's release is the combo's, not a lock.
                    powerButtonTimer.stop();
                    Logger.info("Shell", "Power + Volume Up combo - Taking Screenshot");
                    screenshotFlash.trigger();
                    ScreenshotService.captureScreen(shell);
                    return;
                }
            }
            if (shell.silenceRinging())
                return;
            shell.stepVolume(key);
            volumeRepeatTimer.key = key;
            volumeRepeatTimer.interval = 400;
            volumeRepeatTimer.restart();
        }

        function onSideKeyReleased(key) {
            if (key === "assist") {
                if (shell.compositor)
                    shell.compositor.speedModifierHeld = false;
                if (shell.assistOpenedApp) {
                    shell.assistOpenedApp = false;
                    return;
                }
                if (shell.compositor && shell.compositor.voiceKeyTyped) {
                    assistHoldTimer.stop();
                    return;
                }
                if (assistHoldTimer.running) {
                    assistHoldTimer.stop();
                    shell.runAssistAction(SettingsManagerCpp.assistKeyPress);
                }
                return;
            }
            if (key === "volumeUp")
                shell.volumeUpPressed = false;
            if (volumeRepeatTimer.key === key)
                volumeRepeatTimer.stop();
        }

        target: Power
    }

    Timer {
        id: volumeRepeatTimer

        property string key: ""

        repeat: true
        onTriggered: {
            interval = 120;
            shell.stepVolume(key);
        }
    }

    Timer {
        id: assistHoldTimer

        interval: 500
        onTriggered: {
            if (!(shell.compositor && shell.compositor.voiceKeyTyped))
                shell.runAssistAction(SettingsManagerCpp.assistKeyHold);
        }
    }

    // The power key, read from /dev/input whichever window has focus. A
    // press while the screen is off wakes it at once, as a finger may rest on
    // a key that is also the sensor; a short press locks and blanks it; a long
    // one opens the power menu.
    Connections {
        function onPowerKeyPressed(device) {
            shell.powerButtonPressed = true;
            fingerprintKey.keyDown();
            HapticManager.medium();
            if (shell.volumeUpPressed) {
                Logger.info("Shell", "Power + Volume Up combo - Taking Screenshot");
                screenshotFlash.trigger();
                ScreenshotService.captureScreen(shell);
            } else if (!Display.screenOn) {
                Display.turnScreenOn("power key on " + device);
            } else if (!Display.nightshade && !Display.sleepScreen) {
                powerButtonTimer.start();
            }
        }

        function onPowerKeyReleased(device) {
            shell.powerButtonPressed = false;
            fingerprintKey.keyUp();
            if (powerButtonTimer.running) {
                powerButtonTimer.stop();
                if (!fingerprintKey.shortPressLocks())
                    return;
                SessionStore.lock();
                Display.turnScreenOff("power key on " + device);
            } else if (Display.nightshade) {
                nightshade.leave("");
            } else if (!Display.screenOn || Display.sleepScreen) {
                Display.turnScreenOn("power key on " + device);
            }
        }

        function onWakeTapped() {
            if (!Display.screenOn && SettingsManagerCpp.doubleTapToWake)
                Display.turnScreenOn("double tap");
        }

        // A flip cover: closing it locks and blanks, opening it wakes.
        function onLidChanged(closed) {
            if (closed) {
                fingerprintKey.blankAsked();
                SessionStore.lock();
                Display.turnScreenOff("lid closed");
            } else if (Display.nightshade) {
                nightshade.leave("");
            } else if (!Display.screenOn) {
                Display.turnScreenOn("lid opened");
            }
        }

        target: Power
    }

    Connections {
        // marathon CLI `qs` verb → NavigationObject (D-Bus) → Tasks.
        // Lets a dev host drive the shade over IPC; top-edge touch injection
        // never reaches statusBarDragArea. mode: 0 hide, 1 show, 2 toggle.
        function onQuickSettingsRequested(mode) {
            if (mode === 0)
                UIStore.closeQuickSettings();
            else if (mode === 2)
                UIStore.toggleQuickSettings();
            else
                UIStore.openQuickSettings();
        }

        function onShowRequested(appId, name, icon, kind, surfaceId) {
            UIStore.closeSearch();
            UIStore.closeQuickSettings();
            appWindow.show(appId, name, icon, kind, surfaceId >= 0 && shell.compositor ? shell.compositor.shellSurfaceById(surfaceId) : null, surfaceId);
        }

        // From Keel or D-Bus, home is home: nothing stays over the pages.
        function onHomeRequested(switcher) {
            UIStore.closeSearch();
            UIStore.closeQuickSettings();
            UIStore.closeClipboardManager();
            virtualKeyboard.active = false;
            shell.handleHomeKey();
            if (!switcher) {
                pageView.currentIndex = 2;
            }
        }

        target: Tasks
    }

    // Management ends when an app comes up or the phone locks.
    Connections {
        function onAppWindowOpenChanged() {
            if (UIStore.appWindowOpen)
                pageView.appEditing = false;
        }

        target: UIStore
    }

    Connections {
        function onIsLockedChanged() {
            pageView.appEditing = false;
        }

        target: SessionStore
    }

    Connections {
        // A finger that matched opens the session: the lift shows home, not the PIN pad.
        function onSwipeProgressChanged() {
            if (shell.state === "locked")
                shell.sessionOpen = fingerprintKey.unlocking || SessionStore.checkSession();
        }

        target: lockScreen
    }

    Connections {
        function onScreenOnChanged() {
            if (Display.screenOn && shell.state === "locked")
                shell.sessionOpen = fingerprintKey.unlocking || SessionStore.checkSession();
        }

        target: Display
    }

    Comp.ShellInitialization {
        id: shellInitialization

        turner: sceneTurn
    }

    transform: Rotation {
        origin.x: shell.width / 2
        origin.y: shell.height / 2
        angle: sceneTurn.liveAngle
    }

    // Beside the shell in the window's content item, so it can capture it.
    Comp.SceneTurn {
        id: sceneTurn

        parent: shell.parent
        source: shell
        compositor: shell.compositor
        ready: shell.state !== "app" || !dockCorners.surface || dockCorners.surface.bufferFits
    }

    // E-paper: no wallpaper. The panel cannot show a photo's tones while
    // anything moves over it, so the shell sits on plain paper.
    Item {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: shell.appCoversWallpaper ? Constants.statusBarHeight : parent.height
        clip: true
        visible: !MColors.eink
        z: Constants.zIndexBackground

        Image {
            id: wallpaperImage
            width: shell.width
            height: shell.height
            source: MColors.wallpaper(SettingsManagerCpp.wallpaperPath)
            // Decoded off the GUI thread at the screen's size; a new one
            // replaces the old once ready.
            sourceSize: Qt.size(width, height)
            asynchronous: true
            retainWhileLoading: true
            fillMode: Image.PreserveAspectCrop
            opacity: shell.wallpaperCovered || shell.appFullscreen ? 0 : 1
        }
    }

    // Dither overlay.
    // 64×64 noise tile @ 4 % opacity adds ~1 LSB jitter per pixel,
    // enough to break the gradient banding on 18 bpp DPI panels
    // (HyperPixel 4.0 Square on the Hackberry CM5). No-op cost on
    // higher bit-depth panels; barely visible.
    Image {
        anchors.fill: parent
        source: "file:///usr/share/marathon-shell/wallpapers/dither-noise.png"
        fillMode: Image.Tile
        opacity: shell.wallpaperCovered || shell.appCoversWallpaper ? 0 : 0.04
        smooth: false
        cache: true
        visible: DeviceProfile.panelDither && !MColors.eink
        z: Constants.zIndexBackground + 1
    }

    Column {
        id: mainContent

        anchors.fill: parent
        z: Constants.zIndexMainContent

        Item {
            width: parent.width
            height: Constants.statusBarHeight
        }

        Item {
            width: parent.width
            height: parent.height - Constants.statusBarHeight - Constants.safeAreaBottom
            z: Constants.zIndexMainContent + 10

            // Pages: 0 the Hub, 1 Active Frames (the task switcher), 2+ the app grid.
            MarathonPageView {
                id: pageView

                anchors.fill: parent
                z: Constants.zIndexMainContent + 10
                isGestureActive: navBar.isAppOpen && shell.isTransitioningToActiveFrames
                compositor: shell.compositor
                hubBackdrops: [wallpaperImage]
                onCurrentPageChanged: {
                    Logger.nav("page" + shell.currentPage, "page" + currentPage, "navigation");
                    if (currentPage >= 0) {
                        shell.currentPage = pageView.internalAppGridPage;
                        shell.totalPages = pageView.pageCount;
                    } else {
                        shell.currentPage = currentPage;
                    }
                }
                onPageCountChanged: shell.totalPages = pageView.pageCount
                onInternalAppGridPageChanged: {
                    if (pageView.currentPage >= 0) {
                        shell.currentPage = pageView.internalAppGridPage;
                        Logger.debug("Shell", "Internal app grid page changed to: " + pageView.internalAppGridPage);
                    }
                }
                onAppLaunched: app => {
                    Tasks.launchApp(typeof app === "string" ? app : app.id);
                }
                onUninstallFailed: name => errorToast.show(qsTr("%1 wasn't uninstalled").arg(name), qsTr("Try again from its app info."), "x")
                Component.onCompleted: {
                    shell.totalPages = pageView.pageCount;
                }
            }

            Item {
                id: bottomSection

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: bottomBar.height
                z: Constants.zIndexBottomSection
                // The Hub's weather sheet covers the page, this bar included.
                visible: !pageView.hubOverlayOpen

                MarathonBottomBar {
                    id: bottomBar

                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    opacity: pageView.appEditing ? 0 : 1
                    enabled: !pageView.appEditing

                    Behavior on opacity {
                        NumberAnimation {
                            duration: MMotion.reduceMotion ? 0 : MMotion.durationFor("modal")
                            easing.type: Easing.OutCubic
                        }
                    }
                    currentPage: shell.currentPage
                    totalPages: shell.totalPages
                    showNotifications: shell.currentPage > 0
                    onAppLaunched: app => {
                        Tasks.launchApp(typeof app === "string" ? app : app.id);
                    }
                    onPageNavigationRequested: page => {
                        Logger.info("BottomBar", "Navigation requested to page: " + page);
                        pageView.navigateToPage(page);
                    }
                }

                // Management's way out, where the thumb already is.
                Rectangle {
                    objectName: "appEditDone"
                    anchors.centerIn: bottomBar
                    width: doneLabel.implicitWidth + 2 * Silica.Theme.paddingLarge
                    height: Silica.Theme.itemSizeExtraSmall
                    radius: height / 2
                    color: doneArea.pressed ? MColors.marathonTeal : MColors.marathonTealBright
                    opacity: pageView.appEditing ? 1 : 0
                    scale: pageView.appEditing ? 1 : 0.8
                    visible: opacity > 0

                    Behavior on opacity {
                        NumberAnimation {
                            duration: MMotion.reduceMotion ? 0 : MMotion.durationFor("modal")
                            easing.type: Easing.OutCubic
                        }
                    }
                    Behavior on scale {
                        NumberAnimation {
                            duration: MMotion.reduceMotion ? 0 : MMotion.durationFor("modal")
                            easing.type: Easing.OutCubic
                        }
                    }

                    Text {
                        id: doneLabel

                        anchors.centerIn: parent
                        text: qsTr("Done")
                        color: MColors.textOnAccent
                        font.family: MTypography.fontFamily
                        font.pixelSize: MTypography.sizeBody
                        font.weight: MTypography.weightDemiBold
                    }

                    MouseArea {
                        id: doneArea

                        anchors.fill: parent
                        onClicked: {
                            HapticManager.light();
                            pageView.appEditing = false;
                        }
                    }

                    Accessible.role: Accessible.Button
                    Accessible.name: doneLabel.text
                    Accessible.ignored: !visible
                    Accessible.onPressAction: pageView.appEditing = false
                }
            }
        }

        Item {
            width: parent.width
            height: Constants.safeAreaBottom
        }
    }

    MarathonStatusBar {
        id: statusBar

        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        z: shell.statusBarZ
        underlay: shell.quickSettingsCover
        // Never without the mark of a microphone, camera or location in use.
        opacity: shell.appFullscreen && statusBar.privacyColors.length === 0 ? 0 : 1

        Behavior on opacity {
            enabled: shell.state === "app"

            BarFade {}
        }
    }

    component BarFade: NumberAnimation {
        duration: MMotion.durationFor("hover")
        easing.type: MMotion.easingFor("hover")
    }

    // Who is using the microphone, camera or location: the privacy dot's tap.
    Rectangle {
        id: privacyPanel

        property bool shown: false

        function names(users, kind) {
            const known = {
                "deckard-camera": qsTr("Android"),
                "q25-speech": qsTr("Phone call"),
                "pipewire": qsTr("An app"),
                "wireplumber": qsTr("An app")
            };
            const out = users.map(u => {
                const app = AppModel.findById ? AppModel.findById(u) : null;
                return app && app.name ? app.name : known[u] || u;
            });
            if (out.length === 0)
                out.push(kind === "microphone" && Modem.callState === "active" ? qsTr("Phone call") : qsTr("The system"));
            return out.filter((n, i) => out.indexOf(n) === i).join(", ");
        }

        anchors.top: statusBar.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width - 2 * Silica.Theme.horizontalPageMargin, Silica.Theme.itemSizeHuge * 4)
        height: privacyRows.height + 2 * Silica.Theme.paddingLarge
        radius: Silica.Theme.paddingLarge
        color: MColors.badge
        border.width: 1
        border.color: Silica.Theme.rgba(Silica.Theme.primaryColor, MColors.eink ? 1 : 0.15)
        visible: shown && statusBar.privacyColors.length > 0
        z: Constants.zIndexStatusBarDrag + 1
        onVisibleChanged: if (visible)
            privacyHide.restart()

        Timer {
            id: privacyHide

            interval: 5000
            onTriggered: privacyPanel.shown = false
        }
        MouseArea {
            anchors.fill: parent
            onClicked: privacyPanel.shown = false
        }
        Column {
            id: privacyRows

            x: Silica.Theme.paddingLarge
            y: Silica.Theme.paddingLarge
            width: parent.width - 2 * x
            spacing: Silica.Theme.paddingMedium

            Repeater {
                model: [
                    {
                        "on": Privacy.microphone,
                        "color": "#ff3b30",
                        "label": qsTr("Microphone"),
                        "who": privacyPanel.names(Privacy.microphoneUsers, "microphone")
                    },
                    {
                        "on": Privacy.camera,
                        "color": "#ff9500",
                        "label": qsTr("Camera"),
                        "who": privacyPanel.names(Privacy.cameraUsers, "camera")
                    },
                    {
                        "on": typeof LocationManager !== "undefined" && LocationManager && LocationManager.active,
                        "color": "#0a84ff",
                        "label": qsTr("Location"),
                        "who": privacyPanel.names(typeof LocationManager !== "undefined" && LocationManager ? LocationManager.users : [], "location")
                    }
                ]

                Row {
                    id: privacyRow

                    required property var modelData

                    visible: modelData.on
                    width: privacyRows.width
                    spacing: Silica.Theme.paddingMedium

                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Silica.Theme.paddingMedium
                        height: width
                        radius: width / 2
                        color: privacyRow.modelData.color
                    }
                    Silica.Label {
                        width: parent.width - Silica.Theme.paddingMedium * 2
                        wrapMode: Text.Wrap
                        font.pixelSize: Silica.Theme.fontSizeSmall
                        text: qsTr("%1: %2").arg(privacyRow.modelData.label).arg(privacyRow.modelData.who)
                    }
                }
            }
        }
    }

    MarathonNavBar {
        id: navBar

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        z: shell.promptActive ? permissionDialog.z + 1 : filePicker.visible ? filePicker.z + 1 : shareSheet.visible || appChooser.visible ? shareSheet.z + 1 : Constants.zIndexNavBarApp
        opacity: shell.appFullscreen ? 0 : 1
        isAppOpen: UIStore.appWindowOpen || UIStore.settingsOpen
        shadeOnly: SessionStore.isLocked && shell.state !== "pinEntry" && lockScreen.swipeProgress === 0
        keyboardVisible: virtualKeyboard.active
        searchActive: UIStore.searchOpen
        pilotEnabled: PilotClient.available && SettingsManagerCpp.firstRunComplete && !SessionStore.isLocked && !navBar.pinScreenMode && !virtualKeyboard.active && !UIStore.quickSettingsOpen && !UIStore.searchOpen

        Behavior on opacity {
            enabled: shell.state === "app"

            BarFade {}
        }

        onPilotRequested: {
            pilotGlow.light();
            // The Wayland client is the app itself, not its sandbox or Keel host.
            const s = UIStore.appWindowOpen && appWindow.waylandSurface ? (appWindow.waylandSurface.surface || appWindow.waylandSurface) : null;
            PilotClient.showSheetFor(s && s.client ? s.client.processId : 0);
        }
        onToggleKeyboard: {
            Logger.info("Shell", "Keyboard button clicked, current: " + virtualKeyboard.active);
            virtualKeyboard.active = !virtualKeyboard.active;
            Logger.info("Shell", "Keyboard toggled to: " + virtualKeyboard.active);
        }
        onToggleSearch: {
            Logger.info("Shell", "Search button clicked from nav bar");
            shell.dismissSheets();
            UIStore.toggleSearch();
            HapticManager.light();
        }
        onSwipeLeft: {
            if (shell.promptActive) {
                shell.denyPermissionPrompt();
                return;
            }
            // Left is back: an open overlay closes before the pages move.
            if (shell.closeOverlay())
                return;
            if (UIStore.appWindowOpen || UIStore.settingsOpen)
                return;

            if (pageView.currentIndex < pageView.count - 1) {
                pageView.incrementCurrentIndex();
            } else {
                pageView.nudgeAtBoundary(1);
            }
        }
        onSwipeRight: {
            if (keelDialogs.forward())
                return;
            if (UIStore.appWindowOpen) {
                var handled = shell.systemForward();
                if (handled)
                    return;
            }
            if (UIStore.appWindowOpen || UIStore.settingsOpen)
                return;

            if (pageView.currentIndex > 0) {
                pageView.decrementCurrentIndex();
            } else {
                pageView.nudgeAtBoundary(-1);
            }
        }
        onBackDragged: (progress, position) => {
            const dialog = keelDialogs.front();
            if (shell.compositor)
                shell.compositor.sendBackProgress(dialog ? dialog.surfaceId : appWindow.surfaceId, progress, position);
            shell.dragBack(progress);
        }
        onBackGestureEnded: {
            const dialog = keelDialogs.front();
            if (shell.compositor)
                shell.compositor.endBackGesture(dialog ? dialog.surfaceId : appWindow.surfaceId);
            shell.releaseBack();
        }
        onSwipeBack: {
            Logger.info("NavBar", "Back gesture detected");
            if (shell.promptActive) {
                shell.denyPermissionPrompt();
                return;
            }
            if (powerMenu.showing) {
                powerMenu.cancel();
                return;
            }
            // Apps never report a field losing focus, so back closes the keyboard first.
            if (virtualKeyboard.active) {
                virtualKeyboard.active = false;
                return;
            }
            if (shell.closeOverlay())
                return;
            // The app goes on from where the gesture left it.
            if (shell.backDragging) {
                shell.backDragging = false;
                if (UIStore.currentAppId.startsWith("deckard."))
                    backReturn.start();
                else
                    backSettle.restart();
            }
            var handled = shell.systemBack();
            if (!handled) {
                Logger.info("NavBar", "App didn't handle back, closing");
                shell.backOutOfApp();
            }
        }
        onShortSwipeUp: {
            shell.dismissPermissionPrompt();
            if (peekFlow.peekProgress > 0)
                peekFlow.closePeek();
            virtualKeyboard.active = false;
            if (pageView.appEditing) {
                pageView.appEditing = false;
                return;
            }
            Logger.gesture("NavBar", "shortSwipeUp", {
                "target": "home"
            });
            if (UIStore.appWindowOpen || UIStore.settingsOpen)
                shell.backOutOfApp();
            else
                // Hub=0, Frames=1, AppGrid pages start at index 2 (home).
                pageView.currentIndex = 2;
        }
        onLongSwipeUp: {
            shell.dismissPermissionPrompt();
            if (peekFlow.peekProgress > 0)
                peekFlow.closePeek();
            Logger.info("NavBar", "------- LONG SWIPE UP RECEIVED -------");
            virtualKeyboard.active = false;
            Logger.gesture("NavBar", "longSwipeUp", {
                "target": "activeFrames"
            });
            if (UIStore.appWindowOpen) {
                Logger.info("NavBar", "APP WINDOW OPEN - Minimizing to task switcher");
                Logger.info("NavBar", "  UIStore.appWindowOpen: " + UIStore.appWindowOpen);
                Logger.info("NavBar", "  UIStore.settingsOpen: " + UIStore.settingsOpen);
                Logger.info("NavBar", " Calling Tasks.minimizeForegroundApp()");
                var result = Tasks.minimizeForegroundApp();
                Logger.info("NavBar", "   Tasks.minimizeForegroundApp() returned: " + result);
                Logger.info("NavBar", "   Triggering snapIntoGridAnimation for smooth transition");
                snapIntoGridAnimation.startWithVelocity(-1500);
            } else {
                Logger.info("NavBar", "No app open - just navigating to task switcher");
                pageView.currentIndex = 1;
            }
            Logger.info("NavBar", "------- LONG SWIPE UP COMPLETE -------");
        }
        onStartPageTransition: {
            // The keyboard goes down as the app shrinks, as on iOS and Android.
            virtualKeyboard.active = false;
            shell.dismissSheets();
            if ((UIStore.appWindowOpen || UIStore.settingsOpen) && pageView.currentIndex !== 1) {
                pageView.currentIndex = 1;
            }
            WindowOrigins.revealCard(UIStore.currentAppId);
        }
        onMinimizeApp: {
            Logger.info("Shell", "NavBar minimize gesture detected");
            Tasks.minimizeForegroundApp();
            var initialVelocity = -1000;
            snapIntoGridAnimation.startWithVelocity(initialVelocity);
        }
    }

    MarathonPeek {
        id: peekFlow

        anchors.fill: parent
        visible: !SessionStore.isLocked
        z: Constants.zIndexPeek
        backdrops: UIStore.appWindowOpen ? [appWindowContainer] : [wallpaperImage, mainContent]

        // The Hub and Quick Settings never outlive a lock or an app launch.
        Connections {
            target: SessionStore
            function onIsLockedChanged() {
                if (SessionStore.isLocked)
                    peekFlow.closePeek();
            }
        }
        // Any launch brings an app forward, also over an app already open.
        Connections {
            target: Tasks
            function onAppLaunchStarted() {
                peekFlow.closePeek();
                UIStore.closeQuickSettings();
            }
            // Bringing forward an app that is already running.
            function onAppLaunchCompleted() {
                peekFlow.closePeek();
                UIStore.closeQuickSettings();
            }
        }
    }

    MouseArea {
        id: peekGestureCapture

        property real startX: 0
        property real lastX: 0

        anchors.left: parent.left
        anchors.top: parent.top
        // Over an app, the header's back indicator keeps its taps (as in MarathonPeek).
        anchors.topMargin: UIStore.appWindowOpen ? Constants.statusBarHeight + Silica.Theme.itemSizeLarge : 0
        anchors.bottom: parent.bottom
        width: Constants.spacingSmall
        z: Constants.zIndexPeekGesture
        visible: !SessionStore.isLocked && !peekFlow.isFullyOpen
        onPressed: mouse => {
            startX = mouse.x;
            lastX = mouse.x;
            peekFlow.startPeekGesture(mouse.x);
        }
        onPositionChanged: mouse => {
            if (pressed) {
                var absoluteX = peekGestureCapture.x + mouse.x;
                var deltaX = absoluteX - startX;
                peekFlow.updatePeekGesture(deltaX);
                lastX = absoluteX;
            }
        }
        onReleased: {
            peekFlow.endPeekGesture();
        }
    }

    Item {
        id: backgroundAppsContainer

        anchors.fill: parent
        visible: true
        opacity: 0
        z: -1
    }

    // Dims home under a window growing out of it, and lifts as one shrinks onto its card.
    Rectangle {
        anchors.fill: parent
        z: Constants.zIndexAppWindow
        color: "black"
        visible: appWindow.zooming || appWindowContainer.dock > 0
        opacity: appWindow.zooming ? 0.5 * appWindow.zoom : 0.5 * (1 - appWindowContainer.dock)
    }

    Item {
        id: appWindowContainer

        // 0: full screen; 1: sitting on the app's switcher card. The swipe
        // drives it while the finger is down, snapIntoGridAnimation after.
        // TODO(t2): follow the thumb sideways once the nav bar exposes its x travel.
        // Follows the finger over the travel snapIntoGridAnimation assumes for the rest.
        // Not on e-paper, where nothing follows the finger.
        readonly property real gestureDock: MMotion.instant ? 0 : Math.min(1, navBar.minimizeTracker.value / (shell.height * 0.6))
        property real dockAnimated: 0
        readonly property real dock: shell.isTransitioningToActiveFrames ? dockAnimated : gestureDock
        property bool landed: false
        // Bumped when the switcher is moved under the window.
        property int dockCardEpoch: 0
        // Shell coordinates of the cover the app lands on, re-read each
        // step: the switcher page slides in under the window.
        readonly property rect dockCard: {
            if (dock <= 0 || dockCardEpoch < 0)
                return Qt.rect(0, 0, 0, 0);
            var r = WindowOrigins.cardRect(UIStore.currentAppId);
            if (r.width > 0)
                return shell.mapFromItem(null, r.x, r.y, r.width, r.height);
            var s = 0.65;
            return Qt.rect(width * (1 - s) / 2, height * (1 - s) / 2 + Constants.safeAreaTop * s, width * s, appWindow.height * s);
        }
        // The window fills the card as the cover does: scaled to cover it,
        // centred across and from its top, the overflow cropped.
        readonly property real dockScale: dockCard.width > 0 ? Math.max(dockCard.width / width, dockCard.height / appWindow.height) : 1
        // The part of the app the card shows, in unscaled px.
        readonly property real dockWidth: dockCard.width > 0 ? dockCard.width / dockScale : width
        readonly property real dockHeight: dockCard.width > 0 ? dockCard.height / dockScale : appWindow.height

        // Apps render full-screen behind the navBar so their content (gradients,
        // backgrounds, hero images) bleeds to the bottom edge. The first
        // attempt at #407 clipped this to `navBar.top` to keep tab-bar taps
        // outside the gesture zone, but that exposed the desktop wallpaper
        // between every app's bottom chrome and the navBar — visually broken
        // on Store / Browser / anything whose content didn't fill that strip.
        // Tab-bar capture is handled at the navBar.MouseArea level instead,
        // where only swipes from the bottom-N px register as gestures.
        anchors.fill: parent
        visible: UIStore.appWindowOpen || shell.isTransitioningToActiveFrames
        z: Constants.zIndexAppWindow
        transform: [
            Scale {
                xScale: 1 + (appWindowContainer.dockScale - 1) * appWindowContainer.dock
                yScale: 1 + (appWindowContainer.dockScale - 1) * appWindowContainer.dock
            },
            Translate {
                x: (appWindowContainer.dockCard.x - (appWindowContainer.width - appWindowContainer.dockWidth) / 2 * appWindowContainer.dockScale) * appWindowContainer.dock
                y: (appWindowContainer.dockCard.y - Constants.safeAreaTop * appWindowContainer.dockScale) * appWindowContainer.dock
            }
        ]
        // Single entry point for bringing UIStore's current app on screen,
        // shared by the currentAppId and appWindowOpen signal paths.
        function showForegroundApp(reason) {
            if (!UIStore.appWindowOpen || !UIStore.currentAppId)
                return;
            // An app with no task gets an empty map.
            var task = Tasks.getTaskByAppId(UIStore.currentAppId);
            if (!task.appId)
                task = null;
            // The launch-hold only guards duplicate spawns; an app that
            // already has a surface is a re-show and must always proceed,
            // or a restore inside the hold window leaves the window blank.
            if ((!task || task.surfaceId < 0) && Tasks.isAppLaunching(UIStore.currentAppId)) {
                Logger.info("Shell", "Tasks is launching " + UIStore.currentAppId + " - skipping redundant show()");
                return;
            }
            Logger.info("Shell", "Showing " + UIStore.currentAppId + " (" + reason + ")");
            if (task && task.appType === "native" && shell.compositor) {
                var surface = shell.compositor.shellSurfaceById(task.surfaceId);
                if (surface) {
                    appWindow.show(UIStore.currentAppId, UIStore.currentAppName, UIStore.currentAppIcon, "native", surface, task.surfaceId);
                    return;
                }
                Logger.warn("Shell", "Native app surface not found for surfaceId: " + task.surfaceId);
                for (var i = 0; i < backgroundAppsContainer.children.length; i++) {
                    var child = backgroundAppsContainer.children[i];
                    if (child.appId === UIStore.currentAppId) {
                        Logger.warn("Shell", "Re-attaching detached native instance: " + UIStore.currentAppId);
                        appWindow.reattachInstance(child, UIStore.currentAppId, UIStore.currentAppName, UIStore.currentAppIcon, "native");
                        return;
                    }
                }
                Logger.warn("Shell", "No detached instance found in backgroundAppsContainer for: " + UIStore.currentAppId);
            }
            // launchApp restores running apps via its existing-task branch;
            // only block it when a live runner has no surface to restore
            // (spawning there duplicates into the void).
            if (Tasks.pidForAppId(UIStore.currentAppId) > 0 && (!task || task.surfaceId < 0)) {
                Logger.warn("Shell", "Runner alive without surface for " + UIStore.currentAppId + " - skipping fallback relaunch");
                return;
            }
            Tasks.launchApp(UIStore.currentAppId);
        }

        Connections {
            function onCurrentAppIdChanged() {
                // A permission dialog for the previous foreground app must
                // not leak on top of the next one (audit on r269 hit this).
                if (PermissionManager.promptActive && PermissionManager.currentAppId && PermissionManager.currentAppId !== UIStore.currentAppId) {
                    PermissionManager.dismissForApp(PermissionManager.currentAppId);
                }
                appWindowContainer.showForegroundApp("app-id-changed");
            }

            function onAppWindowOpenChanged() {
                appWindowContainer.showForegroundApp("window-opened");
            }

            target: UIStore
            enabled: UIStore !== null
        }

        // Minimise: the switcher is already in place under the app, its
        // card settled, before the window takes its first step towards it.
        Connections {
            target: navBar.minimizeTracker
            function onValueChanged() {
                if (!MMotion.instant && navBar.minimizeTracker.active && navBar.minimizeTracker.value > 0 && UIStore.appWindowOpen && pageView.currentIndex !== 1) {
                    pageView.jumpToIndex(1);
                    WindowOrigins.revealCard(UIStore.currentAppId);
                    appWindowContainer.dockCardEpoch++;
                }
            }
        }
        // Crops the window to what the card shows as it lands; a scissor
        // clip, not a layer, so the gesture costs no offscreen pass.
        Item {
            id: cardBorder

            // One value, so what is drawn through the crop is worked out once
            // a frame and not again for each side that moves.
            readonly property rect box: {
                const side = (parent.width - appWindowContainer.dockWidth) / 2 * appWindowContainer.dock;
                const top = Constants.safeAreaTop * appWindowContainer.dock;
                return Qt.rect(side, top, parent.width - 2 * side, parent.height + (Constants.safeAreaTop + appWindowContainer.dockHeight - parent.height) * appWindowContainer.dock - top);
            }

            x: box.x
            y: box.y
            width: box.width
            height: box.height
            clip: appWindowContainer.dock > 0
            MarathonAppWindow {
                id: appWindow

                onRetryRequested: id => Qt.callLater(() => Tasks.launchApp(id))
                onLeftByBack: id => {
                    if (!UIStore.appWindowOpen || UIStore.currentAppId !== id || backExit.running) {
                        Tasks.closeApp(id, true);
                        return;
                    }
                    backExit.gone = id;
                    shell.backOutOfApp();
                }

                x: -cardBorder.x
                y: Constants.safeAreaTop - cardBorder.y
                width: appWindowContainer.width
                height: appWindowContainer.height - Constants.safeAreaTop - Constants.safeAreaBottom - shell.appKeyboardInset
                visible: true
                onMinimized: {
                    Logger.info("AppWindow", "Minimized: " + appWindow.appName);
                    UIStore.minimizeApp();
                    pageView.currentIndex = 1;
                }
                onClosed: {
                    Logger.info("AppWindow", "Closed: " + appWindow.appName);
                    // An app another one opened (an Android picker that
                    // finished) goes back to that app, as backOutOfApp does.
                    const caller = appWindow.returnTo;
                    appWindow.returnTo = "";
                    UIStore.closeApp();
                    if (caller)
                        Tasks.launchApp(caller);
                }
            }

            // Rounds the landing window to its card: the app's backdrop and
            // surface are drawn through the crop with the cover's corners,
            // the originals hidden once these have their textures.
            Item {
                id: dockCorners

                readonly property var app: appWindow.appContainer ? appWindow.appContainer["appInstance"] : null
                readonly property Item surface: app && app.surfaceItemRef ? app.surfaceItemRef : null
                // Android draws in subsurfaces over a black 1x1 toplevel, whose
                // own texture is all this could round: it lands unrounded.
                readonly property bool drawsInSubsurfaces: surface !== null && surface.children.some(child => child.surface !== undefined && child.surface !== null) // qmllint disable missing-property
                readonly property bool active: appWindowContainer.dock > 0 && surface !== null && !drawsInSubsurfaces
                readonly property bool ready: surfaceCorners.ready && (backdropCorners.source === null || backdropCorners.ready)
                // The cover's radius in the shrinking container's pixels.
                readonly property real radius: WindowOrigins.cardRadius * appWindowContainer.dock / (1 + (appWindowContainer.dockScale - 1) * appWindowContainer.dock)

                // item in the crop's pixels. The window is offset by the
                // crop's own place, so it stands still in appWindow.
                function placed(item, box) {
                    const r = item.mapToItem(appWindow, 0, 0, item.width, item.height);
                    return Qt.rect(r.x - box.x, r.y + Constants.safeAreaTop - box.y, r.width, r.height);
                }

                // The part of item inside the crop, and that part normalized to item.
                function cut(item, box) {
                    if (!item || item.width <= 0 || item.height <= 0)
                        return {
                            "part": Qt.rect(0, 0, box.width, box.height),
                            "crop": Qt.rect(0, 0, 1, 1)
                        };
                    const r = placed(item, box);
                    const x = Math.max(0, r.x), y = Math.max(0, r.y);
                    const w = Math.max(0, Math.min(box.width, r.x + r.width) - x);
                    const h = Math.max(0, Math.min(box.height, r.y + r.height) - y);
                    return {
                        "part": Qt.rect(x, y, w, h),
                        "crop": Qt.rect((x - r.x) / r.width, (y - r.y) / r.height, w / r.width, h / r.height)
                    };
                }

                anchors.fill: parent
                visible: active

                WindowTextureItem {
                    id: backdropCorners

                    readonly property var cut: dockCorners.cut(source, cardBorder.box)

                    x: cut.part.x
                    y: cut.part.y
                    width: cut.part.width
                    height: cut.part.height
                    source: dockCorners.active && dockCorners.app.backdropItem ? dockCorners.app.backdropItem : null
                    radius: dockCorners.radius
                    sourceRect: cut.crop
                }

                WindowTextureItem {
                    id: surfaceCorners

                    readonly property var cut: dockCorners.cut(source, cardBorder.box)

                    x: cut.part.x
                    y: cut.part.y
                    width: cut.part.width
                    height: cut.part.height
                    source: dockCorners.active ? dockCorners.surface : null
                    radius: dockCorners.radius
                    sourceRect: cut.crop
                }

                // A pill gesture takes the app's fingers (a second finger
                // on the pill while one is in the app): it gets a cancel.
                readonly property bool gestureStolen: navBar.gestureProgress > 0 || navBar.backTracker.value > 0
                onGestureStolenChanged: {
                    if (gestureStolen && surface && shell.compositor)
                        shell.compositor.cancelTouch(surface);
                }

                Binding {
                    target: dockCorners.app
                    property: "drawnByTexture"
                    value: dockCorners.active && dockCorners.ready
                    when: dockCorners.app !== null && dockCorners.app.drawnByTexture !== undefined
                    restoreMode: Binding.RestoreBindingOrValue
                }
            }
        }

        Behavior on anchors.margins {
            NumberAnimation {
                duration: MMotion.ms(200)
                easing.type: Easing.OutCubic
            }
        }
    }

    KeelDialogLayer {
        id: keelDialogs

        anchors.fill: parent
        anchors.topMargin: Constants.safeAreaTop
        anchors.bottomMargin: Constants.safeAreaBottom + virtualKeyboard.reservedHeight
        z: Constants.zIndexKeelDialog
        visible: !SessionStore.isLocked
        backdropSource: UIStore.appWindowOpen ? appWindowContainer : null
        compositor: shell.compositor
        onShown: pilotGlow.overlayShown()
        onClosed: appId => {
            // Its screen context is for questions asked over that app, this time.
            if (appId === "shoal-pilot")
                PilotClient.clearOnScreen();
            if (count === 0 && UIStore.appWindowOpen)
                appWindow.focusApp();
        }

        Connections {
            function onDialogSurfaceCreated(appId, surfaceId) {
                keelDialogs.add(appId, shell.compositor.shellSurfaceById(surfaceId), surfaceId);
            }

            target: Tasks
        }
    }

    // Finishes a minimise: the window lands on its card, the card's cover
    // appears under it, and the window fades off the cover.
    SequentialAnimation {
        id: snapIntoGridAnimation

        // velocity: px/s, negative upward.
        function startWithVelocity(velocity) {
            // From where the finger left it, and only then does the animation
            // take over: the other way round the window was undocked for an
            // instant, and home and every card were hidden and shown again.
            appWindowContainer.dockAnimated = appWindowContainer.gestureDock;
            appWindowContainer.landed = false;
            shell.isTransitioningToActiveFrames = true;
            pageView.currentIndex = 1;
            var remaining = (1 - appWindowContainer.dockAnimated) * shell.height * 0.6;
            dockStep.duration = MMotion.reduceMotion ? MMotion.micro : Math.max(MMotion.quick, Math.min(MMotion.slow, 1000 * remaining / Math.max(1, Math.abs(velocity))));
            restart();
        }

        onFinished: {
            var appInstance = appWindow.detachCurrentApp();
            if (appInstance) {
                appInstance.parent = backgroundAppsContainer;
                appInstance.visible = true;
            }
            if (UIStore.settingsOpen)
                UIStore.minimizeSettings();
            else if (UIStore.appWindowOpen)
                UIStore.minimizeApp();
            shell.isTransitioningToActiveFrames = false;
            appWindowContainer.landed = false;
            appWindowContainer.dockAnimated = 0;
            appWindowContainer.opacity = 1;
        }

        NumberAnimation {
            id: dockStep

            target: appWindowContainer
            property: "dockAnimated"
            to: 1
            easing.type: Easing.Bezier
            easing.bezierCurve: MMotion.easingDecelerateCurve
        }

        ScriptAction {
            script: appWindowContainer.landed = true
        }

        NumberAnimation {
            target: appWindowContainer
            property: "opacity"
            to: 0
            duration: MMotion.dur(MMotion.fast)
            easing.type: Easing.InOutQuad
        }
    }

    // The card under a minimising window hides its cover until the window lands.
    Binding {
        target: WindowOrigins
        property: "dockingAppId"
        value: UIStore.currentAppId
        when: appWindowContainer.dock > 0 && !appWindowContainer.landed
        restoreMode: Binding.RestoreValue
    }

    MarathonQuickSettings {
        id: quickSettings

        anchors.left: parent.left
        anchors.right: parent.right
        y: Constants.statusBarHeight
        height: warming ? maxHeight : drawnHeight
        maxHeight: shell.maxQuickSettingsHeight
        availableHeight: shell.quickSettingsSpace
        surfaceTop: Constants.statusBarHeight
        visible: drawnHeight > 0 || warming
        transform: Translate {
            x: quickSettings.warming ? shell.width : 0
        }
        z: Constants.zIndexQuickSettings
        // Over the lock screen it frosts the lock screen, not the home behind it.
        backdrops: SessionStore.isLocked ? [lockScreen] : UIStore.appWindowOpen ? [appWindowContainer] : [wallpaperImage, mainContent]
        onClosed: {
            UIStore.closeQuickSettings();
        }
        onLaunchApp: app => {
            if (app.route && !SessionStore.isLocked)
                Tasks.launchAppWithRoute(app.id, app.route, "{}");
            else
                shell.launchUnlocked(typeof app === "string" ? app : app.id, app.name || "");
        }
        onPowerRequested: shell.showPowerMenu()
        // The screen changed size while open (rotation).
        onMaxHeightChanged: if (UIStore.quickSettingsOpen && !UIStore.quickSettingsDragging)
            UIStore.quickSettingsHeight = maxHeight
    }

    Timer {
        property bool warmed: false

        interval: quickSettings.warming ? 200 : 2000
        repeat: true
        running: !warmed && Display.screenOn && !MMotion.instant
        onTriggered: {
            warmed = quickSettings.warming || quickSettings.drawnHeight > 0;
            quickSettings.warming = !warmed;
        }
    }

    Connections {
        function onQuickSettingsOpenChanged() {
            if (UIStore.quickSettingsOpen)
                HapticManager.tick();
        }

        target: UIStore
    }

    MouseArea {
        id: statusBarDragArea

        property real startY: 0
        property real startHeight: 0
        property bool isDraggingDown: false

        anchors.top: parent.top
        anchors.left: parent.left
        width: parent.width
        height: Constants.statusBarHeight
        z: UIStore.settingsOpen || UIStore.appWindowOpen ? Constants.zIndexStatusBarApp + 1 : Constants.zIndexStatusBarDrag
        // Quick settings open over the lock screen too, not over the PIN pad.
        enabled: !shell.showPinScreen
        preventStealing: false
        onPressed: mouse => {
            if (UIStore.quickSettingsHeight > 0) {
                mouse.accepted = false;
                return;
            }
            startY = mouse.y;
            // A shade still closing is caught where it is drawn.
            startHeight = quickSettings.drawnHeight;
            isDraggingDown = false;
        }
        onPositionChanged: mouse => {
            var dragDistance = mouse.y - startY;
            if (dragDistance > Application.styleHints.startDragDistance && !isDraggingDown) {
                isDraggingDown = true;
                UIStore.quickSettingsDragging = true;
                Logger.gesture("StatusBar", "dragStart", {
                    "y": startY
                });
            }
            // E-paper: the shade does not follow the finger; it opens in
            // one cut once the pull passes a share of it.
            if (isDraggingDown && MMotion.instant) {
                if (!UIStore.quickSettingsOpen && dragDistance > shell.maxQuickSettingsHeight * MMotion.swipeShare) {
                    UIStore.quickSettingsDragging = false;
                    UIStore.openQuickSettings();
                }
            } else if (isDraggingDown) {
                UIStore.quickSettingsHeight = Math.min(shell.maxQuickSettingsHeight, startHeight + dragDistance);
            }
        }
        onReleased: mouse => {
            if (isDraggingDown) {
                UIStore.quickSettingsDragging = false;
                var open = MMotion.instant ? UIStore.quickSettingsOpen : quickSettings.tracker.decide(UIStore.quickSettingsHeight, quickSettings.tracker.velocity);
                Logger.gesture("StatusBar", "dragEnd", {
                    "height": UIStore.quickSettingsHeight,
                    "velocity": quickSettings.tracker.velocity,
                    "open": open
                });
                if (open)
                    UIStore.openQuickSettings();
                else
                    UIStore.closeQuickSettings();
            } else if (statusBar.privacyDotContains(statusBarDragArea, mouse.x, mouse.y)) {
                privacyPanel.shown = !privacyPanel.shown;
            } else if (UIStore.appWindowOpen && !SessionStore.isOnLockScreen) {
                Tasks.handleSystemScrollToTop();
            }
            startY = 0;
            isDraggingDown = false;
        }
        onCanceled: {
            Logger.debug("StatusBar", "Touch canceled");
            startY = 0;
            isDraggingDown = false;
            UIStore.quickSettingsDragging = false;
            UIStore.closeQuickSettings();
        }
    }

    // Dim area beneath the QS shade. iOS Control Center + Android 16
    // both treat this surface as TAP-ONLY: tap to dismiss, never
    // drag-to-resize. The old behaviour mutated quickSettingsHeight
    // 1:1 with the cursor, so dragging up in the dim area "scrolled"
    // the shade off the top of the screen pixel-by-pixel — read as a
    // Flickable, not a panel collapsing. Drag-to-close lives on the
    // shade itself (MarathonQuickSettings DragHandler) and on the nav
    // bar's swipe-up handler; the dim area's only job is the tap.
    MouseArea {
        id: quickSettingsOverlay

        anchors.fill: parent
        anchors.topMargin: Constants.statusBarHeight + quickSettings.drawnHeight
        z: Constants.zIndexQuickSettingsOverlay
        enabled: UIStore.quickSettingsHeight > 0
        visible: quickSettings.drawnHeight > 0
        onClicked: {
            Logger.gesture("QuickSettings", "dimAreaTapClose", {});
            UIStore.closeQuickSettings();
        }

        // As Keel dialogs dim the app; e-paper could only dither it.
        Rectangle {
            objectName: "quickSettingsDim"
            anchors.fill: parent
            visible: !MColors.eink
            color: "#000000"
            opacity: 0.6 * shell.quickSettingsCover
        }
    }

    MarathonLockScreen {
        id: lockScreen

        anchors.fill: parent
        z: Constants.zIndexLockScreen
        comboLength: comboEntry.combo.length
        inSetup: !SettingsManagerCpp.firstRunComplete
        keyDown: shell.powerButtonPressed
        onIdleExpired: reason => nightshade.idle(reason)
        onUnlockAccepted: {
            Logger.state("Shell", "locked", "unlocked");
            SessionStore.unlock();
        }
        onUnlockRequested: {
            if (SessionStore.checkSession()) {
                Logger.state("Shell", "locked", "unlocked");
                SessionStore.unlock();
                if (shell.pendingLaunch) {
                    Logger.info("Shell", "Executing pending launch: " + shell.pendingLaunch.appName);
                    UIStore.openApp(shell.pendingLaunch.appId, shell.pendingLaunch.appName, "");
                    shell.pendingLaunch = null;
                }
            } else {
                Logger.state("Shell", "locked", "pinEntry");
                shell.showPinScreen = true;
                pinScreen.show();
            }
        }
        onNotificationTapped: function (notifId, appId, title) {
            Logger.info("Shell", "Lock screen notification tapped: " + title + " (id: " + notifId + ", app: " + appId + ")");
            if (SessionStore.checkSession()) {
                Logger.info("Shell", "Session valid, unlocking and navigating to notification");
                SessionStore.unlock();
                NotificationService.clickNotification(notifId);
            } else {
                Logger.info("Shell", "Session expired, requesting PIN");
                shell.pendingNotification = {
                    "id": notifId,
                    "appId": appId,
                    "title": title
                };
                shell.showPinScreen = true;
                pinScreen.show();
            }
        }
        onCameraLaunched: {
            Logger.info("LockScreen", "Camera quick action tapped");
            if (SessionStore.checkSession()) {
                SessionStore.unlock();
                UIStore.openApp("camera", qsTr("Camera"), "");
            } else {
                Logger.info("LockScreen", "Session locked - requesting PIN for Camera");
                shell.pendingLaunch = {
                    "appId": "camera",
                    "appName": qsTr("Camera")
                };
                shell.showPinScreen = true;
                pinScreen.show();
            }
            HapticManager.medium();
        }
        onPhoneLaunched: {
            Logger.info("LockScreen", "Phone quick action tapped");
            if (SessionStore.checkSession()) {
                SessionStore.unlock();
                UIStore.openApp("phone", qsTr("Phone"), "");
            } else {
                Logger.info("LockScreen", "Session locked - requesting PIN for Phone");
                shell.pendingLaunch = {
                    "appId": "phone",
                    "appName": qsTr("Phone")
                };
                shell.showPinScreen = true;
                pinScreen.show();
            }
            HapticManager.medium();
        }
    }

    // Shell-level fallback for the marathon-dev DBus unlock path:
    // SecurityManager emits authenticationSuccess regardless of which
    // surface initiated auth (PinScreen tap OR DBus AuthenticateQuickPIN).
    // PinScreen.qml has its own Connections, but its handler chains
    // through pinCorrect → SessionStore.unlock, but a finger or a
    // scripted unlock via the DBus dismisses the lock surface here, with
    // the dissolve a swipe ends in. The pad's handler only runs while the
    // pad is up.
    Connections {
        target: Security
        function onAuthenticationSuccess() {
            if (!SessionStore.isLocked)
                return;
            // A match after a blank the user asked for: stay locked, and
            // listen again, as the match ended the listener.
            if (fingerprintKey.shut) {
                fingerprintKey.settle();
                return;
            }
            if (shell.showPinScreen) {
                fingerprintKey.unlocking = true;
                return;
            }
            if (shell.state === "locked") {
                // A finger that matched just after the screen blanked by itself.
                if (!Display.screenOn)
                    Display.turnScreenOn("fingerprint");
                fingerprintKey.unlocking = true;
                fingerprintKey.matched();
                lockScreen.acceptUnlock();
            } else {
                fingerprintKey.unlocking = true;
                SessionStore.unlock();
            }
        }
        // The PIN was just typed at startup; don't ask for it twice.
        function onBootUnlockedChanged() {
            if (Security.bootUnlocked && SessionStore.isLocked)
                SessionStore.unlock();
        }
    }

    MarathonPinScreen {
        id: pinScreen

        anchors.fill: parent
        z: Constants.zIndexPinScreen
        // Keys pressed on the pad: still in use.
        onPinChanged: lockScreen.engaged()
        onPasswordChanged: lockScreen.engaged()
        onPinCorrect: {
            Logger.state("Shell", "pinEntry", "unlocked");
            // Unlocked first: the pad goes straight to home, not back through the lock screen.
            SessionStore.unlock();
            shell.showPinScreen = false;
            if (shell.pendingLaunch) {
                Logger.info("Shell", "Executing pending launch: " + shell.pendingLaunch.appName);
                UIStore.openApp(shell.pendingLaunch.appId, shell.pendingLaunch.appName, "");
                shell.pendingLaunch = null;
            }
            if (shell.pendingAssist) {
                const listening = shell.pendingAssist === "pilot-voice";
                shell.pendingAssist = "";
                shell.askPilot(listening);
            }
            if (shell.pendingNotification) {
                Logger.info("Shell", "Executing pending notification action: " + shell.pendingNotification.title);
                NotificationService.clickNotification(shell.pendingNotification.id);

                shell.pendingNotification = null;
            }
        }
        onCancelled: {
            Logger.info("PinScreen", "Cancelled by user");
            shell.showPinScreen = false;
            lockScreen.swipeProgress = 0;
            pinScreen.reset();
            if (shell.pendingLaunch) {
                Logger.info("Shell", "Clearing pending launch");
                shell.pendingLaunch = null;
            }
            if (shell.pendingNotification) {
                Logger.info("Shell", "Clearing pending notification action");
                shell.pendingNotification = null;
            }
        }
    }

    NotificationToast {
        id: notificationToast

        Connections {
            function onNotificationReceived(notification) {
                // Do Not Disturb suppresses the auto-popup banner (audio +
                // haptic are already muted at emit time in the C++ service).
                // Without this gate DND still flashed a toast for every
                // notification, so the toggle only half-worked.
                if (NotificationService.isDndEnabled)
                    return;
                // Setup covers the screen; what arrives during it waits in the Hub.
                if (!SettingsManagerCpp.firstRunComplete)
                    return;
                // The Hub already lists it, under where the banner would cover its header.
                if (peekFlow.peekProgress > 0 || (!UIStore.appWindowOpen && pageView.currentIndex === 0))
                    return;
                notificationToast.showToast(notification);
            }

            target: NotificationService
        }
    }

    SystemHUD {
        id: systemHUD

        property bool initialized: false

        Component.onCompleted: {
            initTimer.start();
        }

        Connections {
            function onLevelChanged() {
                systemHUD.showVolume(AudioManagerCpp.volume);
            }

            target: AudioManagerCpp
        }

        Connections {
            // Manual-only: fires on setBrightnessFromUser, not on ambient
            // auto-brightness or idle-dim (those use the silent setter).
            function onUserBrightnessChanged(value) {
                if (systemHUD.initialized)
                    systemHUD.showBrightness(value / 100);
            }

            target: SystemControlStore
        }

        Timer {
            id: initTimer

            interval: 500
            onTriggered: {
                systemHUD.initialized = true;
            }
        }
    }

    ConfirmDialog {
        id: confirmDialog

        Connections {
            function onShowConfirmDialog(title, message, onConfirm, confirmText) {
                confirmDialog.show(title, message, onConfirm, confirmText);
            }

            target: UIStore
        }
    }

    MarathonSearch {
        id: universalSearch

        anchors.fill: parent
        z: Constants.zIndexSearch
        active: UIStore.searchOpen
        pullProgress: pageView.searchPullProgress
        onPullDismissed: pageView.resetSearchPull()
        onClosed: {
            UIStore.closeSearch();
            if (UIStore.appWindowOpen)
                appWindow.focusApp();
            else
                shell.forceActiveFocus();
        }
        onResultSelected: result => {
            UnifiedSearchService.executeSearchResult(result);
            UIStore.closeSearch();
        }

        // Search sits above the lock screen: close it on locking.
        Connections {
            target: SessionStore
            function onIsLockedChanged() {
                if (SessionStore.isLocked)
                    UIStore.closeSearch();
            }
        }
    }

    ScreenshotPreview {
        id: screenshotPreview
    }

    Comp.ChargingOverlay {
        id: chargingOverlay

        // The first report after start is the state, not a charger arriving.
        property bool armed: false

        anchors.fill: parent
        z: Constants.zIndexModalOverlay - 1

        Timer {
            interval: 5000
            running: true
            onTriggered: chargingOverlay.armed = true
        }
        // A charger wakes the screen for its moment, as on iOS and Android.
        // Not during a call (the phone may be at an ear), and nothing on
        // unplugging. Acts on the state once a bouncing contact settles.
        Timer {
            id: chargerSettle

            interval: 500
            onTriggered: {
                if (!Power.isPluggedIn || Power.batteryLevel < 0)
                    return;
                if (!Display.screenOn) {
                    if (Power.hasActiveCalls)
                        return;
                    Display.turnScreenOn("charger");
                    chargerWakeOff.restart();
                }
                chargingOverlay.show(true, Power.batteryLevel);
            }
        }
        // The screen it woke goes back off unless touched: at a screen
        // timeout of Never no idle timer would.
        Timer {
            id: chargerWakeOff

            interval: 5000
            onTriggered: {
                if (Display.screenOn && !Power.hasActiveCalls && !AlarmManagerCpp.hasActiveAlarm)
                    nightshade.idle("charger wake");
            }
        }
        Connections {
            function onIsPluggedInChanged() {
                if (chargingOverlay.armed)
                    chargerSettle.restart();
            }

            target: Power
        }
        Connections {
            function onUserActivity() {
                chargerWakeOff.stop();
            }

            target: shell.compositor
            ignoreUnknownSignals: true
        }
        Connections {
            function onScreenOnChanged() {
                if (!Display.screenOn)
                    chargerWakeOff.stop();
            }

            target: Display
        }
    }

    Connections {
        function onScreenshotCaptured(filePath, thumbnailPath) {
            Logger.info("Shell", "Screenshot captured: " + filePath);
            screenshotPreview.show(filePath, thumbnailPath);
            HapticManager.medium();
        }

        function onScreenshotFailed(error) {
            Logger.error("Shell", "Screenshot failed: " + error);
        }

        target: ScreenshotService
    }

    ClipboardManager {
        id: clipboardManager
    }

    ConnectionToast {
        id: connectionToast
    }

    ErrorToast {
        id: errorToast
    }

    AppToast {
        id: appToast
    }

    ShareSheet {
        id: shareSheet

        onShownChanged: if (shown)
            virtualKeyboard.active = false
        onChosen: id => ShareService.choose(id)
        onDismissed: ShareService.cancel()
        onPairRequested: Tasks.launchAppWithRoute("settings", "bluetooth", "{}")
    }

    // "Open with" (AppChooserPortal), in the share sheet; held while locked.
    ShareSheet {
        id: appChooser

        property var waiting: null

        objectName: "appChooserSheet"
        onChosen: id => AppChooserPortal.choose(id)
        onDismissed: AppChooserPortal.cancel()

        Connections {
            function onRequested(request) {
                const shown = Object.assign({
                    "title": qsTr("Open with")
                }, request);
                if (SessionStore.isLocked)
                    appChooser.waiting = shown;
                else
                    appChooser.open(shown);
            }

            function onClosed() {
                appChooser.waiting = null;
                appChooser.close(false);
            }

            target: typeof AppChooserPortal !== "undefined" ? AppChooserPortal : null
        }

        Connections {
            function onIsLockedChanged() {
                if (!SessionStore.isLocked && appChooser.waiting) {
                    appChooser.open(appChooser.waiting);
                    appChooser.waiting = null;
                }
            }

            target: SessionStore
        }
    }

    FilePickerSheet {
        id: filePicker

        onAccepted: (paths, filterIndex, choices) => FileChooserPortal.accept(paths, filterIndex, choices)
        onCancelled: FileChooserPortal.cancel()
    }

    Connections {
        function onRequested(request) {
            if (request.appId && UIStore.currentAppId !== request.appId) {
                const owner = AppModel.findById ? AppModel.findById(request.appId) : null;
                UIStore.openApp(request.appId, owner && owner.name ? owner.name : request.appId, owner && owner.icon ? owner.icon : "");
            }
            filePicker.open(request);
        }

        function onClosed() {
            filePicker.close();
        }

        // Only with a session bus (main.cpp).
        target: typeof FileChooserPortal !== "undefined" ? FileChooserPortal : null
    }

    Connections {
        function onRequested(request) {
            shareSheet.open(request);
        }

        function onTargetsAdded(targets) {
            shareSheet.addTargets(targets);
        }

        // Only with a session bus (main.cpp).
        target: typeof ShareService !== "undefined" ? ShareService : null
    }

    Connections {
        function onToastRequested(notification) {
            appToast.show(notification);
        }

        target: NotificationService
    }

    Comp.FirstUseHints {
        id: firstUseHints
    }

    Comp.PermissionDialog {
        id: permissionDialog

        z: Constants.zIndexModalOverlay + 50
    }

    Comp.AccessDialog {
        id: accessDialog

        z: Constants.zIndexModalOverlay + 50
        onAnswered: (granted, choices) => AccessPortal.answer(granted, choices)
        onDismissed: AccessPortal.dismiss()
        onShownChanged: {
            if (shown && UIStore.quickSettingsOpen)
                UIStore.closeQuickSettings();
            if (shown && virtualKeyboard.active)
                virtualKeyboard.active = false;
        }
    }

    Connections {
        function onRequested(request) {
            accessDialog.open(request);
        }

        function onClosed() {
            accessDialog.close();
        }

        // Only with a session bus (main.cpp).
        target: typeof AccessPortal !== "undefined" ? AccessPortal : null
    }

    // A permission prompt is a system modal and has to own input while it is
    // up. Browser focuses its URL bar as it loads, which raised the on-screen
    // keyboard straight over the dialog: the prompt was cut off mid-sentence
    // and Deny/Allow sat behind the keyboard with no way to reach them, and
    // no way to dismiss the prompt either. Retract the keyboard whenever a
    // prompt opens -- shell-side, so it holds for every app rather than
    // depending on each one not focusing a field at the wrong moment.
    Connections {
        target: PermissionManager
        function onPromptActiveChanged() {
            if (PermissionManager.promptActive && virtualKeyboard.active) {
                Logger.info("Shell", "Retracting keyboard for permission prompt");
                virtualKeyboard.active = false;
            }
        }
    }

    // The network coming up as the shell starts is not news.
    Timer {
        id: networkSettle

        interval: 10000
        running: true
    }

    Connections {
        enabled: !networkSettle.running

        function onWifiConnectedChanged() {
            if (Network.wifiConnected)
                connectionToast.show(qsTr("Connected to %1").arg(Network.wifiSsid), "wifi");
            else if (Network.wifiEnabled)
                connectionToast.show(qsTr("Wi-Fi disconnected"), "wifi-slash");
        }

        // Emitted just after wifiConnectedChanged when the network is new.
        function onWifiSsidChanged() {
            if (Network.wifiConnected)
                connectionToast.show(qsTr("Connected to %1").arg(Network.wifiSsid), "wifi");
        }

        function onEthernetConnectedChanged() {
            if (Network.ethernetConnected)
                connectionToast.show(qsTr("Connected to Ethernet"), "plug-zap");
            else if (!Network.ethernetConnected && !Network.wifiConnected)
                connectionToast.show(qsTr("No network connection"), "wifi-slash");
        }

        target: Network
    }

    Connections {
        function onIsHotspotOnChanged() {
            if (SystemControlStore.isHotspotOn)
                connectionToast.show(SystemControlStore.hotspotSsid + " · " + SystemControlStore.hotspotPassword, "broadcast");
        }

        function onHotspotFailed(message) {
            errorToast.show(qsTr("Hotspot didn't start"), message, "broadcast");
        }

        function onSwitchFailed(id, target) {
            const names = {
                wifi: qsTr("Wi-Fi"),
                bluetooth: qsTr("Bluetooth"),
                cellular: qsTr("Mobile data"),
                airplane: qsTr("Flight mode"),
                hotspot: qsTr("Hotspot")
            };
            const icons = {
                wifi: "wifi-high",
                bluetooth: "bluetooth",
                cellular: "cell-signal-high",
                airplane: "airplane-tilt",
                hotspot: "broadcast"
            };
            //: %1 is a switch such as Wi-Fi or Bluetooth
            errorToast.show(target ? qsTr("%1 didn't turn on").arg(names[id] || id) : qsTr("%1 didn't turn off").arg(names[id] || id), "", icons[id] || "warning");
        }

        target: SystemControlStore
    }

    Connections {
        function onBatteryWarning(title, body, iconName, hapticLevel) {
            if (errorToast)
                errorToast.show(title, body, iconName);

            if (hapticLevel >= 3)
                HapticManager.heavy();
            else if (hapticLevel === 2)
                HapticManager.medium();
            else if (hapticLevel === 1)
                HapticManager.light();
        }

        function onEmergencyShutdownArmed(secondsUntilShutdown) {
            if (Power.batteryLevel < 0)
                return;
            criticalBatteryShutdownTimer.interval = Math.max(0, secondsUntilShutdown * 1000);
            criticalBatteryShutdownTimer.start();
        }

        function onEmergencyShutdownDisarmed() {
            criticalBatteryShutdownTimer.stop();
        }

        target: Power
    }

    Timer {
        id: criticalBatteryShutdownTimer

        interval: 10000
        repeat: false
        onTriggered: {
            if (Power.batteryLevel < 0)
                return;
            Logger.error("Battery", "Emergency critical power action due to battery");
            Power.performCriticalPowerAction();
        }
    }

    Timer {
        id: bluetoothReconnectTimer

        interval: 5000
        repeat: false
        onTriggered: {
            if (BluetoothManagerCpp.enabled) {
                Logger.info("Shell", "Attempting Bluetooth auto-reconnect...");
                var pairedDevices = BluetoothManagerCpp.pairedDevices;
                if (pairedDevices && pairedDevices.length > 0) {
                    Logger.info("Shell", "Found " + pairedDevices.length + " paired devices, attempting reconnect");
                    for (var i = 0; i < pairedDevices.length; i++) {
                        var device = pairedDevices[i];
                        if (!device.connected) {
                            Logger.info("Shell", "Reconnecting to: " + device.name + " (" + device.address + ")");
                            BluetoothManagerCpp.connectDevice(device.address);
                        } else {
                            Logger.info("Shell", "Device already connected: " + device.name);
                        }
                    }
                } else {
                    Logger.info("Shell", "No paired Bluetooth devices found");
                }
            }
        }
    }

    MarathonNightshade {
        id: nightshade

        anchors.fill: parent
        z: Constants.zIndexNightshade
    }

    MarathonAlarmOverlay {
        id: alarmOverlay
    }

    // WEA / ETWS / CMAS emergency cell broadcasts. Layered above lock
    // screen + PIN entry so an Amber Alert that fires while the device
    // is locked still displays — see component header for FCC §10.500
    // rules on non-dismissable categories. Visibility is bound to
    // Modem.activeBroadcasts; manager stays dormant
    // on devices without a 3GPP modem.
    MarathonCellBroadcastOverlay {
        id: cellBroadcastOverlay
    }

    // Lock-screen WiFi / captive-portal credential prompt. Currently
    // inert — only surfaces when something calls
    // lockScreenNetworkAgent.show(ssid, security). r201+ will wire it
    // to Network's secret-needed signal.
    //
    // The component self-gates on `agent.active` (visible: active).
    // Do NOT add an outer `visible:` binding here — it overrides the
    // internal one and surfaces the scrim + card permanently whenever
    // the lock screen is visible, which is the regression filed by the
    // user against r253 ("sign into wifi" dialog stuck on lock).
    MarathonLockScreenNetworkAgent {
        id: lockScreenNetworkAgent
    }

    // Never needed again once setup is done, so it isn't built.
    Loader {
        anchors.fill: parent
        z: Constants.zIndexModalOverlay
        active: !SettingsManagerCpp.firstRunComplete
        sourceComponent: MarathonOOBE {
            // The passcode was just entered twice; land on the home screen.
            onSetupComplete: {
                Logger.info("Shell", "OOBE setup completed");
                SessionStore.unlock();
                pageView.playEntrance();
            }
        }
    }

    Connections {
        function onAlarmTriggered(id, label) {
            var alarm = {
                "id": id,
                "label": label
            };
            Logger.info("Shell", "Alarm triggered: " + (label ? label : "(unknown)"));  // i18n: not user-facing
            dimState.restore();
            alarmOverlay.show(alarm);
            HapticManager.heavy();
        }

        target: AlarmManagerCpp
    }

    VirtualKeyboard {
        id: virtualKeyboard

        appMakesRoom: shell.appMakesRoomForKeyboard
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom

        // The keyboard sits above the lock screen: put it away on locking.
        Connections {
            target: SessionStore
            function onIsLockedChanged() {
                if (SessionStore.isLocked)
                    virtualKeyboard.active = false;
            }
        }
        Component.onCompleted: {
            focusConnection.target = shell.shellWindow;
        }

        Connections {
            id: focusConnection

            function onActiveFocusItemChanged() {
                var item = shell.shellWindow ? shell.shellWindow["activeFocusItem"] : null;
                if (!item) {
                    if (!InputMethodEngine.active)
                        virtualKeyboard.active = false;

                    return;
                }
                // An app's surface item: the app's own text-input state
                // decides, via the compositor's nativeTextInputPanelRequested.
                // Treating it as "not a text field" hid the keyboard each time
                // an app surface took focus, including right after it asked
                // for the keyboard.
                if (item.surface !== undefined)
                    return;
                var isInput = (item.toString().indexOf("TextInput") !== -1 || item.toString().indexOf("TextEdit") !== -1);
                if (isInput && !Platform.hasHardwareKeyboard)
                    virtualKeyboard.active = true;
                else if (virtualKeyboard.active && !InputMethodEngine.active)
                    virtualKeyboard.active = false;
            }

            target: null
        }

        Connections {
            function onKeyboardRequested() {
                Logger.info("Shell", "InputMethodEngine: Keyboard requested");
                if (!Platform.hasHardwareKeyboard)
                    virtualKeyboard.active = true;
            }

            function onKeyboardHideRequested() {
                Logger.info("Shell", "InputMethodEngine: Keyboard hide requested");
                virtualKeyboard.active = false;
            }

            function onInputItemFocused() {
                Logger.info("Shell", "InputMethodEngine: Input item focused");
                if (!Platform.hasHardwareKeyboard)
                    virtualKeyboard.active = true;
                else if (!virtualKeyboard.active)
                    Qt.inputMethod.hide(); // qmllint disable missing-property
            }

            function onInputItemUnfocused() {
                var item = shell.shellWindow ? shell.shellWindow["activeFocusItem"] : null;
                var isInternalInput = item && (item.toString().indexOf("TextInput") !== -1 || item.toString().indexOf("TextEdit") !== -1);
                if (!isInternalInput) {
                    Logger.info("Shell", "InputMethodEngine: Input item unfocused");
                    virtualKeyboard.active = false;
                }
            }

            target: InputMethodEngine
        }
    }

    // Going home or closing the app never leaves the keyboard over the home
    // screen or the switcher.
    Connections {
        function onAppWindowOpenChanged() {
            if (!UIStore.appWindowOpen && virtualKeyboard.active)
                virtualKeyboard.active = false;
        }

        target: UIStore
        enabled: UIStore !== null
    }

    Connections {
        function onTextInputHintsChanged() {
            if (virtualKeyboard.active)
                virtualKeyboard.refreshFieldHints();
        }

        function onNativeTextInputPanelRequested(show) {
            if (!Platform.hasHardwareKeyboard) {
                Logger.info("Shell", "Native app text input panel requested: " + show);
                if (show && !virtualKeyboard.active && !SessionStore.isLocked)
                    virtualKeyboard.active = true;
                else if (!show && virtualKeyboard.active)
                    virtualKeyboard.active = false;
            }
        }

        target: shell.compositor
        enabled: shell.compositor !== null
    }

    // Windows of an input method service's apps (Deckard's Android apps) keep
    // their size: their IME gives the app the covered height instead.
    readonly property bool appKeyboardInsetByClient: RemoteTextInput.appIdPrefix !== "" && appWindow.appId.startsWith(RemoteTextInput.appIdPrefix)
    // Marathon's own apps keep their size too, as on Sailfish: told where the
    // keyboard is, Silica's window lays its pages out above it. A resize made
    // the app draw a few broken frames as the keyboard came up.
    readonly property bool appMakesRoomForKeyboard: {
        const s = UIStore.appWindowOpen && appWindow.waylandSurface ? (appWindow.waylandSurface.surface || appWindow.waylandSurface) : null;
        return s !== null && shell.compositor !== null && shell.compositor.isFirstParty(s);
    }
    readonly property real appKeyboardInset: appKeyboardInsetByClient || appMakesRoomForKeyboard ? 0 : virtualKeyboard.reservedHeight

    // Once the event loop settles: an app transition flips the keyboard
    // and the window several times, and every report reached the app's IME.
    function reportKeyboardCover() {
        Qt.callLater(shell.sendKeyboardCover);
    }

    function sendKeyboardCover() {
        if (!appKeyboardInsetByClient)
            return;
        var covered = virtualKeyboard.reservedHeight > 0 ? appWindow.height - virtualKeyboard.mapToItem(appWindow, 0, 0).y : 0;
        RemoteTextInput.setPanel(appWindow.appId, Math.round(covered), Math.round(appWindow.height));
    }

    onAppKeyboardInsetByClientChanged: reportKeyboardCover()

    Binding {
        target: RemoteTextInput
        property: "frontAppId"
        value: UIStore.appWindowOpen ? appWindow.appId : ""
    }

    // Focus that falls back to the shell root while an app is in front (an
    // overlay closing, the window it focused going) goes to the app, or keys
    // reach type-to-search and the keyboard addresses the shell. Not while
    // locked: an idle lock keeps the "app" state until the wake brings the
    // lock screen up, and the app would come back to life behind it.
    Connections {
        function onActiveFocusItemChanged() {
            if (shell.Window.activeFocusItem === shell && shell.state === "app" && !SessionStore.isLocked && !UIStore.searchOpen && !UIStore.quickSettingsOpen) {
                Logger.info("Shell", "Focus fell to the shell with " + appWindow.appId + " in front; giving it back");
                Qt.callLater(appWindow.focusApp);
            }
        }

        target: shell.Window.window
    }

    Connections {
        function onReservedHeightChanged() {
            shell.reportKeyboardCover();
        }

        target: virtualKeyboard
    }

    Connections {
        function onHeightChanged() {
            shell.reportKeyboardCover();
        }

        function onAppIdChanged() {
            shell.reportKeyboardCover();
        }

        target: appWindow
    }

    Connections {
        function onHintsChanged() {
            if (virtualKeyboard.active)
                virtualKeyboard.refreshFieldHints();
        }

        function onPanelRequested(show) {
            if (show && Platform.hasHardwareKeyboard) {
                RemoteTextInput.declinePanel();
                return;
            }
            if (show && !virtualKeyboard.active)
                virtualKeyboard.active = true;
            else if (!show && virtualKeyboard.active)
                virtualKeyboard.active = false;
        }

        target: RemoteTextInput
    }

    // A tap outside the keyboard puts it away once the tap is done, never as
    // it lands: going down gives the app or the dialog its height back, and a
    // tap whose target moved under the finger was lost (Send only closed the
    // keyboard). Over the app in front the app decides, by its field keeping
    // or losing the focus; a tap there on Send sends and the keyboard stays.
    Item {
        id: keyboardDismissArea

        anchors.fill: parent
        anchors.bottomMargin: virtualKeyboard.height
        z: Constants.zIndexKeyboard - 1
        visible: virtualKeyboard.active

        TapHandler {
            // The shell's field with the focus as the tap landed: a tap that
            // moved it to another field keeps the keyboard.
            property var focusAtPress: null

            gesturePolicy: TapHandler.DragThreshold
            grabPermissions: PointerHandler.ApprovesTakeOverByAnything
            onPressedChanged: if (pressed)
                focusAtPress = shell.shellWindow ? shell.shellWindow["activeFocusItem"] : null
            onTapped: function (eventPoint) {
                if (shell.tapIsTheApps(eventPoint.scenePosition))
                    return;
                var item = shell.shellWindow ? shell.shellWindow["activeFocusItem"] : null;
                var field = item && (item.toString().indexOf("TextInput") !== -1 || item.toString().indexOf("TextEdit") !== -1);
                if (!field || item === focusAtPress)
                    virtualKeyboard.active = false;
            }
        }
    }

    // Whether a tap at this scene point is the front app's: no shell surface
    // (the Hub, Quick Settings, search, a dialog) is over it.
    function tapIsTheApps(point) {
        if (shell.state !== "app" || UIStore.quickSettingsOpen || UIStore.searchOpen || peekFlow.isPeeking || peekFlow.isFullyOpen || keelDialogs.count > 0)
            return false;
        var local = appWindow.mapFromItem(null, point.x, point.y);
        return appWindow.contains(local);
    }

    Binding {
        target: PilotClient
        property: "watching"
        value: !SessionStore.isLocked
    }

    PilotEdgeGlow {
        id: pilotGlow

        anchors.fill: parent
        z: Constants.zIndexPilotGlow
    }

    // Above every surface and the chrome, below the panel's dither.
    NightLight {
        anchors.fill: parent
        z: 900000
        // A warm front light warms the light instead.
        temperature: SystemControlStore.isNightLightOn && !SystemControlStore.hasWarmLight ? Display.nightLightTemperature : 6500
        dim: Display.dim
        Behavior on dim {
            NumberAnimation {
                duration: MMotion.ms(300)
                easing.type: Easing.OutCubic
            }
        }
        Behavior on temperature {
            NumberAnimation {
                duration: MMotion.ms(2000)
                easing.type: Easing.InOutSine
            }
        }
    }

    FingerprintKeyGuard {
        id: fingerprintKey

        locked: SessionStore.isLocked
        screenOn: Display.screenOn && !Display.proximityBlanked
        available: Security.fingerprintAvailable && Security.fingerprintBlocked === "" && !Security.isLockedOut
        onListen: Security.authenticateBiometric(0)
        onBlankRequested: lockScreen.cancelUnlock()
        onStop: Security.cancelAuthentication()
    }

    Timer {
        id: powerButtonTimer

        interval: 800
        onTriggered: {
            Logger.info("Shell", "Power button LONG PRESS detected - showing power menu");
            powerMenu.show();
        }
    }

    Binding {
        target: shell.compositor
        property: "appViewportSize"
        value: Qt.size(Math.round(appWindow.width), Math.round(appWindow.height + shell.appKeyboardInset))
        when: shell.compositor !== null && appWindow.width > 0
    }

    ParallelAnimation {
        id: backExit

        property string returnTo: ""
        // The app whose window is gone already: its task goes too.
        property string gone: ""

        NumberAnimation {
            target: appWindow
            property: "opacity"
            to: 0
            duration: MMotion.reduceMotion ? 0 : 180
            easing.type: Easing.OutCubic
        }
        NumberAnimation {
            target: appWindow
            property: "scale"
            to: 0.9
            duration: MMotion.reduceMotion ? 0 : 180
            easing.type: Easing.OutCubic
        }
        onFinished: {
            if (!gone)
                Tasks.minimizeForegroundApp();
            UIStore.closeApp();
            if (gone)
                Tasks.closeApp(gone, true);
            gone = "";
            appWindow.opacity = 1;
            appWindow.scale = 1;
            if (returnTo)
                Tasks.launchApp(returnTo);
            returnTo = "";
        }
    }

    PowerMenu {
        id: powerMenu

        onLockRequested: {
            Logger.info("Shell", "Lock requested from power menu");
            SessionStore.lock();
        }
        onSleepRequested: {
            Logger.info("Shell", "Sleep requested from power menu");
            fingerprintKey.blankAsked();
            SessionStore.lock();
            Display.turnScreenOff("power menu sleep");
        }
        onRebootRequested: {
            Logger.info("Shell", "Reboot requested from power menu");
            Power.restart();
        }
        onShutdownRequested: {
            Logger.info("Shell", "Shutdown requested from power menu");
            Power.shutdown();
        }
    }

    Rectangle {
        id: screenshotFlash

        function trigger() {
            flashAnimation.restart();
        }

        anchors.fill: parent
        color: "white"
        opacity: 0
        z: Constants.zIndexModalOverlay + 200

        SequentialAnimation {
            id: flashAnimation

            NumberAnimation {
                target: screenshotFlash
                property: "opacity"
                from: 0
                to: 0.9
                duration: MMotion.ms(100)
                easing.type: Easing.OutQuad
            }

            NumberAnimation {
                target: screenshotFlash
                property: "opacity"
                from: 0.9
                to: 0
                duration: MMotion.ms(200)
                easing.type: Easing.OutQuad
            }
        }
    }

    Loader {
        id: incomingCallOverlayLoader

        anchors.fill: parent
        z: Constants.zIndexModalOverlay + 100
        active: false
        source: Qt.resolvedUrl("components/IncomingCallOverlay.qml")
        onLoaded: {
            item.pinShown = Qt.binding(() => shell.showPinScreen);
            shell.incomingCallOverlay = item;
            if (calls.waits)
                item.showWaiting(calls.waiting, calls.contactName(calls.waiting));
            else
                item.show(calls.ringing, calls.contactName(calls.ringing));
        }
        onActiveChanged: {
            if (!active)
                shell.incomingCallOverlay = null;
        }
    }

    Connections {
        function onInCallChanged() {
            if (!shell.incomingCallOverlay.inCall && !shell.incomingCallOverlay.isRinging)
                shell.unloadCallOverlay();
        }

        function onUnlockRequested() {
            if (SessionStore.checkSession()) {
                SessionStore.unlock();
            } else {
                shell.showPinScreen = true;
                pinScreen.show();
            }
        }

        target: shell.incomingCallOverlay
        enabled: shell.incomingCallOverlay !== null
    }

    // A computer on the USB port: what the port offers it, picked from a
    // silent notification. File transfer hides the files while locked.
    Connections {
        id: usbChoice

        function post() {
            if (!Usb.host) {
                NotificationService.dismissTagged("usb", "usb");
                return;
            }
            const labels = {
                "charging": qsTr("Charging only"),
                "files": qsTr("File transfer"),
                "developer": qsTr("Developer network")
            };
            const offered = ["charging", "files", "developer"].filter(m => m !== Usb.mode && (m !== "files" || Usb.filesAvailable) && (m !== "developer" || Usb.developerAvailable));
            NotificationService.sendNotification("usb", qsTr("Connected to a computer"), labels[Usb.mode] || labels.charging, {
                "icon": "usb",
                "x-marathon-app-name": qsTr("USB"),
                "category": "device",
                "urgency": 0,
                "resident": true,
                "tag": "usb",
                "actions": offered.map(m => ({
                            "key": m,
                            "label": labels[m]
                        }))
            });
        }

        function onHostChanged() {
            post();
        }

        function onModeChanged() {
            post();
        }

        target: Usb
    }
    Connections {
        function onIsPluggedInChanged() {
            Usb.refresh();
        }

        target: Power
    }
    Connections {
        function onIsLockedChanged() {
            Usb.setLocked(SessionStore.isLocked);
        }

        target: SessionStore
    }

    // Calls and texts: ring, the call overlay, missed-call and message
    // notifications, and the proximity blank while a call is up.
    Connections {
        id: calls

        property string ringing: ""
        // A second call waits while one is up; its number, if it has one.
        property bool waits: false
        property string waiting: ""
        property bool active: false

        function contactName(number) {
            return ContactsManager.getContactByNumber(number).name || "";
        }

        function nameOf(number) {
            return contactName(number) || number;
        }

        function onIncomingCall(number) {
            ringing = number;
            Display.turnScreenOn("incoming call");
            AudioManagerCpp.playRingtone();
            HapticManager.vibratePattern([1000, 500]);
            if (shell.incomingCallOverlay)
                shell.incomingCallOverlay.show(number, contactName(number));
            else
                incomingCallOverlayLoader.active = true;
        }

        function onWaitingCall(number) {
            waits = true;
            waiting = number;
            Display.turnScreenOn("waiting call");
            if (shell.incomingCallOverlay)
                shell.incomingCallOverlay.showWaiting(number, contactName(number));
            else
                incomingCallOverlayLoader.active = true;
        }

        // The waiting call was answered, declined or given up.
        function onCallsChanged() {
            if (!waits)
                return;
            const all = JSON.parse(Modem.calls);
            const call = all.find(c => c.state === "waiting");
            const overlay = shell.incomingCallOverlay;
            if (call) {
                waiting = call.number;
                if (overlay && overlay.waiting) {
                    overlay.callerNumber = call.number;
                    overlay.callerName = contactName(call.number);
                }
                return;
            }
            waits = false;
            // The call that was up ended first: this one rings now.
            if (!overlay || Modem.callState === "incoming")
                return;
            if (overlay.waiting)
                overlay.hide();
            overlay.callerNumber = Modem.activeNumber;
            overlay.callerName = contactName(Modem.activeNumber);
            overlay.answeredAt = all[0]?.answeredMs || Date.now();
            if (!overlay.inCall && !overlay.isRinging)
                shell.unloadCallOverlay();
        }

        // The network would not take the waiting call: offer it again.
        function onCallActionFailed() {
            if (waits)
                onWaitingCall(waiting);
        }

        // The network can give the caller's number after the call rings.
        function onActiveNumberChanged(number) {
            if (!active || number === "")
                return;
            if (Modem.callState === "incoming")
                ringing = number;
            if (shell.incomingCallOverlay && !shell.incomingCallOverlay.waiting) {
                shell.incomingCallOverlay.callerNumber = number;
                shell.incomingCallOverlay.callerName = contactName(number);
            }
        }

        function onCallStateChanged(state) {
            active = state === "incoming" || state === "ringing" || state === "active";
            Power.hasActiveCalls = active;
            // The sensor runs only in a call, to blank the screen at the ear.
            Display.setProximityWanted(state === "active");
            if (state !== "active")
                Display.setProximityBlank(false);
            if (state !== "active" && state !== "idle" && state !== "terminated")
                return;
            AudioManagerCpp.stopRingtone();
            HapticManager.cancelVibration();
            ringing = "";
            // The call's end may find the screen proximity-blanked at the ear.
            if (state !== "active")
                Display.turnScreenOn("call " + state);
            // A second call still waits over this one.
            if (state === "active" && waits)
                return;
            if (shell.incomingCallOverlay) {
                if (state === "active" && shell.incomingCallOverlay.isRinging)
                    shell.incomingCallOverlay.connected();
                else
                    shell.incomingCallOverlay.hide();
                if (shell.incomingCallOverlay.inCall)
                    return;
            }
            shell.unloadCallOverlay();
        }

        function onCallEnded(number, kind) {
            if (kind !== "missed")
                return;
            // Missed calls from one number share a notification that counts them.
            const tag = "missed-call:" + number;
            const earlier = NotificationService.notifications.find(n => n.appId === "phone" && n.tag === tag && !n.read);
            const count = earlier ? earlier.count + 1 : 1;
            NotificationService.sendNotification("phone", count > 1 ? qsTr("%n missed calls", "", count) : qsTr("Missed Call"), qsTr("From: %1").arg(nameOf(number) || qsTr("Unknown number")), {
                "icon": "phone-x",
                "category": "call",
                "priority": "high",
                "actions": [
                    {
                        "key": "call_back",
                        "label": qsTr("Call Back")
                    },
                    {
                        "key": "message",
                        "label": qsTr("Message")
                    }
                ],
                "replyTarget": number,
                "tag": tag,
                "count": count
            });
            HapticManager.heavy();
        }

        target: Modem
    }

    // Phone's call log seen clears the missed-call notifications, as Android's does.
    ConfigurationValue {
        property real seenAt: -1

        key: "/apps/phone/callLogSeen"
        defaultValue: 0
        onValueChanged: {
            const at = Number(value) || 0;
            if (seenAt >= 0 && at > seenAt)
                NotificationService.dismissTaggedPrefix("phone", "missed-call:");
            seenAt = at;
        }
        Component.onCompleted: seenAt = Number(value) || 0
    }

    Connections {
        // Only an answered call is at the ear. A ringing one stays lit to be
        // answered: a hand near the top had blanked it, and calls rang out.
        function onProximityNearChanged() {
            if (Modem.callState === "active")
                Display.setProximityBlank(Display.proximityNear);
        }

        target: Display
    }

    Connections {
        function onMessageReceived(sender, text, timestamp, thread) {
            // Silent shows no banner: the screen would wake to nothing.
            if (!NotificationService.isDndEnabled)
                lockScreen.wakeFor("text message");
            NotificationService.sendNotification("messages", calls.nameOf(sender), text, {
                "icon": "message-circle",
                "category": "message",
                "priority": "high",
                "actions": [
                    {
                        "key": "inline-reply",
                        "label": qsTr("Reply")
                    },
                    {
                        "key": "mark_read",
                        "label": qsTr("Mark Read")
                    }
                ],
                "replyTarget": sender,
                "conversation": thread,
                "tag": "sms:" + thread
            });
            HapticManager.medium();
            AudioManagerCpp.playNotificationSound();
        }

        target: Telephonyd
    }

    // The panel shows fewer than 8 bits per channel and nothing below us
    // dithers: break gradient bands over everything, apps included.
    Image {
        anchors.fill: parent
        // Ordered dither: an 8x8 Bayer threshold scaled to one step of the
        // panel's depth, so the panel's truncation rounds instead of bands.
        source: "file:///usr/share/marathon-shell/wallpapers/dither-bayer.png"
        fillMode: Image.Tile
        opacity: (1 << (8 - DeviceProfile.panelDepth)) / 255
        smooth: false
        cache: true
        visible: DeviceProfile.panelDepth < 8 && !MColors.eink
        z: 999998
    }

    // Diagnostic live-FPS readout. Gated by MARATHON_FPS_OVERLAY env
    // (context property, default off). Green >=50, amber >=30, red below.
    // Reads ~2fps at idle (its own 500ms refresh); the real number shows
    // during scrolling/animation.
    Rectangle {
        id: fpsOverlay

        visible: typeof MARATHON_FPS_OVERLAY !== "undefined" && MARATHON_FPS_OVERLAY
        z: 999999
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.topMargin: Constants.statusBarHeight + 4
        anchors.rightMargin: 6
        width: fpsLabel.implicitWidth + 14
        height: fpsLabel.implicitHeight + 8
        radius: 5
        color: "#cc000000"

        Text {
            id: fpsLabel

            anchors.centerIn: parent
            text: (typeof fpsMonitor !== "undefined" ? fpsMonitor.fps.toFixed(0) : "0") + " fps"  // i18n: not user-facing
            font.pixelSize: 15
            font.family: "monospace"
            color: {
                if (typeof fpsMonitor === "undefined")
                    return "#ffffff";
                if (fpsMonitor.fps >= 50)
                    return "#4ade80";
                if (fpsMonitor.fps >= 30)
                    return "#fbbf24";
                return "#f87171";
            }
        }
    }

    // The boot splash, carried on from Plymouth's last frame (marathon-splash-
    // greetd.conf stops its bar at half): the same images at the theme's
    // positions and Plymouth's scale, so the hand-over is invisible. The bar
    // fills once what it covers is ready, then the splash fades out.
    Rectangle {
        id: bootHandover

        property bool drawn: false
        // The wallpaper decoded, the home grid filled, and a PIN typed at
        // boot has unlocked.
        readonly property bool ready: drawn && (bootReadyCap.expired || wallpaperImage.status !== Image.Loading && pageView.homeReady && !(Security.dataEncryption === "pin" && SessionStore.isLocked && !Security.bootUnlocked))

        anchors.fill: parent
        z: 99990
        color: "black"
        visible: typeof MarathonBootHandover !== "undefined" && MarathonBootHandover && opacity > 0

        Connections {
            target: shell.shellWindow
            enabled: bootHandover.visible && !bootHandover.drawn
            function onFrameSwapped() {
                bootHandover.drawn = true;
            }
        }

        Timer {
            id: bootReadyCap

            property bool expired: false

            interval: 1500
            running: bootHandover.drawn
            onTriggered: expired = true
        }

        MarathonBootSplash {
            id: bootSplash

            anchors.fill: parent
            deviceScale: typeof PlymouthScale !== "undefined" ? PlymouthScale : 1
            progress: 0.5
        }

        NumberAnimation {
            running: bootHandover.visible && !bootHandover.ready
            target: bootSplash
            property: "progress"
            to: 0.9
            duration: bootReadyCap.interval
        }

        SequentialAnimation {
            running: bootHandover.visible && bootHandover.ready
            NumberAnimation {
                target: bootSplash
                property: "progress"
                to: 1
                duration: MMotion.ms(200)
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: bootHandover
                property: "opacity"
                to: 0
                duration: MMotion.ms(240)
                easing.type: Easing.InOutQuad
            }
        }
    }

    // The letters the compositor opens apps for with the speed key modifier.
    Binding {
        target: shell.compositor
        when: shell.compositor !== null
        property: "speedKeyLetters"
        value: Object.keys(SettingsManagerCpp.speedKeys || {}).join("")
    }
    Binding {
        target: shell.compositor
        when: shell.compositor !== null
        property: "speedKeyModifier"
        value: DeviceProfile.speedKey || "super"
    }
    Binding {
        target: shell.compositor
        when: shell.compositor !== null
        property: "keyRemaps"
        value: SettingsManagerCpp.keyRemaps || {}
    }
    Binding {
        target: shell.compositor
        when: shell.compositor !== null
        property: "keyRemapsActive"
        value: !SessionStore.isLocked
    }
    Binding {
        target: shell.compositor
        when: shell.compositor !== null
        property: "keyCapture"
        value: SettingsManagerCpp.keyCapture && !SessionStore.isLocked
    }

    // Settings > Trackpad: "gesture" (scroll and caret) or "mouse" (pointer).
    Binding {
        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
        property: "mode"
        value: SettingsManagerCpp.trackpadMode
    }
    Binding {
        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
        property: "naturalScroll"
        value: SettingsManagerCpp.trackpadNaturalScroll
    }
    Binding {
        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
        property: "speed"
        value: SettingsManagerCpp.trackpadSpeed
    }

    // On the home screen the trackpad moves a selection over the apps, and
    // its press opens one, as a BlackBerry's did.
    Binding {
        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
        property: "navigation"
        value: shell.state === "home" && !UIStore.appWindowOpen && !UIStore.searchOpen && !UIStore.quickSettingsOpen && pageView.trackpadNavigates && SettingsManagerCpp.trackpadMode === "gesture"
    }
    Binding {
        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
        property: "androidArrows"
        value: SettingsManagerCpp.trackpadAndroidArrows
    }
    Connections {
        function onStep(dx, dy) {
            pageView.trackpadStep(dx, dy);
        }
        function onActivated() {
            pageView.trackpadActivate();
        }
        // The first touch shows where the selection is.
        function onActiveChanged() {
            if (TrackpadInput.active && TrackpadInput.navigation)
                pageView.trackpadStep(0, 0);
        }

        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
    }

    // The trackpad combination: strokes while locked unlock as the PIN does,
    // and Settings records a new one through the same recogniser.
    Binding {
        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
        property: "strokes"
        value: Security.recordingCombo || (SessionStore.isLocked && Security.hasTrackpadCombo && Display.screenOn)
    }

    Connections {
        function onStroke(direction) {
            if (Security.recordingCombo) {
                Security.recordStroke(direction);
            } else {
                comboEntry.combo += direction;
                comboEntry.restart();
            }
            HapticManager.tick();
        }
        function onStrokeSubmit() {
            if (comboEntry.combo !== "")
                comboEntry.submit();
        }

        target: typeof TrackpadInput !== "undefined" ? TrackpadInput : null
    }

    // A pause ends the combination.
    Timer {
        id: comboEntry

        property string combo: ""

        function submit() {
            stop();
            if (combo.length >= 4)
                Security.authenticateTrackpadCombo(combo);
            combo = "";
        }

        interval: 900
        onTriggered: submit()
    }

    // The mouse or trackpad pointer, drawn by the shell over everything (Qt's
    // own stays hidden); CursorManager shows it while the pointer moves.
    Image {
        // The arrow's tip sits at (1, 1) of its 32-unit grid.
        readonly property real hotspot: width / 32

        source: "qrc:/images/cursor.svg"
        width: Math.round(24 * Constants.scaleFactor)
        height: width
        sourceSize: Qt.size(width, height)
        x: CursorManager.position.x - hotspot
        y: CursorManager.position.y - hotspot
        z: 100000
        visible: CursorManager.cursorVisible
        enabled: false
    }
}
