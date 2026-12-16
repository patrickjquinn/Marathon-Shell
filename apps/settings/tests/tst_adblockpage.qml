import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import "../SettingsLogic.js" as Logic
import ".."

TestCase {
    id: testCase

    name: "AdBlockPage"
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
        Settings.reset();
        AdBlocking.reset();
    }

    function open() {
        const app = createTemporaryObject(appComponent, testCase);
        tryVerify(() => app.pageStack.currentPage !== null);
        verify(app.openPage("adblock", PageStackAction.Immediate));
        const page = app.pageStack.currentPage;
        tryCompare(page, "status", PageStatus.Active);
        return {
            app: app,
            page: page
        };
    }

    function child(parent, name) {
        let item = null;
        tryVerify(() => (item = findChild(parent, name)) !== null, 3000, name);
        return item;
    }

    function test_summaries() {
        compare(Logic.adBlockSummary("off", 0, false), qsTr("Off"));
        compare(Logic.adBlockSummary("standard", 178000, false), qsTr("Standard"));
        compare(Logic.adBlockSummary("strict", 0, true), qsTr("Downloading list"));
        verify(Logic.adBlockSummary("strict", 0, false).indexOf(qsTr("Strict")) === 0);
        compare(Logic.adBlockSummary("bogus", 5, false), qsTr("Off"));
        compare(Logic.adBlockProblem("", 0), "");
        verify(Logic.adBlockProblem("offline", 0).indexOf(qsTr("Nothing is blocked")) > 0);
        verify(Logic.adBlockProblem("failed", 10).indexOf(qsTr("still in use")) > 0);
    }

    function test_settingsSearchFindsIt() {
        compare(Logic.pageFile("adblock"), "AdBlockPage.qml");
        const entry = Logic.sections.reduce((all, section) => all.concat(section.entries), []).find(e => e.page === "adblock");
        verify(entry !== undefined);
        verify(entry.keywords.indexOf("adaway") >= 0);
    }

    function test_offShowsOnlyTheChoice() {
        const s = open();
        compare(child(s.page, "adBlockMode-off").checked, true);
        compare(child(s.page, "adBlockDomains").visible, false);
        compare(child(s.page, "allowSiteButton").visible, false);
        verify(AdBlocking.calls.some(c => c[0] === "refresh"));
    }

    function test_choosingAModeAsksTheService() {
        const s = open();
        child(s.page, "adBlockMode-standard").clicked(null);
        tryCompare(AdBlocking, "mode", "standard");
        compare(child(s.page, "adBlockMode-standard").checked, true);
        compare(child(s.page, "adBlockMode-off").checked, false);
        compare(child(s.page, "adBlockDomains").visible, true);
        child(s.page, "adBlockMode-strict").clicked(null);
        tryCompare(AdBlocking, "mode", "strict");
        child(s.page, "adBlockMode-off").clicked(null);
        tryCompare(AdBlocking, "mode", "off");
        compare(JSON.stringify(AdBlocking.calls.filter(c => c[0] === "setMode")), JSON.stringify([["setMode", "standard"], ["setMode", "strict"], ["setMode", "off"]]));
    }

    function test_aListShowsItsSizeAndAge() {
        AdBlocking.mode = "standard";
        AdBlocking.domains = 178042;
        AdBlocking.updated = Date.now() / 1000 - 3600;
        const s = open();
        verify(child(s.page, "adBlockDomains").value.indexOf("178") >= 0);
        verify(child(s.page, "adBlockUpdated").value !== qsTr("Never"));
        compare(child(s.page, "adBlockProblem").visible, false);
    }

    function test_aFailedDownloadSaysWhatStillWorks() {
        AdBlocking.mode = "strict";
        AdBlocking.problem = "offline";
        const s = open();
        const problem = child(s.page, "adBlockProblem");
        compare(problem.visible, true);
        verify(problem.text.indexOf(qsTr("Nothing is blocked")) >= 0);
    }

    function test_allowAndBlockAgain() {
        AdBlocking.mode = "standard";
        AdBlocking.allowed = ["example.com"];
        AdBlocking.recent = ["ads.tracker.net"];
        const s = open();
        verify(child(s.page, "allowed-example.com") !== null);
        verify(child(s.page, "recent-ads.tracker.net") !== null);

        child(s.page, "allowSiteButton").clicked(null);
        tryVerify(() => String(s.app.pageStack.currentPage).indexOf("AllowSiteDialog") === 0 && !s.app.pageStack.busy);
        const dialog = s.app.pageStack.currentPage;
        verify(!dialog.canAccept);
        child(dialog, "siteField").text = " https://shop.example.org/cart ";
        verify(dialog.canAccept);
        dialog.accept();
        tryVerify(() => s.app.pageStack.currentPage === s.page && !s.app.pageStack.busy);
        compare(AdBlocking.calls.filter(c => c[0] === "allow"), [["allow", "https://shop.example.org/cart"]]);

        AdBlocking.disallow("example.com");
        tryVerify(() => findChild(s.page, "allowed-example.com") === null);
    }

    function test_unavailableSaysSo() {
        AdBlocking.available = false;
        const s = open();
        compare(child(s.page, "adBlockMode-standard").enabled, false);
        compare(child(s.page, "adBlockProblem").visible, true);
    }
}
