import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import ".."

TestCase {
    id: test

    readonly property real now: Date.now()

    function sample() {
        return [
            {
                id: "a",
                contactName: "Alice",
                contactNumber: "+15551234567",
                lastMessage: "Lunch?",
                lastTimestamp: now - 60000,
                unreadCount: 2
            },
            {
                id: "b",
                contactName: "",
                contactNumber: "+447700900123",
                lastMessage: "Your code is 1234",
                lastTimestamp: now - 3600000,
                unreadCount: 0
            }
        ];
    }

    function makeApp(state) {
        Sms.reset(sample(), {
            a: [
                {
                    id: 1,
                    text: "Hi",
                    timestamp: now - 120000,
                    isOutgoing: false,
                    sender: "+15551234567"
                },
                {
                    id: 2,
                    text: "Lunch?",
                    timestamp: now - 60000,
                    isOutgoing: false,
                    sender: "+15551234567"
                }
            ]
        });
        Contacts.contacts = [
            {
                id: 1,
                name: "Bob Smith",
                phone: "+15559876543"
            },
            {
                id: 2,
                name: "Alice",
                phone: "+15551234567"
            }
        ];
        Contacts.log = [];
        Telephony.hasModem = true;
        const store = storeStub.createObject(test, {
            value: state || "{}"
        });
        const app = createTemporaryObject(appComponent, test, {
            store: store
        });
        tryVerify(() => app.pageStack.currentPage && !app.pageStack.busy && findChild(app.pageStack.currentPage, "conversationList"));
        return app;
    }

    // A pull-down from the page's top opens its pulley menu.
    function pulleyIn(item) {
        if (!item)
            return null;
        if (item._isPullDownMenu === true && item.visible)
            return item;
        const children = item.children || [];
        for (let i = 0; i < children.length; ++i) {
            const found = pulleyIn(children[i]);
            if (found)
                return found;
        }
        return null;
    }

    function pullDown(item) {
        const menu = pulleyIn(item);
        verify(menu, "a pull-down menu");
        const x = item.width / 2;
        mousePress(item, x, 300);
        for (let y = 320; y <= 780; y += 40)
            mouseMove(item, x, y, 16);
        verify(menu.active, "pulley open");
        mouseRelease(item, x, 780);
        return menu;
    }

    function test_conversationsPulleyOpens() {
        const app = makeApp();
        pullDown(app.pageStack.currentPage);
    }

    function page(app) {
        return app.pageStack.currentPage;
    }

    function waitForPage(app, prop) {
        tryVerify(() => page(app).hasOwnProperty(prop) && !app.pageStack.busy, 5000);
        return page(app);
    }

    name: "MessagesApp"
    when: windowShown
    visible: true
    width: 540
    height: 1140

    Component {
        id: storeStub
        QtObject {
            property var value: "{}"
        }
    }
    Component {
        id: appComponent
        MessagesApp {
            width: 540
            height: 1140
        }
    }

    function test_storeIsAConfigurationValue() {
        const app = createTemporaryObject(appComponent, test);
        compare(app.store.key, "/apps/messages/state");
    }

    function test_listShowsConversations() {
        const app = makeApp();
        const view = findChild(page(app), "conversationList");
        compare(view.count, 2);
        verify(findChild(view, "conversation-a"));
    }

    function test_pinnedFirstAndArchivedHidden() {
        const app = makeApp(JSON.stringify({
            pinned: ["b"],
            archived: [],
            drafts: {}
        }));
        compare(page(app).visibleConversations[0].id, "b");
        app.setArchived("b", true);
        compare(page(app).visibleConversations.map(c => c.id), ["a"]);
        compare(JSON.parse(app.store.value).archived, ["b"]);
    }

    function test_incomingMessageUnarchives() {
        const app = makeApp(JSON.stringify({
            archived: ["a"]
        }));
        Sms.messageReceived("5551234567", "hey", now);
        compare(app.archivedIds, []);
    }

    function test_unreadThreadsCarryABadge() {
        const app = makeApp();
        const a = findChild(findChild(page(app), "conversation-a"), "unreadBadge");
        verify(a.visible);
        compare(a.children[0].text, "2");
        verify(!findChild(findChild(page(app), "conversation-b"), "unreadBadge").visible);
    }

    function test_openConversationShowsMessagesAndMarksRead() {
        const app = makeApp();
        mouseClick(findChild(page(app), "conversation-a"));
        const conv = waitForPage(app, "conversation");
        compare(conv.conversation.id, "a");
        compare(findChild(conv, "messageList").count, 2);
        tryCompare(Sms, "read", ["a"]);
    }

    // A thread is read, so the trackpad scrolls it rather than stepping bubbles.
    function test_threadKeepsTrackpadScrolling() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        tryCompare(conv, "status", PageStatus.Active);
        verify(!findChild(conv, "messageList")._trackpadList);
    }

    // A text into the open thread is read while it is on screen, and not
    // while something covers it.
    function test_openThreadReadsOnlyWhileShown() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        waitForPage(app, "conversation");
        tryCompare(Sms, "read", ["a"]);
        const unread = () => Sms.conversations.map(c => Object.assign({}, c, {
                    unreadCount: c.id === "a" ? 1 : 0
                }));
        Sms.conversations = unread();
        tryCompare(Sms, "read", ["a", "a"]);
        app.newMessage();
        waitForPage(app, "matches");
        Sms.conversations = unread();
        wait(50);
        compare(Sms.read, ["a", "a"]);
        app.pageStack.pop();
        tryCompare(Sms, "read", ["a", "a", "a"]);
    }

    function test_sendClearsFieldOnConfirmation() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        const field = findChild(conv, "messageField");
        const button = findChild(conv, "sendButton");
        verify(!button.enabled);
        field.text = "On my way";
        verify(button.enabled);
        mouseClick(button);
        compare(Sms.sent, [
            {
                recipient: "+15551234567",
                text: "On my way"
            }
        ]);
        compare(findChild(conv, "sendStatus").text, "Sending…");
        verify(!button.enabled);
        Sms.messageSent("+15551234567", now);
        compare(field.text, "");
        verify(!findChild(conv, "sendStatus").visible);
    }

    function test_enterKeySends() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        const field = findChild(conv, "messageField");
        field.forceActiveFocus();
        keyClick(Qt.Key_O);
        keyClick(Qt.Key_K);
        keyClick(Qt.Key_Return);
        compare(Sms.sent, [
            {
                recipient: "+15551234567",
                text: "ok"
            }
        ]);
    }

    function test_sendFailureKeepsText() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        const field = findChild(conv, "messageField");
        field.text = "Hello";
        conv.send();
        Sms.sendFailed("+15551234567", "network");
        compare(field.text, "Hello");
        verify(/No mobile network/.test(findChild(conv, "sendStatus").text));
        verify(findChild(conv, "sendButton").enabled);
    }

    // The reason is telephonyd's code, never what the modem said: "modem"
    // in ModemManager's error name read as "no network".
    function test_sendFailureSaysWhy_data() {
        return [
            {
                tag: "no-smsc",
                reason: "no-smsc",
                text: /message centre/
            },
            {
                tag: "no-modem",
                reason: "no-modem",
                text: /modem isn't ready/
            },
            {
                tag: "unknown",
                reason: "org.freedesktop.ModemManager1.Error.Core.Failed",
                text: /^Not sent. Try again.$/
            }
        ];
    }

    function test_sendFailureSaysWhy(data) {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        findChild(conv, "messageField").text = "Hello";
        conv.send();
        Sms.sendFailed("+15551234567", data.reason);
        verify(data.text.test(findChild(conv, "sendStatus").text), findChild(conv, "sendStatus").text);
    }

    function test_draftIsKeptPerConversation() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        findChild(conv, "messageField").text = "half a thought";
        compare(app.drafts.a, "half a thought");
        app.save();
        compare(JSON.parse(app.store.value).drafts.a, "half a thought");
        app.pageStack.pop();
        tryVerify(() => page(app).hasOwnProperty("archive") && !app.pageStack.busy);
        app.openConversation(sample()[0]);
        compare(findChild(waitForPage(app, "conversation"), "messageField").text, "half a thought");
    }

    function test_routeOpensNewConversation() {
        Sms.reset(sample(), {});
        Contacts.contacts = [
            {
                name: "Bob Smith",
                phone: "+15559876543"
            }
        ];
        const store = storeStub.createObject(test, {
            value: "{}"
        });
        const app = createTemporaryObject(appComponent, test, {
            store: store,
            route: "conversation",
            routeParams: JSON.stringify({
                number: "+1 555 987 6543"
            })
        });
        const conv = waitForPage(app, "conversation");
        compare(conv.conversation.contactNumber, "+1 555 987 6543");
        compare(conv.contactName, "Bob Smith");
        compare(app.pageStack.depth, 2);
    }

    function test_routeOpensExistingThread() {
        Sms.reset(sample(), {});
        const store = storeStub.createObject(test, {
            value: "{}"
        });
        const app = createTemporaryObject(appComponent, test, {
            store: store,
            route: "conversation",
            routeParams: JSON.stringify({
                number: "5551234567"
            })
        });
        compare(waitForPage(app, "conversation").conversation.id, "a");
    }

    // sms:<number>?body=… from another app: the thread, the body as its draft.
    function test_routeWithBodyStartsADraft() {
        Sms.reset(sample(), {});
        const store = storeStub.createObject(test, {
            value: "{}"
        });
        const app = createTemporaryObject(appComponent, test, {
            store: store,
            route: "conversation",
            routeParams: JSON.stringify({
                number: "5551234567",
                body: "See you at 8"
            })
        });
        const conv = waitForPage(app, "conversation");
        compare(conv.conversation.id, "a");
        compare(findChild(conv, "messageField").text, "See you at 8");
        compare(app.drafts.a, "See you at 8");
    }

    // sms:?body=… names no one: a new message with the body, the recipient to pick.
    function test_composeRouteWithoutANumber() {
        Sms.reset(sample(), {});
        const store = storeStub.createObject(test, {
            value: "{}"
        });
        const app = createTemporaryObject(appComponent, test, {
            store: store,
            route: "compose",
            routeParams: JSON.stringify({
                body: "Look at this"
            })
        });
        const compose = waitForPage(app, "sharedText");
        compare(compose.sharedText, "Look at this");
        compare(app.pageStack.depth, 2);
    }

    function test_composeRouteWithANumber() {
        Sms.reset(sample(), {});
        const store = storeStub.createObject(test, {
            value: "{}"
        });
        const app = createTemporaryObject(appComponent, test, {
            store: store,
            route: "compose",
            routeParams: JSON.stringify({
                number: "+447700900123",
                body: "Hi"
            })
        });
        compare(waitForPage(app, "conversation").conversation.id, "b");
        compare(app.drafts.b, "Hi");
    }

    function test_composeRouteWithNothing() {
        Sms.reset(sample(), {});
        const store = storeStub.createObject(test, {
            value: "{}"
        });
        const app = createTemporaryObject(appComponent, test, {
            store: store,
            route: "compose",
            routeParams: "{}"
        });
        tryVerify(() => app.pageStack.currentPage && !app.pageStack.busy);
        compare(app.pageStack.depth, 1);
    }

    function test_noModemBlocksSendButKeepsTyping() {
        const app = makeApp();
        Telephony.hasModem = false;
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        verify(findChild(conv, "noModem").visible);
        const field = findChild(conv, "messageField");
        field.text = "later";
        verify(!findChild(conv, "sendButton").enabled);
        conv.send();
        compare(Sms.sent, []);
        compare(app.drafts.a, "later");
        Telephony.hasModem = true;
        verify(!findChild(conv, "noModem").visible);
        verify(findChild(conv, "sendButton").enabled);
    }

    function test_callFromPulley() {
        const app = makeApp();
        Navigation.launches = [];
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        compare(conv.contactName, "Alice");
        findChild(conv, "callItem").clicked();
        compare(Navigation.launches, [
            {
                appId: "phone",
                route: "/call",
                params: JSON.stringify({
                    number: "+15551234567"
                })
            }
        ]);
    }

    function openSave(app, conv, how) {
        if (how === "header")
            findChild(conv, "contactHeader").clicked(null);
        else
            findChild(conv, "addContactItem").clicked();
        tryVerify(() => page(app).hasOwnProperty("saved") && !app.pageStack.busy);
        return page(app);
    }

    function test_addUnknownNumberToContacts() {
        const app = makeApp();
        app.openConversation(sample()[1]);
        const conv = waitForPage(app, "conversation");
        compare(conv.contactName, "");
        compare(findChild(conv, "pageHeader").description, "Tap to save to contacts");
        const save = openSave(app, conv, "pulley");
        compare(save.number, "+447700900123");
        findChild(save, "createContactItem").clicked(null);
        tryVerify(() => page(app).hasOwnProperty("canAccept") && !app.pageStack.busy);
        const dialog = page(app);
        verify(!dialog.canAccept);
        tryVerify(() => findChild(dialog, "nameField").activeFocus);
        keyClick(Qt.Key_D);
        compare(findChild(dialog, "nameField").text, "d");
        findChild(dialog, "nameField").text = "Dana";
        dialog.accept();
        tryVerify(() => page(app) === conv && !app.pageStack.busy);
        compare(Contacts.log.length, 1);
        compare(Contacts.log[0][0], "create");
        compare(Contacts.log[0][1].name, "Dana");
        compare(Contacts.log[0][1].phones, [
            {
                type: "mobile",
                value: "+447700900123"
            }
        ]);
        compare(conv.contactName, "Dana");
        verify(!findChild(conv, "addContactItem").visible);
    }

    function test_headerAddsTheNumberToSomeoneKept() {
        const app = makeApp();
        app.openConversation(sample()[1]);
        const conv = waitForPage(app, "conversation");
        const save = openSave(app, conv, "header");
        const list = findChild(save, "contactList");
        findChild(save, "searchField").text = "bob";
        tryCompare(list, "count", 1);
        list.currentIndex = 0;
        list.currentItem.clicked(null);
        tryVerify(() => page(app).hasOwnProperty("canAccept") && !app.pageStack.busy);
        page(app).accept();
        tryVerify(() => page(app) === conv && !app.pageStack.busy);
        compare(Contacts.log[0][0], "update");
        compare(Contacts.log[0][1], 1);
        compare(Contacts.log[0][2].phones.map(e => e.value), ["+15559876543", "+447700900123"]);
        compare(conv.contactName, "Bob Smith");
    }

    function test_headerOpensAKnownContactInPhone() {
        const app = makeApp();
        Navigation.launches = [];
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        verify(!findChild(conv, "addContactItem").visible);
        findChild(conv, "contactHeader").clicked(null);
        compare(Navigation.launches, [
            {
                appId: "phone",
                route: "/contact",
                params: JSON.stringify({
                    number: "+15551234567"
                })
            }
        ]);
    }

    function test_senderNamesAreNotSaved() {
        const app = makeApp();
        const bank = {
            id: "c",
            contactName: "",
            contactNumber: "BANK",
            lastMessage: "Your code",
            lastTimestamp: now,
            unreadCount: 0
        };
        app.openConversation(bank);
        const conv = waitForPage(app, "conversation");
        verify(!findChild(conv, "addContactItem").visible);
        verify(!findChild(conv, "contactHeader").enabled);
        compare(findChild(conv, "pageHeader").description, "");
    }

    function test_bubblesHaveNoFillAndCanBeCopied() {
        const app = makeApp();
        Sms.messages = {
            a: [
                {
                    id: 1,
                    text: "Hi",
                    timestamp: now - 120000,
                    isOutgoing: false,
                    sender: "+15551234567"
                },
                {
                    id: 2,
                    text: "Hello",
                    timestamp: now - 60000,
                    isOutgoing: true,
                    sender: ""
                }
            ]
        };
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        const view = findChild(conv, "messageList");
        let incoming = null;
        let outgoing = null;
        tryVerify(() => (incoming = view.itemAtIndex(0)) && (outgoing = view.itemAtIndex(1)));
        compare(findChild(incoming, "messageText").color, Theme.primaryColor);
        compare(findChild(outgoing, "messageText").color, Theme.highlightColor);
        verify(findChild(outgoing, "messageText").x > findChild(incoming, "messageText").x);
        Clipboard.text = "";
        outgoing.openMenu();
        tryVerify(() => outgoing.menuOpen && outgoing._menuItem._expanded && !outgoing._menuItem._displayHeightAnimating);
        const copy = findChild(outgoing._menuItem, "copyItem");
        mouseClick(copy);
        tryCompare(Clipboard, "text", "Hello");
    }

    function test_deleteMessageWithRemorse() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        const view = findChild(conv, "messageList");
        let first = null;
        tryVerify(() => (first = view.itemAtIndex(0)));
        first.openMenu();
        tryVerify(() => first.menuOpen && first._menuItem._expanded && !first._menuItem._displayHeightAnimating);
        const del = findChild(first._menuItem, "deleteItem");
        tryVerify(() => del.visible && del.height > 0);
        mouseClick(del);
        compare(Sms.deletedMessages, []);
        tryCompare(Sms, "deletedMessages", [1], 8000);
        tryCompare(view, "count", 1);
        compare(conv.messages[0].text, "Lunch?");
    }

    function test_aShareStartsAMessage() {
        const app = makeApp();
        app.receiveShare([
            {
                name: "Marathon",
                data: "https://marathonos.org"
            }
        ]);
        const picker = waitForPage(app, "matches");
        mouseClick(findChild(picker, "contact-+15559876543"));
        const conv = waitForPage(app, "conversation");
        compare(conv.conversation.id, "conv_+15559876543");
        compare(app.drafts["conv_+15559876543"], "Marathon\nhttps://marathonos.org");
    }

    function test_newMessageWithContact() {
        const app = makeApp();
        app.newMessage();
        const picker = waitForPage(app, "matches");
        compare(picker.matches.length, 2);
        mouseClick(findChild(picker, "contact-+15559876543"));
        const conv = waitForPage(app, "conversation");
        compare(conv.conversation.contactName, "Bob Smith");
        compare(conv.conversation.id, "conv_+15559876543");
        compare(app.pageStack.depth, 2);
    }

    function test_newMessageReusesExistingThread() {
        const app = makeApp();
        app.newMessage();
        const picker = waitForPage(app, "matches");
        const field = findChild(picker, "recipientField");
        field.text = "555 123 4567";
        verify(picker.isNumber);
        picker.startWithTyped();
        compare(waitForPage(app, "conversation").conversation.id, "a");
    }

    function test_shortNumberHintWaitsForSubmit() {
        const app = makeApp();
        app.newMessage();
        const picker = waitForPage(app, "matches");
        const field = findChild(picker, "recipientField");
        field.text = "5";
        compare(field.description, "");
        picker.startWithTyped();
        compare(field.description, "Enter at least 3 digits");
        compare(app.pageStack.currentPage, picker);
        field.text = "55";
        compare(field.description, "");
    }

    function test_newMessageTypesIntoRecipient() {
        const app = makeApp();
        app.newMessage();
        const picker = waitForPage(app, "matches");
        const field = findChild(picker, "recipientField");
        tryVerify(() => field._editor.activeFocus);
        keyClick(Qt.Key_B);
        compare(field.text, "b");
        compare(picker.matches.map(c => c.name), ["Bob Smith"]);
        tryVerify(() => !findChild(picker, "contact-+15551234567"));
    }

    function test_searchFiltersList() {
        const app = makeApp(JSON.stringify({
            pinned: ["b"]
        }));
        const list = page(app);
        list.searching = true;
        const field = findChild(list, "searchField");
        tryVerify(() => field._editor.activeFocus);
        keyClick(Qt.Key_C);
        keyClick(Qt.Key_O);
        Sms.conversations = Sms.conversations.concat([
            {
                id: "n",
                contactName: "New",
                contactNumber: "1",
                lastMessage: "promo code",
                lastTimestamp: now,
                unreadCount: 1
            }
        ]);
        keyClick(Qt.Key_D);
        compare(field.text, "cod");
        compare(list.visibleConversations.map(c => c.id), ["b", "n"]);
        list.searching = false;
        compare(field.text, "");
        compare(findChild(list, "conversationList").count, 3);
    }

    function test_newMessageSearchesContacts() {
        const app = makeApp();
        app.newMessage();
        const picker = waitForPage(app, "matches");
        findChild(picker, "recipientField").text = "bob";
        compare(picker.matches.map(c => c.name), ["Bob Smith"]);
        tryVerify(() => !findChild(picker, "contact-+15551234567"));
        verify(!picker.isNumber);
    }

    function test_deleteWithRemorse() {
        const app = makeApp(JSON.stringify({
            pinned: ["a"],
            drafts: {
                a: "x"
            }
        }));
        const item = findChild(page(app), "conversation-a");
        item.openMenu();
        tryVerify(() => item.menuOpen && item._menuItem._expanded && !item._menuItem._displayHeightAnimating);
        const del = findChild(item._menuItem, "deleteItem");
        tryVerify(() => del.visible && del.height > 0);
        mouseClick(del);
        compare(Sms.deleted, []);
        tryCompare(Sms, "deleted", ["a"], 8000);
        compare(app.pinnedIds, []);
        compare(app.drafts.a, undefined);
        compare(findChild(page(app), "conversationList").count, 1);
    }

    function test_composerCountsSmsParts() {
        const app = makeApp();
        app.openConversation(sample()[0]);
        const conv = waitForPage(app, "conversation");
        const field = findChild(conv, "messageField");
        compare(field.label, "SMS");
        field.text = "Hello";
        compare(field.label, "SMS · 5/160");
        field.text = "x".repeat(200);
        compare(field.label, "SMS (2) · 200/306");
    }
}
