pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica
import "../core/Agenda.js" as Agenda
import "../core/Clock.js" as Clock

// Quick Settings, laid out as a top menu: the date, Settings and Power; cards
// for Wi-Fi, mobile data and Bluetooth; a grid of switches; the sliders; now
// playing; the next alarm, the next event and the battery; and shortcuts.
// Ambiences are picked in Settings > Ambience; notifications live in the Hub.
// It frosts the whole screen below the status bar, which sits on it.
//
// Discs: lit, a switch that is on (or music playing); a ring, a switch that
// is off; flat, an action or a link. Corners: discs round, cards and
// artwork by Silica's padding, sliders Silica's own.
Item {
    id: quickSettings

    readonly property real scaleFactor: Constants.scaleFactor || 1.0
    readonly property bool compactLayout: Constants.isSquareScreen || Constants.screenHeight < 800

    // The shade's fully-open height, supplied by the shell. `height` grows
    // from 0 while the shade opens, so it cannot be used to decide whether
    // the content overflows -- every open would briefly look like overflow
    // at every scale.
    property real maxHeight: 0
    // The most the shade may take; the layout is chosen from it.
    property real availableHeight: maxHeight
    // The status bar's height above the shade: its surface reaches under it.
    property real surfaceTop: 0
    // How far down the content reaches, within the open shade.
    readonly property real contentFit: Math.max(1, Math.min(maxHeight, shadeScroll.contentHeight))

    // What the shade frosts, bottom to top: the open app, or the wallpaper
    // and the home screen.
    property var backdrops: []

    // A tall screen (a phone upright) has the height for every switch on one
    // page; a square or wide one pages them in two rows.
    readonly property bool roomy: width > 0 && availableHeight >= 1.5 * width

    // Switches across: as many as fit two touch targets (a disc's and as much
    // for its name) or the widest name in the compact type, whichever is
    // wider: three on a square phone, four on a tall one, up to five on a
    // tablet or a monitor. The larger type follows where the columns hold it.
    readonly property real contentWidth: Math.max(0, width - Silica.Theme.horizontalPageMargin * 2)
    readonly property real gridGap: Silica.Theme.paddingSmall
    readonly property real compactDisc: Silica.Theme.itemSizeExtraSmall * 0.75
    // The smallest disc a tall shade draws: Silica's small icon, padded.
    readonly property real discFloor: Silica.Theme.iconSizeSmall + Silica.Theme.paddingSmall
    // A switch's disc inset, the gap to its name and the name's right margin (MQSTile).
    readonly property real tileChrome: Silica.Theme.paddingMedium * 2 + Silica.Theme.paddingSmall
    // A switch card's: the disc's inset and gap, a gap to the hairline and
    // the chevron's column (MQSCard).
    readonly property real cardChrome: Silica.Theme.paddingMedium * 3 + Silica.Theme.iconSizeExtraSmall
    // What a card keeps for its name: 5.5 ems, a name such as "WH-1000XM5".
    readonly property real cardNameEms: 5.5
    readonly property real widestSmall: widest(smallMetrics)
    readonly property real widestExtraSmall: widest(extraSmallMetrics)
    readonly property real tileMinWidth: Math.max(2 * Constants.touchTargetMinimum, tileChrome + (roomy ? discFloor : compactDisc) + widestExtraSmall)
    readonly property int tileColumns: Math.max(3, Math.min(5, Math.floor((contentWidth + gridGap) / (tileMinWidth + gridGap))))
    readonly property real tileWidth: (contentWidth - (tileColumns - 1) * gridGap) / tileColumns
    // The cards (connectivity, the info row) and the shortcuts stay three
    // across, whatever the switches do.
    readonly property real cardWidth: (contentWidth - 2 * gridGap) / 3
    // The largest disc that leaves a switch its widest name and a card its name's room.
    function discRoom(widestName, labelPx) {
        return Math.floor(Math.min(tileWidth - tileChrome - widestName, cardWidth - cardChrome - cardNameEms * labelPx));
    }
    // Every switch, card and row shares one type scale and one disc: the
    // larger text where a tall shade's columns hold it beside the compact
    // disc, and on a tall shade the largest disc up to Silica's small item
    // that leaves the names their room.
    readonly property bool largeText: roomy && discRoom(widestSmall, Silica.Theme.fontSizeSmall) >= compactDisc
    readonly property real labelSize: largeText ? Silica.Theme.fontSizeSmall : Silica.Theme.fontSizeExtraSmall
    readonly property real statusSize: largeText ? Silica.Theme.fontSizeExtraSmall : Silica.Theme.fontSizeTiny
    readonly property real discSize: roomy ? Math.max(discFloor, Math.min(Silica.Theme.itemSizeExtraSmall, discRoom(largeText ? widestSmall : widestExtraSmall, labelSize))) : compactDisc
    // Three fifths of the disc, as Silica's small icon in the compact disc.
    readonly property real glyphSize: Math.round(discSize * 0.6)
    // Every row (cards, switches, sliders, now playing) is as tall as a card:
    // the disc or the text, padded.
    // A card's chevron column: what the name's room leaves, from the chevron
    // and a small padding up to a medium padding each side of it.
    readonly property real chevronColumn: Math.max(Silica.Theme.iconSizeExtraSmall + Silica.Theme.paddingSmall, Math.min(Silica.Theme.iconSizeExtraSmall + Silica.Theme.paddingMedium * 2, cardWidth - Silica.Theme.paddingMedium * 2 - Silica.Theme.paddingSmall - discSize - cardNameEms * labelSize))
    readonly property real rowHeight: Math.max(discSize, Math.ceil(labelMetrics.height) + Math.ceil(statusMetrics.height)) + Silica.Theme.paddingMedium * 2
    // Between every two sections, and from the status bar to the date: on a
    // tall shade, which has the height, the page's side margin.
    readonly property real sectionGap: roomy ? Math.max(Silica.Theme.paddingLarge, Silica.Theme.horizontalPageMargin) : Silica.Theme.paddingLarge

    // Reads the metrics' font, so it is measured again when the font changes.
    function widest(metrics) {
        return metrics.font.pixelSize > 0 ? gridTiles.reduce((w, t) => Math.max(w, Math.ceil(metrics.advanceWidth(t.label))), 0) : 0;
    }
    FontMetrics {
        id: smallMetrics
        font.family: Silica.Theme.fontFamily
        font.pixelSize: Silica.Theme.fontSizeSmall
    }
    FontMetrics {
        id: extraSmallMetrics
        font.family: Silica.Theme.fontFamily
        font.pixelSize: Silica.Theme.fontSizeExtraSmall
    }
    FontMetrics {
        id: labelMetrics
        font.family: Silica.Theme.fontFamily
        font.pixelSize: quickSettings.labelSize
    }
    FontMetrics {
        id: statusMetrics
        font.family: Silica.Theme.fontFamily
        font.pixelSize: quickSettings.statusSize
    }

    signal closed
    signal launchApp(var app)
    // Emitted when the Power quick-action is tapped. Wired by
    // MarathonShell.qml to showPowerMenu() — never a hard shutdown here.
    signal powerRequested

    // Long-press on Hotspot shows what a client needs to join.
    property bool hotspotDetailsShown: false
    onVisibleChanged: {
        if (!visible) {
            hotspotDetailsShown = false;
            return;
        }
        refreshAgenda();
        CalendarEventsClient.refresh();
    }

    // How far the content is uncovered, 0..1; drives its reveal so it
    // follows the finger.
    readonly property real openProgress: Math.min(1, height / contentFit)
    // Drawn out of sight, as open, after the shell starts: laid out at the
    // first pull it held the finger up for a quarter of a second.
    property bool warming: false
    // Shut, the shade follows nothing: a binding that returns itself while
    // not live holds its last value until the shade opens. Built live.
    property bool live: true

    // What is behind the shade, frosted live, over the open shade's region
    // and the status bar's, so a drag does not redraw it. Where the GPU is
    // too weak, the ambience at that size, so a drag doesn't reload it.
    Item {
        id: surface

        y: -quickSettings.surfaceTop
        width: parent.width
        height: quickSettings.height > 0 ? quickSettings.height + quickSettings.surfaceTop : 0
        clip: true

        FrostedBackdrop {
            id: frost

            anchors.fill: parent
            visible: supported && quickSettings.backdrops.length > 0
            sources: quickSettings.backdrops
            region: Qt.rect(quickSettings.x, quickSettings.y - quickSettings.surfaceTop, quickSettings.width, quickSettings.maxHeight + quickSettings.surfaceTop)
            light: AmbienceService.light
            tone: ambience.tone
        }
        KeelAmbienceBackground {
            id: ambience

            width: parent.width
            height: quickSettings.maxHeight + quickSettings.surfaceTop
            visible: !frost.visible
            wallpaper: AmbienceService.wallpaperUrl
            light: AmbienceService.light
            brightest: AmbienceService.brightest
            darkest: AmbienceService.darkest
        }
    }

    // The drawn height: follows UIStore while a finger drags the shade and
    // springs to each new height from the release velocity.
    readonly property alias drawnHeight: shadeDrag.value
    property bool captureWhenClosed: false

    onDrawnHeightChanged: if (captureWhenClosed && drawnHeight <= 0) {
        captureWhenClosed = false;
        Qt.callLater(SystemControlStore.captureScreenshot);
    }
    readonly property alias tracker: shadeDrag

    // A drag always comes to rest shut or fully open.
    function rest() {
        if (UIStore.quickSettingsDragging)
            return;
        const h = UIStore.quickSettingsHeight;
        if (h !== 0 && h !== maxHeight) {
            if (UIStore.quickSettingsOpen)
                UIStore.openQuickSettings();
            else
                UIStore.closeQuickSettings();
        }
        if (!shadeDrag.settling && shadeDrag.value !== UIStore.quickSettingsHeight)
            shadeDrag.settleTo(UIStore.quickSettingsHeight);
    }

    GestureTracker {
        id: shadeDrag

        commitDistance: quickSettings.contentFit * Constants.quickSettingsDismissThreshold
        settleDuration: MMotion.reduceMotion ? MMotion.micro : Constants.animationSlow
    }

    Connections {
        function onQuickSettingsHeightChanged() {
            if (UIStore.quickSettingsDragging)
                shadeDrag.move(UIStore.quickSettingsHeight);
            else
                shadeDrag.settleTo(UIStore.quickSettingsHeight);
        }
        // Keeps the release velocity for the settle that follows. The drag's
        // owner decides once this returns; rest() catches one that did not.
        function onQuickSettingsDraggingChanged() {
            if (UIStore.quickSettingsDragging)
                return;
            if (shadeDrag.active)
                shadeDrag.release();
            Qt.callLater(quickSettings.rest);
        }

        target: UIStore
    }

    // Drag inside the shade for "follow-finger then snap" close. Grabs
    // the shade chrome (NOT tiles/sliders) and shrinks quickSettingsHeight
    // per-frame as the finger moves up; snaps open/closed on release.
    MAxisDrag {
        id: dismissDrag
        // Overflowing content scrolls first; the shade closes from its end.
        // Held while active: shrinking the shade moves atYEnd.
        // E-paper pages the content (einkScroll), which closes past its end.
        enabled: active || !shadeScroll.overflows || (!MMotion.instant && shadeScroll.atYEnd)
        horizontal: false
        property real startY: 0
        property real startHeight: 0
        // E-paper: the shade stays put, and closes in one cut once the swipe
        // up passes a share of it.
        function closeOnPaper() {
            if (UIStore.quickSettingsOpen && startY - along(centroid.scenePosition) > startHeight * MMotion.swipeShare) {
                UIStore.quickSettingsDragging = false;
                UIStore.closeQuickSettings();
            }
        }
        onActiveChanged: {
            if (active) {
                startY = along(MMotion.instant ? centroid.scenePressPosition : centroid.scenePosition);
                // From where the shade is drawn: a settle in flight is caught, not skipped.
                startHeight = quickSettings.drawnHeight;
                UIStore.quickSettingsDragging = true;
                // E-paper: the whole swipe may arrive in this one update.
                if (MMotion.instant)
                    closeOnPaper();
            } else {
                UIStore.quickSettingsDragging = false;
                const dy = along(centroid.scenePosition) - startY;
                const vy = speed();
                // E-paper: a swipe up closed it already, or a flick does now.
                if (MMotion.instant) {
                    if (vy < -800)
                        UIStore.closeQuickSettings();
                    return;
                }
                // Fling up OR more than a third of the content swept up → close.
                if (vy < -800 || -dy > Math.min(startHeight, quickSettings.contentFit) * 0.33)
                    UIStore.closeQuickSettings();
                else
                    UIStore.openQuickSettings();
            }
        }
        onCentroidChanged: {
            if (!active)
                return;
            const dy = along(centroid.scenePosition) - startY;
            if (MMotion.instant) {
                closeOnPaper();
                return;
            }
            if (dy >= 0) {
                // pull-down past open → iOS rubber-band resistance
                const c = 0.55;
                const dim = Math.max(1, startHeight);
                const resisted = dim - dim / (dy * c / dim + 1);
                UIStore.quickSettingsHeight = startHeight + resisted;
            } else {
                // pull-up shrinking toward 0 → linear (natural close)
                UIStore.quickSettingsHeight = Math.max(0, startHeight + dy);
            }
        }
    }

    // ── The switch grid ───────────────────────────────────────
    // Settings › Quick settings switches tiles off by these IDs.
    function enabledOnly(list) {
        const enabled = SettingsManagerCpp.enabledQuickSettingsTiles;
        return list.filter(tile => enabled.indexOf(tile.id) >= 0);
    }

    function onOff(on) {
        return on ? qsTr("On") : qsTr("Off");
    }
    function signalWord(percent) {
        return percent >= 75 ? qsTr("strong") : percent >= 50 ? qsTr("good") : percent >= 25 ? qsTr("fair") : qsTr("weak");
    }

    // Hardware tiles only when the hardware exists: without it they control nothing.
    // `route` is the Settings page holding a tile opens. The order is the pages'.
    readonly property var tiles: {
        if (!live)
            return tiles;
        const bluetoothDevice = BluetoothManagerCpp.pairedDevices.find(d => d.connected) || null;
        const wifiOn = SystemControlStore.shown("wifi", SystemControlStore.isWifiOn);
        const wifiJoined = wifiOn && SystemStatusStore.wifiConnected && SystemStatusStore.wifiNetwork !== "";
        var t = [];
        if (Network.wifiAvailable)
            t.push({
                id: "wifi",
                icon: "wifi-high",
                route: "wifi",
                label: wifiJoined ? SystemStatusStore.wifiNetwork : qsTr("Wi-Fi"),
                //: Quick settings Wi-Fi tile status, e.g. "Wi-Fi · strong"
                status: wifiJoined ? qsTr("Wi-Fi · %1").arg(signalWord(SystemStatusStore.wifiStrength)) : wifiOn ? qsTr("Not connected") : qsTr("Off"),
                on: wifiOn
            });
        if (Modem.modemAvailable) {
            const dataOn = SystemControlStore.shown("cellular", SystemControlStore.isCellularDataOn);
            t.push({
                id: "cellular",
                icon: "cell-signal-full",
                route: "cellular",
                label: SystemStatusStore.carrier || qsTr("Mobile"),
                //: Quick settings mobile tile status: network type and signal, e.g. "LTE · good"
                status: dataOn ? (SystemStatusStore.dataType ? qsTr("%1 · %2").arg(SystemStatusStore.dataType).arg(signalWord(SystemStatusStore.cellularStrength)) : signalWord(SystemStatusStore.cellularStrength)) : Modem.dataFailed ? qsTr("Can't connect") : Modem.modemEnabled && !Modem.simPresent ? qsTr("No SIM") : Modem.modemEnabled && !Modem.registered ? qsTr("No service") : qsTr("Data off"),
                on: dataOn,
                available: dataOn || !Modem.modemEnabled || Modem.simPresent
            });
        }
        const btOn = SystemControlStore.shown("bluetooth", SystemControlStore.isBluetoothOn);
        t.push({
            id: "bluetooth",
            icon: "bluetooth",
            route: "bluetooth",
            label: btOn && bluetoothDevice ? (bluetoothDevice.alias || bluetoothDevice.name) : qsTr("Bluetooth"),
            status: !btOn ? qsTr("Off") : bluetoothDevice ? qsTr("Connected") : qsTr("On · no device"),
            on: btOn
        }, {
            id: "airplane",
            icon: "airplane-tilt",
            label: qsTr("Flight"),
            on: SystemControlStore.shown("airplane", SystemControlStore.isAirplaneModeOn)
        }, {
            id: "silent",
            route: "sound",
            icon: "bell-slash",
            label: qsTr("Silent"),
            on: SystemControlStore.isSilent
        });
        if (FlashlightManagerCpp.available)
            t.push({
                id: "torch",
                icon: "flashlight",
                label: qsTr("Torch"),
                on: SystemControlStore.isFlashlightOn
            });
        if (Network.hotspotSupported)
            t.push({
                id: "hotspot",
                icon: "broadcast",
                label: qsTr("Hotspot"),
                on: SystemControlStore.shown("hotspot", SystemControlStore.isHotspotOn)
            });
        t.push({
            id: "location",
            icon: "map-pin",
            label: qsTr("Location"),
            on: SystemControlStore.isLocationOn
        }, {
            id: "nightlight",
            route: "display",
            icon: "moon",
            label: qsTr("Night"),
            on: SystemControlStore.isNightLightOn
        });
        if (Display.rotationAvailable)
            t.push({
                id: "rotation",
                route: "display",
                icon: "device-rotate",
                label: qsTr("Rotate"),
                status: SystemControlStore.isRotationLocked ? qsTr("Locked") : qsTr("Auto"),
                on: !SystemControlStore.isRotationLocked
            });
        if (HapticManager.available)
            t.push({
                id: "vibration",
                route: "sound",
                icon: "vibrate",
                label: qsTr("Vibrate"),
                on: SystemControlStore.isVibrationOn
            });
        if (typeof TrackpadInput !== "undefined" && TrackpadInput.available)
            t.push({
                id: "trackpad",
                route: "trackpad",
                icon: "cursor",
                label: qsTr("Pointer"),
                on: SettingsManagerCpp.trackpadMode === "mouse"
            });
        // E-paper's own control, first and always there: the flashing
        // clear that takes the ghosts away (docs/design/EINK_MODE.md).
        const refresh = Display.refreshControls ? [
            {
                id: "refresh",
                route: "display",
                icon: "arrows-clockwise",
                label: qsTr("Refresh"),
                status: qsTr("Clear ghosting"),
                on: false
            }
        ] : [];
        return refresh.concat(enabledOnly(t));
    }
    // Wi-Fi, mobile data and Bluetooth are cards; the rest are switches.
    readonly property var cardIds: ["wifi", "cellular", "bluetooth"]
    readonly property var cards: tiles.filter(t => cardIds.indexOf(t.id) >= 0)
    readonly property var gridTiles: tiles.filter(t => cardIds.indexOf(t.id) < 0)
    // Switches all on one page on a tall screen, else in pages of two rows.
    // Paged by id: statuses change every few seconds, and a page made of
    // the tiles themselves would rebuild every tile on it each time.
    readonly property int tilesPerPage: roomy ? Math.max(1, gridTiles.length) : 2 * tileColumns
    readonly property var tileIds: gridTiles.map(t => t.id)
    property var tilePages: []
    // Later, once: a new switch changes the count and the page size together,
    // and each rebuilt every tile.
    onTileIdsChanged: Qt.callLater(repage)
    // Turned, the shade changes between one page and pages of two rows.
    onTilesPerPageChanged: Qt.callLater(repage)
    Component.onCompleted: {
        repage();
        refreshAgenda();
        followPlayer();
        live = Qt.binding(() => drawnHeight > 0 || warming);
    }
    function repage() {
        const ids = tileIds;
        const pages = [];
        for (let i = 0; i < ids.length; i += tilesPerPage)
            pages.push(ids.slice(i, i + tilesPerPage));
        if (JSON.stringify(pages) !== JSON.stringify(tilePages))
            tilePages = pages;
    }
    function tileById(id) {
        return tiles.find(x => x.id === id) || null;
    }
    readonly property bool powerShown: SettingsManagerCpp.enabledQuickSettingsTiles.indexOf("power") >= 0
    readonly property bool autoBrightnessShown: Display.lightAvailable && SettingsManagerCpp.enabledQuickSettingsTiles.indexOf("autobrightness") >= 0

    // ── Now playing ───────────────────────────────────────────
    // As iOS keeps a paused session: shown once a player has played, kept
    // while it is paused or stopped, gone when its app quits or ten
    // minutes after it stopped playing.
    property bool mediaPlayed: false
    readonly property bool mediaShown: mediaPlayed && MPRIS2Controller.hasActivePlayer
    function followPlayer() {
        if (!MPRIS2Controller.hasActivePlayer) {
            mediaPlayed = false;
            mediaExpiry.stop();
        } else if (MPRIS2Controller.isPlaying) {
            mediaPlayed = true;
            mediaExpiry.stop();
        } else if (mediaPlayed) {
            mediaExpiry.restart();
        }
    }
    Connections {
        target: MPRIS2Controller
        function onIsPlayingChanged() {
            quickSettings.followPlayer();
        }
        function onHasActivePlayerChanged() {
            quickSettings.followPlayer();
        }
    }
    Timer {
        id: mediaExpiry

        objectName: "mediaExpiry"
        interval: 10 * 60 * 1000
        onTriggered: quickSettings.mediaPlayed = false
    }

    // ── Next alarm, next event, battery ───────────────────────
    // Re-read as the shade opens: what is next moves with the clock.
    property date now: new Date()
    property var nextEvent: null
    function refreshAgenda() {
        now = new Date();
        let events = SettingsManagerCpp.get("calendar/events", []);
        if (typeof events === "string") {
            try {
                events = JSON.parse(events);
            } catch (e) {
                events = [];
            }
        }
        nextEvent = Agenda.next((events || []).concat(CalendarEventsClient.events || []), now, 7);
    }
    Connections {
        target: CalendarEventsClient
        enabled: quickSettings.live
        function onEventsChanged() {
            quickSettings.refreshAgenda();
        }
    }

    // "Today", "Tomorrow", the weekday within the week, else the date.
    function dayWord(day) {
        const days = Math.round((new Date(day.getFullYear(), day.getMonth(), day.getDate()) - new Date(now.getFullYear(), now.getMonth(), now.getDate())) / 86400000);
        if (days === 0)
            return qsTr("Today");
        if (days === 1)
            return qsTr("Tomorrow");
        //: Qt date format pattern: keep the letters d and M. Day and month for a quick settings alarm or event over a week away, e.g. 26 Oct
        return days > 1 && days < 7 ? Qt.locale().dayName(day.getDay(), Locale.ShortFormat) : Qt.formatDate(day, qsTr("d MMM"));
    }
    function clockTime(date) {
        return Clock.format(date, SettingsManagerCpp.timeFormat);
    }
    readonly property var alarmCard: {
        const at = AlarmManagerCpp.nextAlarm || 0;
        if (at <= 0)
            return {
                label: qsTr("Alarm"),
                status: qsTr("None set")
            };
        const d = new Date(at);
        return {
            label: clockTime(d),
            //: Quick settings next alarm, e.g. "Alarm · Sat"
            status: qsTr("Alarm · %1").arg(dayWord(d))
        };
    }
    readonly property var eventCard: {
        if (!nextEvent)
            return {
                label: qsTr("Calendar"),
                status: qsTr("Nothing this week")
            };
        const e = nextEvent.event;
        const m = /^(\d{1,2}):(\d{2})$/.exec(e.time || "");
        const at = new Date(nextEvent.day);
        if (m)
            at.setHours(Number(m[1]), Number(m[2]));
        return {
            label: e.title || qsTr("Event"),
            //: Quick settings next event's day and time, e.g. "Today 10:30"
            status: e.allDay || !m ? qsTr("%1 · All day").arg(dayWord(nextEvent.day)) : qsTr("%1 %2").arg(dayWord(nextEvent.day)).arg(clockTime(at))
        };
    }
    // "9 h left", "40 min left", "full in 1 h", or nothing when unknown.
    readonly property string batteryTime: {
        if (!live)
            return batteryTime;
        const minutes = Power.estimatedBatteryTime;
        if (!(minutes > 0))
            return Power.isCharging ? qsTr("charging") : "";
        const span = minutes >= 60 ? qsTr("%1 h").arg(Math.floor(minutes / 60)) : qsTr("%1 min").arg(minutes);
        return Power.isCharging ? qsTr("full in %1").arg(span) : qsTr("%1 left").arg(span);
    }
    //: Quick settings battery, e.g. "64% · 9 h left"
    readonly property string batteryText: !live ? batteryText : batteryTime !== "" ? qsTr("%1% · %2").arg(Power.batteryLevel).arg(batteryTime) : qsTr("%1%").arg(Power.batteryLevel)

    // ── Shortcuts: one-shot actions and apps ──────────────────
    // Three, on the switches' three columns; the alarm card opens Clock.
    readonly property var shortcuts: [
        {
            id: "screenshot",
            icon: "camera-plus",
            label: qsTr("Screenshot")
        },
        {
            id: "app:camera",
            icon: "camera",
            label: qsTr("Camera")
        },
        {
            id: "app:notes",
            icon: "note-pencil",
            label: qsTr("Note")
        }
    ]

    // An action: a flat disc, as the shortcuts' and the transport's.
    component QSAction: MCircularIconButton {
        required property string a11y

        width: quickSettings.discSize
        height: width
        glyphSize: quickSettings.glyphSize
        variant: "secondary"
        a11yName: a11y
        hitMargin: Math.max(0, (Constants.touchTargetMinimum - width) / 2)
    }

    // A section that comes and goes: it grows from nothing, its gap with
    // it, and fades in, so what is below moves rather than jumps.
    component Reveal: Item {
        id: reveal

        property bool shown
        property real progress: shown ? 1 : 0
        default property alias body: holder.data

        Behavior on progress {
            enabled: MMotion.durationFor("entrance") > 0
            NumberAnimation {
                duration: MMotion.durationFor("entrance")
                easing.type: MMotion.easingFor("entrance")
            }
        }
        width: parent.width
        height: progress * (holder.height + quickSettings.sectionGap) - quickSettings.sectionGap
        visible: progress > 0
        opacity: progress
        clip: progress < 1

        Item {
            id: holder

            width: parent.width
            height: childrenRect.height
        }
    }

    // The shade's edge, Sailfish's glow line: lit along its foot.
    MGlowLine {
        anchors.bottom: parent.bottom
        width: parent.width
        z: 2
    }

    // Past roughly 1.4x display size the column is taller than the shade;
    // the Flickable scrolls only then, so at the default scale an upward
    // drag on the shade still closes it.
    Flickable {
        id: shadeScroll

        objectName: "shadeScroll"

        anchors.fill: parent
        // The shade grows over its content as it opens.
        clip: true
        contentHeight: content.y + content.height + quickSettings.sectionGap
        boundsBehavior: Flickable.StopAtBounds
        flickDeceleration: MMotion.flickDecelerationFast
        maximumFlickVelocity: MMotion.flickVelocity

        // Gated on the open height, not the animating one, so it does not
        // flip while the shade opens.
        readonly property bool overflows: quickSettings.maxHeight > 0 && contentHeight > quickSettings.maxHeight
        interactive: overflows && !MMotion.instant

        MEinkScroll {
            flickable: shadeScroll
            onBeyond: step => {
                if (step > 0)
                    UIStore.closeQuickSettings();
            }
        }

        // The shade is hidden, not destroyed: reopen at the top.
        onVisibleChanged: if (!visible) {
            contentY = 0;
            tilePager.positionViewAtBeginning();
        }

        // A tap off the controls dismisses. An item beneath them, not a
        // handler over them: a control that takes the press keeps the tap.
        MouseArea {
            objectName: "dismissTap"
            width: shadeScroll.width
            height: Math.max(shadeScroll.height, shadeScroll.contentHeight)
            onClicked: quickSettings.closed()
        }

        Column {
            id: content

            x: Silica.Theme.horizontalPageMargin
            y: quickSettings.sectionGap
            width: shadeScroll.width - Silica.Theme.horizontalPageMargin * 2
            spacing: quickSettings.sectionGap

            // Flattened only while it fades, so it fades as one piece; open,
            // a slider drag doesn't re-render an offscreen copy every frame.
            layer.enabled: opacity < 1

            // Gesture-coupled reveal: fade + a small settle-up as the shade
            // opens; both collapse to a no-op under reduceMotion.
            opacity: MMotion.reduceMotion ? 1 : Math.min(1, quickSettings.openProgress * 1.35)
            transform: Translate {
                y: MMotion.reduceMotion ? 0 : (1 - quickSettings.openProgress) * Silica.Theme.paddingLarge
            }

            // ── Date, Settings and Power ─────────────────────────
            // A row as tall as a disc: the date on the discs' centre line,
            // inset as the cards' content is.
            Item {
                x: Silica.Theme.paddingMedium
                width: parent.width - Silica.Theme.paddingMedium * 2
                height: quickSettings.discSize

                Silica.Label {
                    id: date

                    objectName: "dateLabel"
                    anchors.left: parent.left
                    anchors.right: headerButtons.left
                    anchors.rightMargin: Silica.Theme.paddingMedium
                    anchors.verticalCenter: parent.verticalCenter
                    // As the Hub and lock screen write it; re-read at midnight.
                    //: Qt date format pattern: keep the letters d, M, y; reorder or add separators only. Weekday, day and month for the quick settings date, e.g. Monday, 26 October
                    text: Qt.formatDate(SystemStatusStore.dateString ? new Date() : new Date(), qsTr("dddd, d MMMM"))
                    truncationMode: Silica.TruncationMode.Fade
                    color: Silica.Theme.highlightColor
                    font.pixelSize: quickSettings.labelSize

                    Silica.Label {
                        objectName: "batteryLine"
                        // Only while the battery card is not shown.
                        visible: !infoRow.visible
                        anchors.left: parent.left
                        anchors.leftMargin: parent.contentWidth + Silica.Theme.paddingSmall
                        anchors.baseline: parent.baseline
                        text: "· " + quickSettings.batteryText
                        color: Silica.Theme.secondaryColor
                        font.pixelSize: quickSettings.statusSize
                    }
                }
                // Their hit areas meet, at the touch minimum.
                Row {
                    id: headerButtons

                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Math.max(Silica.Theme.paddingMedium, Constants.touchTargetMinimum - quickSettings.discSize)

                    QSAction {
                        objectName: "settingsButton"
                        iconName: "gear"
                        a11y: qsTr("Settings")
                        onClicked: quickSettings.toggle("settings")
                    }
                    QSAction {
                        objectName: "powerButton"
                        visible: quickSettings.powerShown
                        iconName: "power"
                        a11y: qsTr("Power")
                        onClicked: quickSettings.doAction("power")
                    }
                }
            }

            // ── Wi-Fi, mobile data and Bluetooth ─────────────────
            Row {
                objectName: "cardRow"
                width: parent.width
                spacing: quickSettings.gridGap
                visible: quickSettings.cards.length > 0

                Repeater {
                    model: quickSettings.cards.map(c => c.id)
                    delegate: MQSCard {
                        required property string modelData
                        readonly property var t: quickSettings.tileById(modelData) || ({})
                        objectName: "card_" + modelData
                        width: (parent.width - (quickSettings.cards.length - 1) * quickSettings.gridGap) / quickSettings.cards.length
                        height: quickSettings.rowHeight
                        discSize: quickSettings.discSize
                        chevronColumn: quickSettings.chevronColumn
                        glyphSize: quickSettings.glyphSize
                        labelSize: quickSettings.labelSize
                        statusSize: quickSettings.statusSize
                        iconName: t.icon || ""
                        label: t.label || ""
                        status: t.status || ""
                        checkable: t.available !== false
                        on: t.on === true
                        busy: SystemControlStore.pendingSwitches.indexOf(modelData) >= 0
                        onToggled: quickSettings.toggle(modelData)
                        onOpened: quickSettings.openSettings(t.route)
                    }
                }
            }

            // ── Switches: pages swiped sideways, as on BB10 ──
            // Their padding reaches into the gaps around them, so their text
            // sits a section's gap from the cards and the sliders.
            Item {
                width: parent.width
                height: Math.max(0, tilePager.height - Silica.Theme.paddingMedium * 2)

                ListView {
                    id: tilePager

                    objectName: "tilePager"
                    y: -Silica.Theme.paddingMedium
                    width: parent.width
                    height: contentItem.childrenRect.height
                    orientation: ListView.Horizontal
                    snapMode: ListView.SnapOneItem
                    highlightRangeMode: ListView.StrictlyEnforceRange
                    boundsBehavior: Flickable.StopAtBounds
                    // Every page stays built: few, and switches off-screen keep their state.
                    cacheBuffer: Math.max(1, width) * quickSettings.tilePages.length
                    // The neighbouring pages would show in the page margins.
                    clip: true
                    // The page count, not the pages: live statuses rebuild the
                    // tiles every few seconds, and a new model would reset the page.
                    model: quickSettings.tilePages.length

                    delegate: Grid {
                        id: page

                        required property int index
                        width: tilePager.width
                        columns: quickSettings.tileColumns
                        columnSpacing: quickSettings.gridGap

                        Repeater {
                            model: quickSettings.tilePages[page.index] || []
                            delegate: MQSTile {
                                required property var modelData
                                // Its live state, rebound in place as it changes.
                                readonly property var t: quickSettings.tileById(modelData) || ({})
                                width: quickSettings.tileWidth
                                height: quickSettings.rowHeight
                                discSize: quickSettings.discSize
                                glyphSize: quickSettings.glyphSize
                                labelSize: quickSettings.labelSize
                                statusSize: quickSettings.statusSize
                                iconName: t.icon || ""
                                label: t.label || ""
                                status: t.status !== undefined ? t.status : t.id === "hotspot" && t.on ? SystemControlStore.hotspotSsid : quickSettings.onOff(t.on)
                                hasPage: t.route !== undefined
                                on: t.on === true
                                available: t.available !== false
                                busy: SystemControlStore.pendingSwitches.indexOf(modelData) >= 0
                                onToggled: quickSettings.toggle(modelData)
                                onHeld: quickSettings.hold(modelData)
                                onOpened: quickSettings.openSettings(t.route)
                            }
                        }
                    }
                }
            }

            // Which page: a dot for each, the current one lit; a tap goes there.
            Row {
                objectName: "tilePageDots"
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Silica.Theme.paddingMedium
                visible: quickSettings.tilePages.length > 1

                Repeater {
                    model: quickSettings.tilePages.length
                    delegate: MouseArea {
                        id: dot

                        required property int index
                        width: Silica.Theme.paddingLarge
                        height: width
                        onClicked: tilePager.currentIndex = index

                        Rectangle {
                            anchors.centerIn: parent
                            width: Math.round(Silica.Theme.paddingSmall * 1.2)
                            height: width
                            radius: width / 2
                            color: dot.index === tilePager.currentIndex ? Silica.Theme.highlightColor : Silica.Theme.rgba(Silica.Theme.primaryColor, 0.3)
                        }
                    }
                }
            }

            Column {
                width: parent.width
                visible: quickSettings.hotspotDetailsShown && !SessionStore.isLocked

                Silica.DetailItem {
                    leftMargin: 0
                    rightMargin: 0
                    label: qsTr("Hotspot network")
                    value: SystemControlStore.hotspotSsid
                }
                Silica.DetailItem {
                    leftMargin: 0
                    rightMargin: 0
                    label: qsTr("Password")
                    value: SystemControlStore.hotspotPassword
                }
            }

            // ── Brightness and volume ────────────────────────────
            Column {
                width: parent.width
                spacing: Silica.Theme.paddingMedium

                MQSSlider {
                    objectName: "brightnessSlider"
                    height: quickSettings.rowHeight
                    glyphSize: quickSettings.glyphSize
                    glyphCentre: Silica.Theme.paddingMedium + quickSettings.discSize / 2
                    trackStart: Silica.Theme.paddingMedium * 2 + quickSettings.discSize
                    valueSize: quickSettings.labelSize
                    width: parent.width
                    iconName: "sun"
                    a11yName: qsTr("Brightness")
                    // Automatic brightness: the slider's own switch.
                    checkable: quickSettings.autoBrightnessShown
                    on: SystemControlStore.isAutoBrightnessOn
                    switchName: qsTr("Auto brightness")
                    discSize: quickSettings.discSize
                    value: SystemControlStore.brightness
                    onMoved: v => SystemControlStore.setBrightnessFromUser(v)
                    onToggled: quickSettings.toggle("autobrightness")
                    onOpened: quickSettings.openSettings("display")
                }
                MQSSlider {
                    objectName: "warmthSlider"
                    height: quickSettings.rowHeight
                    glyphSize: quickSettings.glyphSize
                    glyphCentre: Silica.Theme.paddingMedium + quickSettings.discSize / 2
                    trackStart: Silica.Theme.paddingMedium * 2 + quickSettings.discSize
                    valueSize: quickSettings.labelSize
                    visible: SystemControlStore.hasWarmLight && SystemControlStore.isNightLightOn
                    width: parent.width
                    iconName: "moon"
                    a11yName: qsTr("Warmth")
                    value: SystemControlStore.nightLightWarmth
                    onMoved: v => SystemControlStore.setNightLightWarmth(v)
                }
                MQSSlider {
                    objectName: "volumeSlider"
                    height: quickSettings.rowHeight
                    glyphSize: quickSettings.glyphSize
                    glyphCentre: Silica.Theme.paddingMedium + quickSettings.discSize / 2
                    trackStart: Silica.Theme.paddingMedium * 2 + quickSettings.discSize
                    valueSize: quickSettings.labelSize
                    width: parent.width
                    iconName: "speaker-high"
                    a11yName: qsTr("Volume")
                    value: SystemControlStore.volume
                    onMoved: v => SystemControlStore.setVolume(v)
                }
            }

            // On a card, as the rows above and below it.
            Reveal {
                shown: quickSettings.mediaShown

                MQSNowPlaying {
                    objectName: "nowPlaying"
                    width: parent.width
                    height: implicitHeight
                    rich: quickSettings.roomy
                    discSize: quickSettings.discSize
                    glyphSize: quickSettings.glyphSize
                    labelSize: quickSettings.labelSize
                    sublabelSize: quickSettings.statusSize
                    rowHeight: quickSettings.rowHeight

                    // A radio stream may have no title; its station is the artist.
                    label: !quickSettings.live ? label : MPRIS2Controller.trackTitle || MPRIS2Controller.trackArtist || MPRIS2Controller.playerName
                    sublabel: !quickSettings.live ? sublabel : MPRIS2Controller.trackTitle ? [MPRIS2Controller.trackArtist, MPRIS2Controller.trackAlbum].filter(Boolean).join(" · ") : MPRIS2Controller.trackArtist ? MPRIS2Controller.playerName : ""
                    source: MPRIS2Controller.playerName
                    sourceId: MPRIS2Controller.desktopEntry
                    artworkSource: quickSettings.live ? MPRIS2Controller.albumArtUrl : artworkSource
                    playing: MPRIS2Controller.isPlaying
                    canGoPrevious: MPRIS2Controller.canGoPrevious
                    canGoNext: MPRIS2Controller.canGoNext
                    canSeek: MPRIS2Controller.canSeek === true
                    // MPRIS counts in microseconds.
                    position: quickSettings.live ? MPRIS2Controller.position / 1e6 : position
                    length: quickSettings.live ? MPRIS2Controller.trackLength / 1e6 : length
                    onActivated: {
                        quickSettings.closed();
                        quickSettings.launchApp({
                            "id": MPRIS2Controller.desktopEntry || "music"
                        });
                    }
                    onPreviousClicked: quickSettings.control(() => MPRIS2Controller.previous())
                    onPlayPauseClicked: quickSettings.control(() => MPRIS2Controller.playPause())
                    onNextClicked: quickSettings.control(() => MPRIS2Controller.next())
                    onSeekRequested: seconds => quickSettings.control(() => MPRIS2Controller.setPosition(Math.round(seconds * 1e6)))
                }
            }

            // ── Next alarm, next event, battery ──────────────────
            // A short shade shows them in now playing's place.
            Reveal {
                shown: infoRow.wanted

                Row {
                    id: infoRow

                    readonly property bool wanted: quickSettings.roomy || !quickSettings.mediaShown

                    objectName: "infoRow"
                    width: parent.width
                    spacing: quickSettings.gridGap

                    MQSCard {
                        objectName: "alarmCard"
                        width: (parent.width - 2 * parent.spacing) / 3
                        height: quickSettings.rowHeight
                        discSize: quickSettings.discSize
                        chevronColumn: quickSettings.chevronColumn
                        glyphSize: quickSettings.glyphSize
                        labelSize: quickSettings.labelSize
                        statusSize: quickSettings.statusSize
                        iconName: "alarm"
                        label: quickSettings.alarmCard.label
                        status: quickSettings.alarmCard.status
                        onOpened: quickSettings.doAction("app:clock")
                    }
                    MQSCard {
                        objectName: "eventCard"
                        width: (parent.width - 2 * parent.spacing) / 3
                        height: quickSettings.rowHeight
                        discSize: quickSettings.discSize
                        chevronColumn: quickSettings.chevronColumn
                        glyphSize: quickSettings.glyphSize
                        labelSize: quickSettings.labelSize
                        statusSize: quickSettings.statusSize
                        iconName: "calendar-blank"
                        label: quickSettings.eventCard.label
                        status: quickSettings.eventCard.status
                        onOpened: quickSettings.doAction("app:calendar")
                    }
                    // The battery saver's switch, as the Wi-Fi card is Wi-Fi's:
                    // its disc switches it; the rest opens Battery.
                    MQSCard {
                        objectName: "batteryCard"
                        width: (parent.width - 2 * parent.spacing) / 3
                        height: quickSettings.rowHeight
                        discSize: quickSettings.discSize
                        chevronColumn: quickSettings.chevronColumn
                        glyphSize: quickSettings.glyphSize
                        labelSize: quickSettings.labelSize
                        statusSize: quickSettings.statusSize
                        iconName: "leaf"
                        label: quickSettings.batteryText
                        status: SystemControlStore.isLowPowerMode ? qsTr("Saver on") : qsTr("Saver off")
                        checkable: true
                        on: SystemControlStore.isLowPowerMode
                        onToggled: quickSettings.toggle("lowpower")
                        onOpened: quickSettings.openSettings("battery")
                    }
                }
            }

            // ── Shortcuts: one-shot actions on the switches' columns ──
            Grid {
                objectName: "shortcutsRow"
                width: parent.width
                // Under the info row's three cards, on their columns.
                columns: 3
                columnSpacing: quickSettings.gridGap

                Repeater {
                    model: quickSettings.shortcuts
                    delegate: MQSTile {
                        required property var modelData
                        width: quickSettings.cardWidth
                        height: quickSettings.rowHeight
                        discSize: quickSettings.discSize
                        glyphSize: quickSettings.glyphSize
                        labelSize: quickSettings.labelSize
                        statusSize: quickSettings.statusSize
                        checkable: false
                        iconName: modelData.icon
                        label: modelData.label
                        onToggled: {
                            MHaptics.light();
                            quickSettings.doAction(modelData.id);
                        }
                    }
                }
            }
        }
    }

    // A paused player in the background is frozen and can't answer: wake it first.
    function control(command) {
        if (MPRIS2Controller.desktopEntry)
            Tasks.wakeApp(MPRIS2Controller.desktopEntry);
        command();
    }

    // ── Behaviour hooks ─────────────────────────────────────
    function toggle(id) {
        switch (id) {
        case "wifi":
            SystemControlStore.toggleWifi();
            break;
        case "bluetooth":
            SystemControlStore.toggleBluetooth();
            break;
        case "cellular":
            SystemControlStore.toggleCellularData();
            break;
        case "airplane":
            SystemControlStore.toggleAirplaneMode();
            break;
        case "silent":
            SystemControlStore.toggleSilent();
            break;
        case "torch":
            SystemControlStore.toggleFlashlight();
            break;
        case "autobrightness":
            SystemControlStore.toggleAutoBrightness();
            break;
        case "rotation":
            SystemControlStore.toggleRotationLock();
            break;
        case "nightlight":
            SystemControlStore.toggleNightLight();
            break;
        case "location":
            SystemControlStore.toggleLocation();
            break;
        case "hotspot":
            SystemControlStore.toggleHotspot();
            break;
        case "lowpower":
            SystemControlStore.toggleLowPowerMode();
            break;
        case "vibration":
            SystemControlStore.toggleVibration();
            break;
        case "trackpad":
            SettingsManagerCpp.trackpadMode = SettingsManagerCpp.trackpadMode === "mouse" ? "gesture" : "mouse";
            break;
        case "refresh":
            // The clear waits for a still screen, so the shade is gone from it.
            quickSettings.closed();
            Display.fullRefresh();
            break;
        case "settings":
            quickSettings.closed();
            quickSettings.launchApp({
                "id": "settings",
                "name": "Settings"
            });
            break;
        }
    }

    // Holding a tile opens its page in Settings.
    function openSettings(route) {
        quickSettings.closed();
        quickSettings.launchApp({
            "id": "settings",
            "name": "Settings",
            "route": route
        });
    }

    function hold(id) {
        // The hotspot's details show its password: not over the lock screen.
        if (id !== "hotspot" || SessionStore.isLocked)
            return;
        MHaptics.light();
        SystemControlStore.ensureHotspotCredentials();
        hotspotDetailsShown = !hotspotDetailsShown;
    }

    function doAction(id) {
        if (id.startsWith("app:")) {
            quickSettings.closed();
            quickSettings.launchApp({
                "id": id.slice(4)
            });
            return;
        }
        switch (id) {
        case "screenshot":
            // Captured once the shade has closed, so it isn't in the picture.
            quickSettings.captureWhenClosed = true;
            quickSettings.closed();
            break;
        case "power":
            quickSettings.closed();
            quickSettings.powerRequested();
            break;
        }
    }
}
