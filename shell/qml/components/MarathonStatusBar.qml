pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica

// The status area: battery left, clock (or lock glyph) centre, modes and
// radios right. No background; small regular-weight text.
// Around a centre camera cutout, on black, which hides the notch: the clock
// and the modes left of it, the radios and the battery right; each side
// drops what does not fit beside the notch.
Item {
    id: statusBar

    readonly property bool aroundCutout: Constants.displayCutout.width > 0 && Constants.displayCutout.x < width / 2 && Constants.displayCutout.x + Constants.displayCutout.width > width / 2
    readonly property real cutoutGap: Silica.Theme.paddingMedium
    // How far a surface drawn under it (the shade) covers it, 0..1: the
    // cutout's band gives way to it, so the bar sits on the shade.
    property real underlay: 0
    readonly property int iconSize: Silica.Theme.iconSizeExtraSmall

    // The modes in force, in the order shown.
    readonly property var modes: {
        const shown = [];
        // A hardware keyboard's tapped Shift or Alt, for the next key or locked.
        if (KeyboardModifiers.shift !== KeyboardModifiers.Off)
            shown.push({
                "glyph": KeyboardModifiers.shift === KeyboardModifiers.Locked ? "arrow-fat-line-up" : "arrow-fat-up",
                "locked": KeyboardModifiers.shift === KeyboardModifiers.Locked,
                "label": KeyboardModifiers.shift === KeyboardModifiers.Locked ? qsTr("Shift locked") : qsTr("Shift on for the next key")
            });
        if (KeyboardModifiers.alt !== KeyboardModifiers.Off)
            shown.push({
                "glyph": "option",
                "locked": KeyboardModifiers.alt === KeyboardModifiers.Locked,
                "label": KeyboardModifiers.alt === KeyboardModifiers.Locked ? qsTr("Alt locked") : qsTr("Alt on for the next key")
            });
        if (AudioManagerCpp.output !== "")
            shown.push({
                "glyph": "headphones",
                "label": AudioManagerCpp.output === "bluetooth" ? qsTr("Bluetooth headphones connected") : qsTr("Headphones connected")
            });
        if (SystemStatusStore.isAirplaneMode)
            shown.push({
                "glyph": "plane",
                "label": qsTr("Airplane mode")
            });
        if (SystemStatusStore.isDndMode)
            shown.push({
                "glyph": "moon",
                "label": qsTr("Do not disturb")
            });
        if (SystemStatusStore.isSilent)
            shown.push({
                "glyph": "bell-slash",
                "label": qsTr("Silent")
            });
        // The privacy switch is cutting the microphones, cameras or location.
        if (Privacy.blocked.length > 0)
            shown.push({
                "glyph": "shield-check",
                "label": qsTr("Privacy switch on")
            });
        if (SystemStatusStore.isBluetoothOn)
            shown.push({
                "glyph": SystemStatusStore.isBluetoothConnected ? "bluetooth-connected" : "bluetooth",
                "label": SystemStatusStore.isBluetoothConnected ? qsTr("Bluetooth connected") : qsTr("Bluetooth on")
            });
        return shown;
    }
    // Left of the notch, as many as fit between the clock and the notch.
    readonly property var shownModes: {
        if (!aroundCutout)
            return modes;
        const room = Constants.displayCutout.x - cutoutGap - modeIconGroup.x;
        return modes.slice(0, Math.max(0, Math.floor((room + modeIconGroup.spacing) / (iconSize + modeIconGroup.spacing))));
    }
    // Right of the notch the radios give way, the wired link first, then the
    // data type: signal and Wi-Fi stay.
    readonly property real radioRoom: aroundCutout ? leftIconGroup.x - rightIconGroup.anchors.rightMargin - Constants.displayCutout.x - Constants.displayCutout.width - cutoutGap : Infinity
    readonly property bool radioSignal: Modem.modemAvailable
    readonly property bool radioWifi: Network.wifiAvailable && SystemStatusStore.isWifiOn
    readonly property bool radioData: radioSignal && SystemStatusStore.dataType !== "" && SystemStatusStore.dataType !== "Unknown"
    readonly property bool radioCable: SystemStatusStore.ethernetConnected
    function radiosWidth(data, cable) {
        const widths = [];
        if (radioSignal)
            widths.push(iconSize);
        if (data)
            widths.push(dataTypeMetrics.advanceWidth);
        if (cable)
            widths.push(iconSize);
        if (radioWifi)
            widths.push(iconSize);
        return widths.reduce((sum, w) => sum + w, 0) + Math.max(0, widths.length - 1) * rightIconGroup.spacing;
    }
    readonly property bool showCable: radioCable && radiosWidth(radioData, true) <= radioRoom
    readonly property bool showDataType: radioData && radiosWidth(true, showCable) <= radioRoom

    height: Constants.statusBarHeight

    states: State {
        when: statusBar.aroundCutout

        AnchorChanges {
            target: centerContent
            anchors.horizontalCenter: undefined
            anchors.left: statusBar.left
        }
        AnchorChanges {
            target: activityChipLoader
            anchors.horizontalCenter: undefined
            anchors.left: statusBar.left
        }
        AnchorChanges {
            target: leftIconGroup
            anchors.left: undefined
            anchors.right: statusBar.right
        }
        AnchorChanges {
            target: rightIconGroup
            anchors.right: leftIconGroup.left
        }
        AnchorChanges {
            target: modeIconGroup
            anchors.right: undefined
        }
        PropertyChanges {
            centerContent.anchors.leftMargin: Silica.Theme.horizontalPageMargin
            activityChipLoader.anchors.leftMargin: Silica.Theme.horizontalPageMargin
            leftIconGroup.anchors.rightMargin: Silica.Theme.horizontalPageMargin
            rightIconGroup.anchors.rightMargin: Silica.Theme.paddingMedium
            // After the clock, its privacy dot or the activity chip in its place.
            modeIconGroup.x: Math.max(centerContent.visible ? centerContent.x + centerContent.width : 0, privacyDot.visible ? privacyDot.x + privacyDot.width : 0, activityChipLoader.active ? activityChipLoader.x + activityChipLoader.width : 0) + Silica.Theme.paddingMedium
        }
    }

    // Ongoing-activity chip; replaces the clock while non-null.
    property Component activityChip: null

    // Strength is carried by the glyph, never by opacity: dimmed icons fall
    // below 3:1 on the bar and the steps can't be told apart.
    function signalIcon(strength) {
        return strength === 0 ? "cell-signal-none" : strength <= 25 ? "cell-signal-low" : strength <= 50 ? "cell-signal-medium" : strength <= 75 ? "cell-signal-high" : "cell-signal-full";
    }

    // Connected with no way through (no internet, or a portal to sign in to): wifi-x.
    function wifiIcon(enabled, strength, connected, connectivity) {
        if (!enabled || !connected)
            return "wifi-slash";
        if (connectivity === "portal" || connectivity === "limited" || connectivity === "none")
            return "wifi-x";
        return strength <= 33 ? "wifi-low" : strength <= 66 ? "wifi-medium" : "wifi-high";
    }

    // Each cluster's glyphs go dark over a light backdrop, light over a dark one.
    component Tone: BackdropProbe {
        property color glyph: light && Constants.displayCutout.width === 0 ? Silica.Theme.darkPrimaryColor : Silica.Theme.lightPrimaryColor

        height: parent.height
        fallbackLight: Silica.Theme.colorScheme === Silica.Theme.DarkOnLight

        Behavior on glyph {
            ColorAnimation {
                duration: MMotion.durationFor("hover")
                easing.type: MMotion.easingFor("hover")
            }
        }
    }

    Rectangle {
        objectName: "cutoutBand"
        anchors.fill: parent
        color: MColors.cutoutBand
        opacity: 1 - statusBar.underlay
        visible: Constants.displayCutout.width > 0 && opacity > 0
    }

    Tone {
        id: leftTone

        x: leftIconGroup.x
        width: leftIconGroup.width
    }

    Tone {
        id: centerTone

        x: centerContent.x
        width: centerContent.width
    }

    Tone {
        id: modeTone

        x: modeIconGroup.x
        width: modeIconGroup.width
    }

    Tone {
        id: rightTone

        x: rightIconGroup.x
        width: rightIconGroup.width
    }

    Row {
        id: leftIconGroup

        objectName: "statusBattery"
        anchors.left: parent.left
        anchors.leftMargin: Silica.Theme.horizontalPageMargin
        anchors.verticalCenter: parent.verticalCenter
        spacing: Silica.Theme.paddingSmall
        z: 1

        BatteryGlyph {
            objectName: "batteryGlyph"
            level: SystemStatusStore.batteryLevel
            charging: SystemStatusStore.isPluggedIn
            mode: Power.isPowerSaveMode ? "power-saver" : Power.powerProfile
            Accessible.ignored: false
            Accessible.name: {
                const level = SystemStatusStore.batteryLevel < 0 ? qsTr("Battery level unavailable") : qsTr("Battery %1%").arg(SystemStatusStore.batteryLevel);
                const states = [level];
                if (SystemStatusStore.isPluggedIn)
                    states.push(qsTr("charging"));
                if (mode === "power-saver")
                    states.push(qsTr("battery saver on"));
                else if (mode === "performance")
                    states.push(qsTr("performance mode on"));
                return states.join(", ");
            }
            color: leftTone.glyph
            size: statusBar.iconSize
            anchors.verticalCenter: parent.verticalCenter
        }

        Text {
            visible: SystemStatusStore.batteryLevel >= 0
            text: visible ? SystemStatusStore.batteryLevel + "%" : ""
            color: leftTone.glyph
            font.family: Silica.Theme.fontFamily
            font.pixelSize: Silica.Theme.fontSizeExtraSmall
            font.features: ({
                    "tnum": 1
                })
            renderType: Text.QtRendering
            anchors.verticalCenter: parent.verticalCenter
        }
    }

    Loader {
        id: activityChipLoader
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.verticalCenter: parent.verticalCenter
        active: statusBar.activityChip !== null
        sourceComponent: statusBar.activityChip
        z: 2

        opacity: active ? 1 : 0
        Behavior on opacity {
            NumberAnimation {
                duration: MMotion.ms(MMotion.quick)
                easing.type: Easing.OutCubic
            }
        }
    }

    // What is in use, a slice each, beside the clock: the microphone red, the
    // camera orange, location blue. From the kernel's own device opens
    // (Privacy) and the location service, so nothing uses them unseen.
    readonly property var privacyColors: {
        const colors = [];
        if (Privacy.microphone)
            colors.push("#ff3b30");
        if (Privacy.camera)
            colors.push("#ff9500");
        if (typeof LocationManager !== "undefined" && LocationManager && LocationManager.active)
            colors.push("#0a84ff");
        return colors;
    }

    function privacyDotContains(item, x, y) {
        if (!privacyDot.visible)
            return false;
        const p = privacyDot.mapFromItem(item, x, y);
        const slop = Silica.Theme.paddingLarge;
        return p.x >= -slop && p.y >= -slop && p.x <= privacyDot.width + slop && p.y <= privacyDot.height + slop;
    }

    Canvas {
        id: privacyDot

        objectName: "privacyDot"
        anchors.left: centerContent.right
        anchors.leftMargin: Silica.Theme.paddingSmall
        anchors.verticalCenter: centerContent.verticalCenter
        width: Math.round(Silica.Theme.fontSizeSmall * 0.55)
        height: width
        visible: statusBar.privacyColors.length > 0
        renderStrategy: Canvas.Cooperative
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Camera, microphone or location in use")
        onVisibleChanged: requestPaint()
        onPaint: {
            const ctx = getContext("2d");
            ctx.reset();
            const colors = statusBar.privacyColors, r = width / 2;
            const step = 2 * Math.PI / Math.max(1, colors.length);
            for (let i = 0; i < colors.length; ++i) {
                ctx.beginPath();
                ctx.moveTo(r, r);
                ctx.arc(r, r, r, -Math.PI / 2 + i * step, -Math.PI / 2 + (i + 1) * step);
                ctx.closePath();
                ctx.fillStyle = colors[i];
                ctx.fill();
            }
        }

        Connections {
            function onPrivacyColorsChanged() {
                privacyDot.requestPaint();
            }

            target: statusBar
        }
    }

    Item {
        id: centerContent

        objectName: "statusClock"
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.verticalCenter: parent.verticalCenter
        width: Math.max(clockText.implicitWidth, lockIcon.width)
        height: Math.max(clockText.implicitHeight, lockIcon.height)
        opacity: statusBar.activityChip !== null ? 0 : 1
        visible: opacity > 0.01
        Behavior on opacity {
            NumberAnimation {
                duration: MMotion.ms(MMotion.quick)
                easing.type: Easing.OutCubic
            }
        }

        Text {
            id: clockText

            anchors.centerIn: parent
            visible: opacity > 0.01
            opacity: SessionStore.isOnLockScreen ? 0 : 1
            text: SystemStatusStore.timeString
            color: centerTone.glyph
            font.family: Silica.Theme.fontFamily
            font.pixelSize: Silica.Theme.fontSizeSmall
            font.features: ({
                    "tnum": 1
                })
            renderType: Text.QtRendering

            Behavior on opacity {
                NumberAnimation {
                    duration: MMotion.ms(MMotion.quick)
                    easing.type: Easing.OutCubic
                }
            }
        }

        GlyphIcon {
            id: lockIcon

            anchors.centerIn: parent
            // Hard visibility gate: an opacity-only gate left a faint
            // glyph behind the clock on the L5 panel.
            visible: SessionStore.isOnLockScreen
            opacity: SessionStore.isOnLockScreen ? 1 : 0
            name: SessionStore.isLocked ? "lock" : "lock-open"
            size: Silica.Theme.iconSizeExtraSmall
            color: centerTone.glyph
            scale: SessionStore.isAnimatingLock ? 0.8 : 1
            rotation: {
                if (SessionStore.lockTransition === "locking")
                    return 15;
                if (SessionStore.lockTransition === "unlocking")
                    return -15;
                return 0;
            }

            Behavior on opacity {
                NumberAnimation {
                    duration: MMotion.ms(MMotion.quick)
                    easing.type: Easing.OutCubic
                }
            }
            Behavior on scale {
                NumberAnimation {
                    duration: MMotion.ms(MMotion.moderate)
                    easing.type: Easing.OutCubic
                }
            }
            Behavior on rotation {
                NumberAnimation {
                    duration: MMotion.ms(MMotion.moderate)
                    easing.type: Easing.OutCubic
                }
            }
        }
    }

    Row {
        id: modeIconGroup

        objectName: "statusModes"
        anchors.right: rightIconGroup.left
        anchors.rightMargin: rightIconGroup.width > 0 ? spacing : 0
        anchors.verticalCenter: parent.verticalCenter
        spacing: Silica.Theme.paddingSmall
        z: 1

        Repeater {
            model: statusBar.shownModes

            GlyphIcon {
                required property var modelData

                name: modelData.glyph
                Accessible.ignored: false
                Accessible.name: modelData.label
                color: modelData.locked ? Silica.Theme.highlightColor : modeTone.glyph
                size: statusBar.iconSize
                anchors.verticalCenter: parent.verticalCenter
            }
        }
    }

    TextMetrics {
        id: dataTypeMetrics

        font.family: Silica.Theme.fontFamily
        font.pixelSize: Silica.Theme.fontSizeTiny
        text: SystemStatusStore.dataType
    }

    Row {
        id: rightIconGroup

        objectName: "statusRadios"
        anchors.right: parent.right
        anchors.rightMargin: Silica.Theme.horizontalPageMargin
        anchors.verticalCenter: parent.verticalCenter
        spacing: Silica.Theme.paddingSmall
        z: 1

        GlyphIcon {
            name: statusBar.signalIcon(SystemStatusStore.cellularStrength)
            color: rightTone.glyph
            size: statusBar.iconSize
            anchors.verticalCenter: parent.verticalCenter
            visible: statusBar.radioSignal
        }

        Text {
            text: SystemStatusStore.dataType
            color: rightTone.glyph
            font: dataTypeMetrics.font
            anchors.verticalCenter: parent.verticalCenter
            visible: statusBar.showDataType
        }

        GlyphIcon {
            name: "cable"
            color: rightTone.glyph
            size: statusBar.iconSize
            anchors.verticalCenter: parent.verticalCenter
            visible: statusBar.showCable
        }

        GlyphIcon {
            name: statusBar.wifiIcon(SystemStatusStore.isWifiOn, SystemStatusStore.wifiStrength, Network.wifiConnected, Network.connectivity)
            color: rightTone.glyph
            size: statusBar.iconSize
            anchors.verticalCenter: parent.verticalCenter
            visible: statusBar.radioWifi
        }
    }
}
