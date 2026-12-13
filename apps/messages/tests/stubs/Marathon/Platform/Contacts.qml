pragma Singleton
import QtQml

QtObject {
    property var contacts: []
    property var log: []
    property int nextId: 100

    // As marathon-davd fills `phone` from the list.
    function createContact(data) {
        log = log.concat([["create", data]]);
        contacts = contacts.concat([Object.assign({
                id: nextId++,
                phone: data.phones.length > 0 ? data.phones[0].value : ""
            }, data)]);
    }
    function updateContact(id, data) {
        log = log.concat([["update", id, data]]);
        contacts = contacts.map(c => c.id === id ? Object.assign({}, c, data) : c);
    }
}
