import MarathonOS.Shell 1.0
import QtQuick
import "../core/BatteryWarning.js" as BatteryWarning

// One low-battery notification at a time: each band replaces the one before,
// and a charger clears it.
Item {
    id: root

    readonly property var warning: ({
            "warnedAt": 101,
            "last": -1
        })

    function clearOnCharger() {
        if (SystemStatusStore.isPluggedIn)
            NotificationService.dismissTagged("system", BatteryWarning.tag);
    }

    Component.onCompleted: clearOnCharger()

    Connections {
        function onBatteryLevelChanged() {
            const level = SystemStatusStore.batteryLevel;
            const threshold = BatteryWarning.check(root.warning, level, SystemStatusStore.isPluggedIn);
            if (threshold === 0)
                return;
            NotificationService.sendNotification("system", qsTr("Battery at %1%").arg(level), SystemControlStore.isLowPowerMode ? qsTr("Plug in your phone soon.") : qsTr("Turn on Battery Saver in Quick Settings to make it last longer, or plug in."), {
                "category": "system",
                "priority": threshold <= 10 ? "high" : "normal",
                "icon": "battery-low",
                "tag": BatteryWarning.tag
            });
        }
        function onIsPluggedInChanged() {
            root.clearOnCharger();
        }

        target: SystemStatusStore
    }
}
