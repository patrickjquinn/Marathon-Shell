import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import ".."

TestCase {
    id: testCase

    name: "DeveloperTools"
    when: windowShown
    visible: true
    width: 540
    height: 1140

    Component {
        id: appComponent

        SettingsApp {
            width: 540
            height: 1140
        }
    }

    function init() {
        Updates.reset();
        Power.reset();
        SettingsController.reset();
    }

    function child(parent, name) {
        let item = null;
        tryVerify(() => (item = findChild(parent, name)) !== null, 3000, name);
        return item;
    }

    function tool(item) {
        const app = createTemporaryObject(appComponent, testCase);
        tryVerify(() => app.pageStack.currentPage !== null);
        verify(app.openPage("developer", PageStackAction.Immediate));
        const developer = app.pageStack.currentPage;
        tryCompare(developer, "status", PageStatus.Active);
        child(developer, item).clicked(null);
        tryVerify(() => app.pageStack.currentPage !== developer && app.pageStack.currentPage.status === PageStatus.Active, 3000);
        return app.pageStack.currentPage;
    }

    function test_eachToolOpens_data() {
        return [
            {
                "tag": "performance",
                "item": "performanceItem",
                "page": "developerPerformancePage"
            },
            {
                "tag": "input",
                "item": "inputItem",
                "page": "developerInputPage"
            },
            {
                "tag": "log",
                "item": "logItem",
                "page": "developerLogPage"
            },
            {
                "tag": "runtime",
                "item": "runtimeItem",
                "page": "developerRuntimePage"
            }
        ];
    }

    function test_eachToolOpens(data) {
        compare(tool(data.item).objectName, data.page);
    }

    function test_performanceSamplesOnlyInFront() {
        const page = tool("performanceItem");
        tryVerify(() => SettingsController.samples > 0);
        compare(child(page, "cpuLoad").value, "Unavailable");
        SettingsController.performanceSampled({
            "ticks": 1000,
            "idle": 800,
            "totalKiB": 4096 * 1024,
            "usedKiB": 1024 * 1024
        });
        compare(child(page, "cpuLoad").value, "Measuring…");
        SettingsController.performanceSampled({
            "ticks": 1100,
            "idle": 825,
            "totalKiB": 4096 * 1024,
            "usedKiB": 1024 * 1024
        });
        compare(child(page, "cpuLoad").value, "75%");
        compare(child(page, "gpuLoad").value, "Unavailable");
        verify(child(page, "memoryLoad").visible);
        compare(child(page, "memoryLoad").label, "Memory · 1.0 of 4.0 GiB");
        child(page, "pauseSampling").clicked(null);
        verify(!page.measuring);
        const before = SettingsController.samples;
        SettingsController.performanceSampled({
            "ticks": 1200,
            "idle": 925
        });
        compare(child(page, "cpuLoad").value, "75%");
        wait(1100);
        compare(SettingsController.samples, before);
    }

    function test_framesBecomeRateAndInterval() {
        const page = tool("performanceItem");
        page.frames = {
            "start": 0,
            "count": 0,
            "first": 0,
            "last": 0
        };
        for (let t = 0; t < 1000; t += 20)
            page.frameSwapped(t);
        page.refresh(1000);
        compare(Math.round(page.fps), 50);
        compare(page.intervalMs, 20);
    }

    function test_theLogRecordsChangesNewestFirst() {
        const page = tool("logItem");
        tryCompare(page, "eventCount", 1);
        Power.isPluggedIn = !Power.isPluggedIn;
        Updates.state = "rolledBack";
        tryCompare(page, "eventCount", 3);
        compare(findChild(page, "clearEvents").enabled, true);
        child(page, "recordEvents").clicked(null);
        Power.isPluggedIn = !Power.isPluggedIn;
        compare(page.eventCount, 3);
        findChild(page, "clearEvents").clicked(null);
        compare(page.eventCount, 0);
    }

    function test_runtimeShowsTheRollback() {
        Updates.state = "rolledBack";
        Updates.rolledBackVersion = "26121101";
        Updates.lastError = "boot";
        const page = tool("runtimeItem");
        compare(child(page, "osVersion").value, "26101701");
        compare(child(page, "updateState").value, "rolledBack");
        compare(child(page, "rolledBack").value, "26121101");
        compare(child(page, "lastError").value, "boot");
    }

    function test_theInputPadCountsArrows() {
        const page = tool("inputItem");
        const pad = child(page, "inputTestPad");
        pad.forceActiveFocus();
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Down);
        keyClick(Qt.Key_Up);
        keyClick(Qt.Key_Left);
        compare(page.forwardSteps, 2);
        compare(page.reverseSteps, 1);
        compare(page.lastKey, "Left");
        child(page, "resetInput").clicked(null);
        compare(page.forwardSteps, 0);
    }
}
