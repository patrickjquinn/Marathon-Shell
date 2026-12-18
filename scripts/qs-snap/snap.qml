import "../../shell/qml/components"
import MarathonOS.Shell
import QtQuick
import QtQuick.Window

// The shade open over the home wallpaper under the real status bar, as
// MarathonShell.qml places them, with sample state. Args: device state out.
Window {
    id: win

    readonly property var args: Qt.application.arguments.slice(Qt.application.arguments.indexOf("--") + 1)
    readonly property string mode: args[1]
    readonly property var spec: args[0] === "jolla" ? {
        "w": 1032,
        "h": 2272,
        "sf": 336 / 160 * 1.25,
        "dpi": 392,
        "cutout": Qt.rect(310, 0, 414, 66)
    } : {
        "w": 720,
        "h": 720,
        "sf": 240 / 160,
        "dpi": 295,
        "cutout": Qt.rect(0, 0, 0, 0)
    }
    readonly property real statusH: Math.max(Math.round(28 * spec.sf), spec.cutout.y + spec.cutout.height)

    // Named items and text, in screen pixels; text adds its baseline and inked width.
    function dump(item) {
        if (!item.visible || item.opacity === 0)
            return ;

        const p = item.mapToItem(null, 0, 0);
        const r = [Math.round(p.x * 10) / 10, Math.round(p.y * 10) / 10, Math.round(item.width * 10) / 10, Math.round(item.height * 10) / 10];
        if (item.text !== undefined && typeof item.text === "string" && item.text !== "" && item.baselineOffset !== undefined)
            console.warn("geom text", JSON.stringify(item.text), r.join(" "), "baseline", Math.round((p.y + item.baselineOffset) * 10) / 10, "inked", Math.round(item.contentWidth), "px", item.font.pixelSize);
        else if (item.objectName)
            console.warn("geom", item.objectName, r.join(" "));
        for (let i = 0; i < item.children.length; ++i) dump(item.children[i])
    }

    width: spec.w
    height: spec.h
    visible: true
    color: "black"
    Component.onCompleted: {
        Constants.scaleFactor = spec.sf;
        Constants.dpi = spec.dpi;
        Constants.pixelsPerMm = spec.dpi / 25.4;
        Constants.screenWidth = width;
        Constants.screenHeight = height;
        Constants.isSquareScreen = width === height;
        Constants.displayCutout = spec.cutout;
        Constants.statusBarHeight = statusH;
        SettingsManagerCpp.timeFormat = "24h";
        SystemStatusStore.timeString = "08:42";
        SystemStatusStore.isWifiOn = true;
        Network.wifiConnected = true;
        SystemStatusStore.wifiConnected = true;
        SystemStatusStore.wifiNetwork = "Quinn Home";
        SystemStatusStore.wifiStrength = 80;
        SystemStatusStore.carrier = "eir";
        SystemStatusStore.dataType = "5G";
        SystemStatusStore.cellularStrength = 60;
        SystemStatusStore.isBluetoothOn = true;
        SystemStatusStore.isBluetoothConnected = true;
        SystemStatusStore.batteryLevel = 64;
        SystemControlStore.isWifiOn = true;
        SystemControlStore.isCellularDataOn = true;
        SystemControlStore.isBluetoothOn = true;
        SystemControlStore.isLocationOn = true;
        SystemControlStore.isVibrationOn = true;
        SystemControlStore.isAutoBrightnessOn = true;
        SystemControlStore.brightness = 62;
        SystemControlStore.volume = 40;
        HapticManager.available = true;
        BluetoothManagerCpp.pairedDevices = [{
            "name": "WH-1000XM5",
            "alias": "WH-1000XM5",
            "connected": true
        }];
        Power.batteryLevel = 64;
        Power.estimatedBatteryTime = 9 * 60 + 12;
        const now = new Date();
        const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 7, 0);
        AlarmManagerCpp.nextAlarm = tomorrow.getTime();
        const pad = (n) => {
            return (n < 10 ? "0" : "") + n;
        };
        CalendarEventsClient.events = [{
            "title": "Team stand-up",
            "date": tomorrow.getFullYear() + "-" + pad(tomorrow.getMonth() + 1) + "-" + pad(tomorrow.getDate()),
            "time": "10:30",
            "allDay": false,
            "recurring": "none"
        }];
        if (mode === "playing" || mode === "paused") {
            MPRIS2Controller.hasActivePlayer = true;
            MPRIS2Controller.trackTitle = "Teardrop";
            MPRIS2Controller.trackArtist = "Massive Attack";
            MPRIS2Controller.trackAlbum = "Mezzanine";
            MPRIS2Controller.playerName = "Music";
            MPRIS2Controller.canGoPrevious = true;
            MPRIS2Controller.canGoNext = true;
            MPRIS2Controller.isPlaying = true;
        }
        UIStore.quickSettingsOpen = true;
        loader.active = true;
        if (mode === "paused")
            MPRIS2Controller.isPlaying = false;

        UIStore.quickSettingsHeight = loader.item.qs.maxHeight;
        shot.start();
    }

    Image {
        id: wallpaper

        anchors.fill: parent
        source: Qt.resolvedUrl("../../shell/resources/wallpapers/meridian.jpg")
        fillMode: Image.PreserveAspectCrop
    }

    Loader {
        id: loader

        active: false
        anchors.fill: parent

        sourceComponent: Item {
            readonly property alias qs: qs

            MarathonStatusBar {
                width: parent.width
                height: Constants.statusBarHeight
            }

            MarathonQuickSettings {
                id: qs

                y: Constants.statusBarHeight
                width: parent.width
                availableHeight: parent.height - Constants.statusBarHeight
                maxHeight: Math.min(availableHeight, fitHeight)
                height: maxHeight
                clip: true
            }
            // MarathonShell.qml's quickSettingsOverlay, open.

            Rectangle {
                y: qs.y + qs.height
                width: parent.width
                height: parent.height - y
                color: "#000000"
                opacity: 0.6
            }

        }

    }

    Timer {
        id: shot

        interval: 1500
        onTriggered: {
            const qs = loader.item.qs;
            console.warn("qs-snap", JSON.stringify({
                "columns": qs.tileColumns,
                "tileWidth": qs.tileWidth,
                "disc": qs.discSize,
                "label": qs.labelSize,
                "status": qs.statusSize,
                "roomy": qs.roomy,
                "fit": qs.fitHeight,
                "available": qs.availableHeight
            }));
            win.dump(win.contentItem);
            win.contentItem.grabToImage((r) => {
                r.saveToFile(win.args[2]);
                Qt.quit();
            });
        }
    }

}
