import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0

TestCase {
    id: testCase

    name: "Contacts"
    when: windowShown
    visible: true
    width: 540
    height: 960

    // Marathon.Platform's Contacts, as marathon-davd keeps them.
    QtObject {
        id: store

        property var contacts: []
        property var log: []
        property int nextId: 10

        function reset() {
            log = [];
            nextId = 10;
            contacts = [
                {
                    id: 1,
                    name: "Ada Lovelace",
                    phone: "+44 20 7946 0001",
                    phones: [
                        {
                            type: "mobile",
                            value: "+44 20 7946 0001"
                        },
                        {
                            type: "work",
                            value: "+44 20 7946 0999"
                        }
                    ],
                    email: "ada@example.com"
                },
                {
                    id: 2,
                    name: "Alan Turing",
                    phone: "555 0101"
                },
                {
                    id: 3,
                    name: "Grace Hopper",
                    phone: "+1 555 123 4567"
                }
            ];
        }
        function createContact(data) {
            log = log.concat([["create", data]]);
            contacts = contacts.concat([Object.assign({
                    id: nextId++
                }, data)]);
        }
        function updateContact(id, data) {
            log = log.concat([["update", id, data]]);
            contacts = contacts.map(c => c.id === id ? Object.assign({}, c, data) : c);
        }
    }

    Component {
        id: app

        ApplicationWindow {
            width: 540
            height: 960
            initialPage: Component {
                Page {
                    objectName: "origin"
                }
            }
        }
    }

    SignalSpy {
        id: openSpy

        signalName: "openContactRequested"
    }

    function init() {
        store.reset();
    }

    function makeApp() {
        const window = createTemporaryObject(app, testCase);
        tryVerify(() => window.pageStack.currentPage !== null && !window.pageStack.busy);
        return window;
    }

    function push(window, url, props) {
        window.pageStack.push(Qt.resolvedUrl(url), Object.assign({
            contacts: store
        }, props));
        tryVerify(() => !window.pageStack.busy);
        return window.pageStack.currentPage;
    }

    function openSave(window, props) {
        return push(window, "../Marathon/Silica/SaveContactPage.qml", props);
    }

    function openEditor(window, props) {
        return push(window, "../Marathon/Silica/ContactEditorDialog.qml", props);
    }

    function fields(parent, name) {
        const out = [];
        const walk = item => {
            for (const child of item.children || []) {
                if (child.objectName === name)
                    out.push(child);
                walk(child);
            }
        };
        walk(parent);
        return out;
    }

    function acceptAndSettle(window, dialog) {
        dialog.accept();
        tryVerify(() => window.pageStack.currentPage !== dialog && !window.pageStack.busy);
    }

    function test_editorStartsANewContactFromWhatWasGiven() {
        const window = makeApp();
        const dialog = openEditor(window, {
            name: "Edsger",
            number: "+31 20 555 0000",
            email: "ewd@example.com"
        });
        compare(findChild(dialog, "nameField").text, "Edsger");
        compare(fields(dialog, "phoneField").map(f => f.text), ["+31 20 555 0000"]);
        compare(fields(dialog, "emailField").map(f => f.text), ["ewd@example.com"]);
        verify(dialog.canAccept);
        acceptAndSettle(window, dialog);
        compare(store.log.length, 1);
        compare(store.log[0][0], "create");
        compare(store.log[0][1].name, "Edsger");
        compare(store.log[0][1].phones, [
            {
                type: "mobile",
                value: "+31 20 555 0000"
            }
        ]);
        compare(store.log[0][1].emails, [
            {
                type: "home",
                value: "ewd@example.com"
            }
        ]);
    }

    function test_editorNeedsANameForANumber() {
        const window = makeApp();
        const dialog = openEditor(window, {
            number: "555 0199"
        });
        verify(!dialog.canAccept);
        tryVerify(() => findChild(dialog, "nameField").activeFocus);
        findChild(dialog, "nameField").text = "Barbara";
        verify(dialog.canAccept);
    }

    function test_editorAddsTheNumberToAContact() {
        const window = makeApp();
        const dialog = openEditor(window, {
            contact: store.contacts[1],
            number: "+353 87 123 4567"
        });
        compare(findChild(dialog, "nameField").text, "Alan Turing");
        compare(fields(dialog, "phoneField").map(f => f.text), ["555 0101", "+353 87 123 4567"]);
        acceptAndSettle(window, dialog);
        compare(store.log[0][0], "update");
        compare(store.log[0][1], 2);
        compare(store.log[0][2].phones, [
            {
                type: "mobile",
                value: "555 0101"
            },
            {
                type: "mobile",
                value: "+353 87 123 4567"
            }
        ]);
    }

    function test_editorKeepsANumberTheContactHas() {
        const window = makeApp();
        const dialog = openEditor(window, {
            contact: store.contacts[0],
            number: "020 7946 0999"
        });
        compare(fields(dialog, "phoneField").map(f => f.text), ["+44 20 7946 0001", "+44 20 7946 0999"]);
    }

    function test_editorShowsEachNumbersKind() {
        const window = makeApp();
        const dialog = openEditor(window, {
            contact: store.contacts[0]
        });
        const combos = fields(dialog, "phoneField").map(f => f._labelItem);
        tryVerify(() => combos[1] && combos[1].value === "Work");
        compare(combos[0].value, "Mobile");
    }

    function test_unknownNumberOffersBothWays() {
        const window = makeApp();
        const page = openSave(window, {
            number: "+353 87 123 4567"
        });
        verify(page.saved === null);
        verify(findChild(page, "createContactItem").visible);
        verify(!findChild(page, "openContactItem").visible);
        const list = findChild(page, "contactList");
        compare(list.count, 3);
        compare(list.model.map(c => c.name), ["Ada Lovelace", "Alan Turing", "Grace Hopper"]);
    }

    function test_createNewReturnsToTheOrigin() {
        const window = makeApp();
        const page = openSave(window, {
            number: "+353 87 123 4567"
        });
        findChild(page, "createContactItem").clicked(null);
        tryVerify(() => window.pageStack.depth === 3 && !window.pageStack.busy);
        const dialog = window.pageStack.currentPage;
        compare(fields(dialog, "phoneField").map(f => f.text), ["+353 87 123 4567"]);
        findChild(dialog, "nameField").text = "Barbara Liskov";
        acceptAndSettle(window, dialog);
        compare(window.pageStack.depth, 1);
        compare(window.pageStack.currentPage.objectName, "origin");
        compare(store.contacts[3].name, "Barbara Liskov");
    }

    function test_addToExistingSearchesAndAppends() {
        const window = makeApp();
        const page = openSave(window, {
            number: "+353 87 123 4567"
        });
        const list = findChild(page, "contactList");
        findChild(page, "searchField").text = "grace";
        tryCompare(list, "count", 1);
        findChild(page, "searchField").text = "0101";
        tryCompare(list, "count", 1);
        compare(list.model[0].name, "Alan Turing");
        findChild(page, "searchField").text = "nobody";
        tryCompare(list, "count", 0);
        verify(findChild(page, "noMatches").visible);
        findChild(page, "searchField").text = "alan";
        tryCompare(list, "count", 1);
        list.currentIndex = 0;
        list.currentItem.clicked(null);
        tryVerify(() => window.pageStack.depth === 3 && !window.pageStack.busy);
        const dialog = window.pageStack.currentPage;
        compare(fields(dialog, "phoneField").map(f => f.text), ["555 0101", "+353 87 123 4567"]);
        acceptAndSettle(window, dialog);
        compare(window.pageStack.depth, 1);
        compare(store.contacts[1].phones.length, 2);
        compare(store.contacts[1].phones[1].value, "+353 87 123 4567");
    }

    function test_knownNumberNamesItsContact() {
        const window = makeApp();
        const page = openSave(window, {
            number: "02079460999"
        });
        verify(page.saved !== null);
        compare(findChild(page, "savedName").text, "Ada Lovelace");
        verify(!findChild(page, "createContactItem").visible);
        compare(findChild(page, "contactList").count, 0);
        openSpy.target = page;
        openSpy.clear();
        findChild(page, "openContactItem").clicked(null);
        compare(openSpy.count, 1);
        compare(openSpy.signalArguments[0][0].id, 1);
        findChild(page, "editContactItem").clicked(null);
        tryVerify(() => window.pageStack.depth === 3 && !window.pageStack.busy);
        compare(findChild(window.pageStack.currentPage, "nameField").text, "Ada Lovelace");
    }

    function test_addressAlone() {
        const window = makeApp();
        let page = openSave(window, {
            email: "ADA@example.com"
        });
        compare(findChild(page, "savedName").text, "Ada Lovelace");
        window.pageStack.pop();
        tryVerify(() => !window.pageStack.busy);
        page = openSave(window, {
            email: "grace@navy.mil"
        });
        verify(page.saved === null);
        findChild(page, "createContactItem").clicked(null);
        tryVerify(() => window.pageStack.depth === 3 && !window.pageStack.busy);
        const dialog = window.pageStack.currentPage;
        compare(fields(dialog, "emailField").map(f => f.text), ["grace@navy.mil"]);
        compare(fields(dialog, "phoneField").map(f => f.text), [""]);
        verify(!dialog.canAccept);
        findChild(dialog, "nameField").text = "Grace Hopper";
        verify(dialog.canAccept);
    }
}
