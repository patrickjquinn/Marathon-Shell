pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica
import "../core/Weather.js" as Weather

// Nightshade: on the charger within its hours, the idle timer leaves a dim
// bedside clock up instead of turning the screen off. Static but for one
// redraw a minute, when the clock turns and the face drifts against burn-in.
// On e-paper the same face, ink on paper, is the sleep screen the panel
// keeps with the display off (Display.sleepScreen); it is not redrawn, so its
// clock is the time the screen went off.
Item {
    id: root

    readonly property bool asleep: Display.sleepScreen === true
    readonly property bool active: Display.nightshade || asleep
    // Minutes since the epoch: each one a step of the drift.
    property int step: 0
    readonly property var items: SettingsManagerCpp.nightshadeItems || []
    readonly property color tint: asleep ? MColors.sleepScreenInk : MColors.nightshadeTints[SettingsManagerCpp.nightshadeTint] || MColors.nightshadeTints.red
    readonly property real drift: Math.round(Silica.Theme.paddingLarge * 2)
    readonly property var path: [[0, 0], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]]
    readonly property point offset: asleep ? Qt.point(0, 0) : Qt.point(path[step % path.length][0] * drift, path[step % path.length][1] * drift)

    function due() {
        const now = new Date();
        return SettingsManagerCpp.nightshadeDue(Power.isPluggedIn, Power.hasActiveCalls, now.getHours() * 60 + now.getMinutes());
    }

    // The idle timers' blank: Nightshade when due, else the screen goes off.
    // The lock screen goes up first: a wake lights the panel on the last
    // frame drawn, before the shell draws again.
    function idle(reason) {
        SessionStore.showLock();
        if (!due()) {
            Display.turnScreenOff(reason);
            return;
        }
        Logger.info("Nightshade", "Shown in place of " + reason);
        step = Math.floor(Date.now() / 60000);
        Display.nightshade = true;
    }

    // Back to the lock screen; with a reason, the screen goes off as well.
    function leave(reason) {
        if (!active)
            return;
        if (reason)
            Display.turnScreenOff(reason);
        Display.nightshade = false;
    }

    function tick() {
        step = Math.floor(Date.now() / 60000);
        if (!due())
            leave("Nightshade's hours are over");
    }

    visible: active

    Connections {
        function onIsPluggedInChanged() {
            if (!Power.isPluggedIn)
                root.leave("Nightshade unplugged");
        }
        function onHasActiveCallsChanged() {
            if (Power.hasActiveCalls)
                root.leave("");
        }

        enabled: Display.nightshade
        target: Power
    }

    Connections {
        function onHasActiveAlarmChanged() {
            if (AlarmManagerCpp.hasActiveAlarm)
                root.leave("");
        }

        enabled: Display.nightshade
        target: AlarmManagerCpp
    }

    Connections {
        function onCurrentTimeChanged() {
            root.tick();
        }

        enabled: Display.nightshade
        target: SystemStatusStore
    }

    // Off by any other way, the panel comes back as the lock screen.
    Connections {
        function onScreenOnChanged() {
            if (!Display.screenOn)
                Display.nightshade = false;
        }

        target: Display
    }

    Loader {
        anchors.fill: parent
        active: root.active
        sourceComponent: face
    }

    Component {
        id: face

        Rectangle {
            objectName: "nightshadeBackground"
            color: root.asleep ? MColors.sleepScreenPaper : MColors.nightshadeBackground

            MouseArea {
                function show() {
                    if (root.asleep)
                        Display.turnScreenOn("tap on the sleep screen");
                    else
                        root.leave("");
                }

                anchors.fill: parent
                Accessible.role: Accessible.Button
                //: Tapping the bedside clock brings back the lock screen
                Accessible.name: qsTr("Show the lock screen")
                Accessible.onPressAction: show()
                onClicked: show()
            }

            Column {
                id: content

                objectName: "nightshadeFace"
                x: Math.round((parent.width - width) / 2 + root.offset.x)
                y: Math.round((parent.height - height) / 2 + root.offset.y)
                spacing: Silica.Theme.paddingMedium

                Behavior on x {
                    enabled: !MMotion.reduceMotion
                    NumberAnimation {
                        duration: MMotion.durationFor("panel")
                        easing.type: MMotion.easingFor("panel")
                    }
                }
                Behavior on y {
                    enabled: !MMotion.reduceMotion
                    NumberAnimation {
                        duration: MMotion.durationFor("panel")
                        easing.type: MMotion.easingFor("panel")
                    }
                }

                Silica.Label {
                    objectName: "nightshadeClock"
                    anchors.horizontalCenter: parent.horizontalCenter
                    visible: root.items.indexOf("clock") >= 0
                    text: SystemStatusStore.timeString
                    color: root.tint
                    font.pixelSize: Math.round(Silica.Theme.fontSizeHuge * 1.9)
                    font.weight: root.asleep ? Font.Normal : Font.ExtraLight
                    font.features: ({
                            "tnum": 1
                        })
                }

                Silica.Label {
                    objectName: "nightshadeDate"
                    anchors.horizontalCenter: parent.horizontalCenter
                    visible: root.asleep
                    text: SystemStatusStore.dateString
                    color: root.tint
                    font.pixelSize: Silica.Theme.fontSizeMedium
                }

                Row {
                    anchors.horizontalCenter: parent.horizontalCenter
                    spacing: Silica.Theme.paddingLarge
                    opacity: root.asleep ? 1 : 0.7

                    Row {
                        objectName: "nightshadeBattery"
                        visible: root.items.indexOf("battery") >= 0
                        spacing: Silica.Theme.paddingSmall

                        GlyphIcon {
                            anchors.verticalCenter: parent.verticalCenter
                            name: Power.isCharging ? "battery-charging" : "battery-full"
                            size: Silica.Theme.iconSizeSmall
                            color: root.tint
                        }
                        Silica.Label {
                            anchors.verticalCenter: parent.verticalCenter
                            //: Battery charge on the bedside clock, e.g. 82%
                            text: qsTr("%1%").arg(Power.batteryLevel)
                            color: root.tint
                            font.pixelSize: Silica.Theme.fontSizeMedium
                        }
                    }

                    Row {
                        id: weather

                        readonly property var current: WeatherClient.forecast.current || null

                        objectName: "nightshadeWeather"
                        visible: root.items.indexOf("weather") >= 0 && current !== null
                        spacing: Silica.Theme.paddingSmall

                        GlyphIcon {
                            anchors.verticalCenter: parent.verticalCenter
                            name: weather.current ? Weather.glyph(weather.current.symbol, ((WeatherClient.forecast.hourly || [])[0] || {}).is_day) : ""
                            size: Silica.Theme.iconSizeSmall
                            color: root.tint
                        }
                        Silica.Label {
                            anchors.verticalCenter: parent.verticalCenter
                            text: weather.current ? Weather.temperature(weather.current.temperature, SettingsManagerCpp.fahrenheit) : ""
                            color: root.tint
                            font.pixelSize: Silica.Theme.fontSizeMedium
                        }
                    }

                    // A count only: what they say stays behind the lock.
                    Row {
                        objectName: "nightshadeNotifications"
                        visible: root.items.indexOf("notifications") >= 0 && NotificationService.unreadCount > 0 && SettingsManagerCpp.showNotificationsOnLockScreen
                        spacing: Silica.Theme.paddingSmall

                        GlyphIcon {
                            anchors.verticalCenter: parent.verticalCenter
                            name: "bell"
                            size: Silica.Theme.iconSizeSmall
                            color: root.tint
                        }
                        Silica.Label {
                            anchors.verticalCenter: parent.verticalCenter
                            text: NotificationService.unreadCount
                            color: root.tint
                            font.pixelSize: Silica.Theme.fontSizeMedium
                        }
                    }
                }
            }
        }
    }
}
