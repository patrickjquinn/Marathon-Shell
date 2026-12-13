import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import ".."

TestCase {
    id: testCase

    name: "CallLog"
    when: windowShown
    visible: true
    width: 720
    height: 1440

    QtObject {
        id: seenStub

        property var value: 0
    }
    Component {
        id: appComponent

        PhoneApp {
            width: 720
            height: 1440
        }
    }

    function init() {
        Telephony.reset();
        Contacts.reset();
        CallHistory.reset();
        Permissions.reset();
        Navigation.reset();
        seenStub.value = 0;
        CallHistory.history = [
            {
                id: 7,
                number: "+15551234567",
                type: "missed",
                timestamp: 1700000000,
                duration: 0
            },
            {
                id: 8,
                number: "0871234567",
                contactName: "Bob",
                type: "outgoing",
                timestamp: 1700000100,
                duration: 65
            }
        ];
    }

    function openLog() {
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub
        });
        tryVerify(() => app.pageStack.currentPage !== null);
        app.pageStack.currentPage.tabs.moveTo(1);
        let list = null;
        tryVerify(() => (list = findChild(app.pageStack.currentPage, "callLog")) !== null && list.count === 2);
        return {
            app: app,
            list: list
        };
    }

    function itemAt(list, index) {
        list.currentIndex = index;
        return list.currentItem;
    }

    function menuItem(item, name) {
        const menu = item.openMenu();
        let found = null;
        tryVerify(() => (found = findChild(menu, name)) !== null);
        return found;
    }

    function test_listsHistoryAndMarksSeen() {
        const t = openLog();
        tryVerify(() => seenStub.value > 0);
        compare(t.app.missedCount, 0);
    }

    function test_missedCallNotificationOpensTheLog() {
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub
        });
        tryVerify(() => app.pageStack.currentPage !== null);
        compare(app.pageStack.currentPage.tabs.currentIndex, 0);
        app.handleRoute("history", {});
        tryCompare(app.pageStack.currentPage.tabs, "currentIndex", 1);
        compare(app.missedCount, 0);
    }

    function test_missedCountUntilSeen() {
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub
        });
        compare(app.missedCount, 1);
        tryVerify(() => app.pageStack.currentPage !== null);
        compare(findChild(app.pageStack.currentPage, "tabBar").model[1].count, 1);
    }

    function test_declinedCallIsShownAsDeclinedNotMissed() {
        CallHistory.history = [
            {
                id: 9,
                number: "+15551234567",
                type: "rejected",
                timestamp: 1700000200,
                duration: 0
            }
        ];
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub
        });
        compare(app.missedCount, 0);
        app.pageStack.currentPage.tabs.moveTo(1);
        let list = null;
        tryVerify(() => (list = findChild(app.pageStack.currentPage, "callLog")) !== null && list.count === 1);
        const item = itemAt(list, 0);
        compare(findChild(item, "detailLabel").text, "Declined");
        compare(item.Accessible.name, "Declined call from +15551234567");
    }

    function test_withheldCallIsLoggedAndNotCalledBack() {
        CallHistory.history = [
            {
                id: 11,
                number: "",
                type: "incoming",
                timestamp: 1700000300,
                duration: 42
            }
        ];
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub
        });
        app.pageStack.currentPage.tabs.moveTo(1);
        let list = null;
        tryVerify(() => (list = findChild(app.pageStack.currentPage, "callLog")) !== null && list.count === 1);
        const item = itemAt(list, 0);
        compare(findChild(item, "callerLabel").text, "Unknown number");
        item.clicked(null);
        compare(Telephony.log, []);
    }

    function test_tapCalls() {
        const t = openLog();
        itemAt(t.list, 0).clicked(null);
        compare(Telephony.log, ["dial:+15551234567"]);
    }

    function test_menuEditBeforeCalling() {
        const t = openLog();
        menuItem(itemAt(t.list, 1), "editMenuItem").clicked();
        compare(t.app.dialedNumber, "0871234567");
        compare(Telephony.log, []);
        tryCompare(t.app.pageStack.currentPage.tabs, "currentIndex", 0);
    }

    function test_menuSendMessage() {
        Contacts.contacts = [
            {
                id: 1,
                name: "Bob Byrne",
                phone: "087 123 4567"
            }
        ];
        const t = openLog();
        menuItem(itemAt(t.list, 1), "messageMenuItem").clicked();
        compare(Navigation.launches.length, 1);
        compare(Navigation.launches[0].appId, "messages");
        compare(Navigation.launches[0].route, "conversation");
        compare(JSON.parse(Navigation.launches[0].params), {
            number: "0871234567",
            name: "Bob Byrne"
        });
    }

    function waitIdle(app) {
        tryVerify(() => !app.pageStack.busy);
    }

    function test_menuSavesAnUnknownNumber() {
        const t = openLog();
        const item = itemAt(t.list, 0);
        verify(!menuItem(item, "openContactMenuItem").visible);
        const save = menuItem(item, "saveContactMenuItem");
        verify(save.visible);
        save.clicked();
        item.closeMenu();
        tryVerify(() => t.app.pageStack.depth === 2);
        waitIdle(t.app);
        const page = t.app.pageStack.currentPage;
        compare(page.number, "+15551234567");
        findChild(page, "createContactItem").clicked(null);
        tryVerify(() => t.app.pageStack.depth === 3);
        waitIdle(t.app);
        const dialog = t.app.pageStack.currentPage;
        findChild(dialog, "nameField").text = "Mary Jackson";
        dialog.accept();
        tryVerify(() => t.app.pageStack.depth === 1);
        compare(Contacts.contacts.length, 1);
        compare(Contacts.contacts[0].phone, "+15551234567");
        tryCompare(findChild(itemAt(t.list, 0), "callerLabel"), "text", "Mary Jackson");
        verify(menuItem(itemAt(t.list, 0), "openContactMenuItem").visible);
    }

    function test_menuAddsTheNumberToAContact() {
        Contacts.contacts = [
            {
                id: 4,
                name: "Mary Jackson",
                phone: "+1 757 555 0100",
                phones: [
                    {
                        type: "work",
                        value: "+1 757 555 0100"
                    }
                ]
            }
        ];
        const t = openLog();
        const item = itemAt(t.list, 0);
        menuItem(item, "saveContactMenuItem").clicked();
        item.closeMenu();
        tryVerify(() => t.app.pageStack.depth === 2);
        waitIdle(t.app);
        const list = findChild(t.app.pageStack.currentPage, "contactList");
        tryCompare(list, "count", 1);
        list.currentIndex = 0;
        list.currentItem.clicked(null);
        tryVerify(() => t.app.pageStack.depth === 3);
        waitIdle(t.app);
        t.app.pageStack.currentPage.accept();
        tryVerify(() => t.app.pageStack.depth === 1);
        compare(Contacts.contacts[0].phones, [
            {
                type: "work",
                value: "+1 757 555 0100"
            },
            {
                type: "mobile",
                value: "+15551234567"
            }
        ]);
        tryCompare(findChild(itemAt(t.list, 0), "callerLabel"), "text", "Mary Jackson");
    }

    function test_menuOpensAKnownContact() {
        Contacts.contacts = [
            {
                id: 1,
                name: "Bob Byrne",
                phone: "+353 1 555 0000",
                phones: [
                    {
                        type: "home",
                        value: "+353 1 555 0000"
                    },
                    {
                        type: "mobile",
                        value: "087 123 4567"
                    }
                ]
            }
        ];
        const t = openLog();
        const item = itemAt(t.list, 1);
        compare(findChild(item, "callerLabel").text, "Bob Byrne");
        verify(!menuItem(item, "saveContactMenuItem").visible);
        menuItem(item, "openContactMenuItem").clicked();
        item.closeMenu();
        tryVerify(() => t.app.pageStack.depth === 2);
        waitIdle(t.app);
        compare(t.app.pageStack.currentPage.contactId, 1);
    }

    function test_otherAppsSaveANumber() {
        const t = openLog();
        t.app.handleRoute("/contact/save", {
            number: "+15551234567",
            name: "Mary"
        });
        tryVerify(() => t.app.pageStack.depth === 2);
        waitIdle(t.app);
        const page = t.app.pageStack.currentPage;
        compare(page.number, "+15551234567");
        compare(page.name, "Mary");
        verify(findChild(page, "createContactItem").visible);
    }

    function test_otherAppsOpenANumbersContact() {
        Contacts.contacts = [
            {
                id: 1,
                name: "Bob Byrne",
                phone: "087 123 4567"
            }
        ];
        const t = openLog();
        t.app.handleRoute("/contact", {
            number: "+353 87 123 4567"
        });
        tryVerify(() => t.app.pageStack.depth === 2);
        waitIdle(t.app);
        compare(t.app.pageStack.currentPage.contactId, 1);
        t.app.pageStack.pop();
        waitIdle(t.app);
        t.app.handleRoute("/contact", {
            number: "+15551234567"
        });
        tryVerify(() => t.app.pageStack.depth === 2);
        waitIdle(t.app);
        compare(t.app.pageStack.currentPage.number, "+15551234567");
    }

    function test_launchedToSaveANumber() {
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub,
            route: "/contact/save",
            routeParams: JSON.stringify({
                email: "mary@example.com"
            })
        });
        tryVerify(() => app.pageStack.depth === 2);
        waitIdle(app);
        compare(app.pageStack.currentPage.email, "mary@example.com");
    }

    function test_menuDeleteAfterRemorse() {
        const t = openLog();
        const item = itemAt(t.list, 0);
        menuItem(item, "deleteMenuItem").clicked();
        item.closeMenu();
        compare(CallHistory.deleted, []);
        tryCompare(CallHistory, "deleted", [7], 8000);
        tryCompare(t.list, "count", 1);
    }

    function test_repeatedCallsShareOneRow() {
        CallHistory.history = [
            {
                id: 7,
                number: "+15551234567",
                type: "missed",
                timestamp: 1700000200,
                duration: 0
            },
            {
                id: 8,
                number: "5551234567",
                type: "missed",
                timestamp: 1700000100,
                duration: 0
            },
            {
                id: 9,
                number: "0871234567",
                type: "outgoing",
                timestamp: 1700000000,
                duration: 5
            }
        ];
        const app = createTemporaryObject(appComponent, testCase, {
            callLogSeen: seenStub
        });
        app.pageStack.currentPage.tabs.moveTo(1);
        let list = null;
        tryVerify(() => (list = findChild(app.pageStack.currentPage, "callLog")) !== null && list.count === 2);
        const item = itemAt(list, 0);
        compare(findChild(item, "callerLabel").text, "+1 555 123 4567");
        compare(findChild(item, "countLabel").text, "(2)");
        menuItem(item, "deleteMenuItem").clicked();
        item.closeMenu();
        tryCompare(CallHistory, "deleted", [7, 8], 8000);
        tryCompare(list, "count", 1);
    }

    function test_clearCallLogAfterRemorse() {
        const t = openLog();
        findChild(t.list, "clearMenuItem").clicked();
        compare(CallHistory.history.length, 2);
        tryCompare(t.list, "count", 0, 8000);
    }
}
