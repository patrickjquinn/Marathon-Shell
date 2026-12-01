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
    // A Marathon app turns only when its manifest says it may; other apps
    // (Flatpaks, desktop apps) resize to whatever they are given.
    readonly property bool appTurns: {
        if (!appForeground)
            return false;
        const app = AppModel.getApp(appId);
        return !app.id || app.rotates === true;
    }
    readonly property string orientation: appTurns && !Display.rotationLocked ? Display.orientation : "portrait"

    onAppTurnsChanged: Display.setRotationWanted(appTurns)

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

    Component.onCompleted: {
        Display.screenStateChanged.connect(function (on) {
            if (root.compositor)
                root.compositor.setCompositorActive(on);
        });
    }
}
