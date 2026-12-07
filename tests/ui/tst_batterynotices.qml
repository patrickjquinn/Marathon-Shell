import QtQuick
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    name: "BatteryNotices"

    BatteryNotices {
        id: notices
    }

    function init() {
        SystemStatusStore.isPluggedIn = false;
        SystemStatusStore.batteryLevel = 50;
        notices.warning.warnedAt = 101;
        notices.warning.last = -1;
        NotificationService.sent = [];
        NotificationService.dismissed = [];
    }

    function drainTo(levels) {
        levels.forEach(l => SystemStatusStore.batteryLevel = l);
    }

    // The service drops a notification that shares its tag, so one replaces
    // the last.
    function test_eachBandCarriesTheOneTag() {
        drainTo([21, 20, 15, 10, 5]);
        compare(NotificationService.sent.map(n => n.title), ["Battery at 20%", "Battery at 10%", "Battery at 5%"]);
        const tags = NotificationService.sent.map(n => n.options.tag);
        compare(tags, ["low-battery", "low-battery", "low-battery"]);
    }

    function test_aChargerClearsIt() {
        drainTo([20]);
        SystemStatusStore.isPluggedIn = true;
        compare(NotificationService.dismissed, ["system:low-battery"]);
    }

    function test_unpluggingLeavesItAlone() {
        SystemStatusStore.isPluggedIn = true;
        NotificationService.dismissed = [];
        SystemStatusStore.isPluggedIn = false;
        compare(NotificationService.dismissed, []);
    }

    Component {
        id: fresh

        BatteryNotices {}
    }

    // A shell restarted on the charger drops the one left from before.
    function test_startingOnTheChargerClearsIt() {
        SystemStatusStore.isPluggedIn = true;
        NotificationService.dismissed = [];
        createTemporaryObject(fresh, this);
        compare(NotificationService.dismissed, ["system:low-battery"]);
    }
}
