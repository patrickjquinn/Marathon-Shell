import QtQuick
import QtQuick.Window
import MarathonOS.Shell 1.0

QtObject {
    id: root

    property var shell: null
    property var compositor: null
    // Turns the scene with an animation (SceneTurn); without it, at once.
    property var turner: null
    // Only an app turns with the phone; the shell's own screens stay upright.
    readonly property bool appForeground: shell !== null && shell.state === "app"
    readonly property string appId: appForeground ? UIStore.currentAppId : ""
    // Android turns its own display: the scene stays upright under it, and
    // each Android app keeps the orientation it asks for.
    readonly property bool androidApp: appId.startsWith("deckard.")
    // A Marathon app turns only when its manifest says it may; other apps
    // (Flatpaks, desktop apps) resize to whatever they are given.
    readonly property bool appTurns: {
        if (!appForeground || androidApp)
            return false;
        const app = AppModel.getApp(appId);
        return !app.id || app.rotates === true;
    }
    readonly property string phoneOrientation: Display.rotationLocked ? "portrait" : Display.orientation
    readonly property string orientation: appTurns ? phoneOrientation : "portrait"
    readonly property int androidRotation: androidApp ? {
        "landscape": 1,
        "portrait-inverted": 2,
        "landscape-inverted": 3
    }[phoneOrientation] || 0 : 0

    readonly property bool rotationWanted: appTurns || androidApp
    onRotationWantedChanged: Display.setRotationWanted(rotationWanted)
    onAndroidRotationChanged: Display.setAndroidRotation(androidRotation)

    onOrientationChanged: {
        Logger.info("ShellInitialization", "Setting output orientation to: " + orientation);
        if (turner)
            turner.turn(orientation);
        else if (compositor)
            compositor.setOutputOrientation(orientation);
    }

    function initialize(shellRef, rootWindow) {
        root.shell = shellRef;
        // Prefer ScreenMetricsCpp.dpi when available so MARATHON_FORCE_DPI
        // (used for QEMU validation) takes effect; fall back to Qt's
        // pixelDensity-derived DPI on real hardware.
        var deviceDpi = (typeof ScreenMetricsCpp !== 'undefined' && ScreenMetricsCpp && ScreenMetricsCpp.dpi > 0) ? ScreenMetricsCpp.dpi : Screen.pixelDensity * 25.4;
        Constants.updateScreenSize(shellRef.width, shellRef.height, deviceDpi);
        UIStore.maxQuickSettingsHeight = Qt.binding(() => shellRef.maxQuickSettingsHeight);
        UIStore.quickSettingsThreshold = Qt.binding(() => shellRef.quickSettingsThreshold);
        Logger.info("ShellInitialization", "Screen size: " + shellRef.width + "x" + shellRef.height + " @ " + Math.round(deviceDpi) + " DPI");
        Logger.info("ShellInitialization", "Scale factor: " + Constants.scaleFactor + " (base: " + (Constants.screenHeight / Constants.baseHeight) + " x user: " + Constants.userScaleFactor + ")");
        shellRef.forceActiveFocus();
        Logger.info("ShellInitialization", "Marathon Shell initialized");
        root.compositor = root.initializeCompositor(rootWindow);
        if (BluetoothManagerCpp.enabled)
            root.startBluetoothReconnect(shellRef);

        root.logSystemServices();
        return root.compositor;
    }

    function initializeCompositor(rootWindow) {
        if (!rootWindow) {
            Logger.info("ShellInitialization", "No root window provided (Wayland not available)");
            return null;
        }
        var compositor = WaylandCompositorManager.createCompositor(rootWindow);
        if (compositor)
            Logger.info("ShellInitialization", "Wayland Compositor initialized: " + compositor.socketName);
        else
            Logger.info("ShellInitialization", "Wayland Compositor not available on this platform");
        return compositor;
    }

    function logSystemServices() {
        Logger.info("ShellInitialization", "System Services initialized: NetworkManager, PowerManager, AudioManager, BluetoothManager, ModemManager, MPRIS2Controller");
    }

    function startBluetoothReconnect(shellRef) {
        if (shellRef && shellRef.bluetoothReconnectTimer)
            shellRef.bluetoothReconnectTimer.start();
    }

    // The display is off with the screen, and at the ear in a call; on
    // e-paper it comes up for a moment to update the sleep screen.
    function applyDisplayPower() {
        if (root.compositor)
            root.compositor.setCompositorActive((Display.screenOn || Display.sleepScreenUpdate) && !Display.proximityBlanked, !Display.screenOn);
    }

    Component.onCompleted: {
        Display.screenStateChanged.connect(applyDisplayPower);
        Display.proximityBlankedChanged.connect(applyDisplayPower);
        Display.sleepScreenUpdateChanged.connect(applyDisplayPower);
    }
}
