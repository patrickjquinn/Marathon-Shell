pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica as S
import "Contact.js" as Contact

// `contacts` is Marathon.Platform's Contacts. Editing `contact`, `number` and
// `email` are added to it; a new contact starts with `name`, `number` and `email`.
Dialog {
    id: root

    property var contacts
    property var contact: null
    property string name
    property string number
    property string email

    function kindName(kind) {
        switch (kind) {
        case "mobile":
            return qsTr("Mobile");
        case "home":
            return qsTr("Home");
        case "work":
            return qsTr("Work");
        case "fax":
            return qsTr("Fax");
        default:
            return qsTr("Other");
        }
    }

    // Numbers or addresses, each in its own field with its kind under it.
    component Details: Column {
        id: details

        property var entries: []
        property var kinds: []
        property string fieldName
        property string placeholder
        property string addText
        property int hints
        property int filled: values().length

        function values() {
            return entries.filter(e => e.value.trim() !== "").map(e => ({
                        type: e.type,
                        value: e.value.trim()
                    }));
        }

        function focusField(index) {
            fields.itemAt(index).forceActiveFocus();
        }

        function addEntry() {
            entries = entries.concat([
                {
                    type: kinds[0],
                    value: ""
                }
            ]);
            focusField(fields.count - 1);
        }

        width: parent.width

        Repeater {
            id: fields

            model: details.entries.length

            TextField {
                id: field

                required property int index
                readonly property var entry: details.entries[index]

                objectName: details.fieldName
                width: details.width
                text: details.entries[index].value
                placeholderText: details.placeholder
                inputMethodHints: details.hints
                labelComponent: Component {
                    S.MiniComboBox {
                        id: kind

                        // Its own field's entry: field.index read 0 here for every field.
                        readonly property var entry: _textField ? _textField.entry : null

                        menu: ContextMenu {
                            Repeater {
                                model: details.kinds

                                MenuItem {
                                    required property string modelData

                                    text: root.kindName(modelData)
                                    onClicked: kind.entry.type = modelData
                                }
                            }
                        }
                        // Set, not bound: the combo box clears its index until its field is found.
                        onEntryChanged: currentIndex = entry ? details.kinds.indexOf(entry.type) : -1
                    }
                }
                onTextChanged: {
                    details.entries[index].value = text;
                    details.filled = details.values().length;
                }
            }
        }

        BackgroundItem {
            id: addItem

            objectName: details.fieldName + "Add"
            onClicked: details.addEntry()

            S.Label {
                x: S.Theme.horizontalPageMargin
                width: parent.width - 2 * x
                anchors.verticalCenter: parent.verticalCenter
                text: details.addText
                color: addItem.highlighted ? S.Theme.highlightColor : S.Theme.primaryColor
                truncationMode: S.TruncationMode.Fade
            }
        }
    }

    canAccept: nameField.text.trim().length > 0 && (phones.filled > 0 || emails.filled > 0)
    onAcceptBlocked: S.Notices.show(nameField.text.trim().length === 0 ? qsTr("Add a name first") : qsTr("Add a phone number or email first"))
    onAccepted: {
        const data = {
            name: nameField.text.trim(),
            phones: phones.values(),
            emails: emails.values(),
            note: noteField.text.trim()
        };
        if (contact)
            contacts.updateContact(contact.id, data);
        else
            contacts.createContact(data);
    }
    // Someone saving a number they were given types the name first.
    onStatusChanged: if (status === S.PageStatus.Active && !contact && name === "" && (number !== "" || email !== ""))
        nameField.forceActiveFocus()

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height

        Column {
            id: column

            width: parent.width

            DialogHeader {
                title: root.contact ? qsTr("Edit contact") : qsTr("New contact")
                acceptText: qsTr("Save")
            }
            TextField {
                id: nameField

                objectName: "nameField"
                width: parent.width
                label: qsTr("Name")
                placeholderText: qsTr("Name")
                text: root.contact ? root.contact.name || "" : root.name
                S.EnterKey.iconSource: "image://theme/icon-m-enter-next"
                S.EnterKey.onClicked: phones.focusField(0)
            }
            Details {
                id: phones

                entries: Contact.withEntry(Contact.phones(root.contact), root.number, "mobile", Contact.sameNumber)
                kinds: Contact.phoneKinds
                fieldName: "phoneField"
                placeholder: qsTr("Phone")
                addText: qsTr("Add phone number")
                hints: Qt.ImhDialableCharactersOnly
            }
            Details {
                id: emails

                entries: Contact.withEntry(Contact.emails(root.contact), root.email, "home", Contact.sameEmail)
                kinds: Contact.emailKinds
                fieldName: "emailField"
                placeholder: qsTr("Email")
                addText: qsTr("Add email address")
                hints: Qt.ImhEmailCharactersOnly | Qt.ImhNoAutoUppercase
            }
            TextArea {
                id: noteField

                objectName: "noteField"
                width: parent.width
                label: qsTr("Notes")
                placeholderText: qsTr("Notes")
                text: root.contact ? root.contact.note || "" : ""
            }
        }

        S.VerticalScrollDecorator {}
    }
}
