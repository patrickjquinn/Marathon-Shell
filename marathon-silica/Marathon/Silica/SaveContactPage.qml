pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica as S
import "Contact.js" as Contact

// Saves `number` (or `email`) as a new contact or onto one already kept.
// `contacts` is Marathon.Platform's Contacts.
Page {
    id: root

    property var contacts
    property string number
    property string email
    property string name
    property string query
    readonly property var saved: Contact.find(contacts ? contacts.contacts : [], number, email)

    // The app showing contacts opens this one.
    signal openContactRequested(var contact)

    function createContact() {
        pageStack.push(editor, {
            contact: null
        });
    }

    function addTo(contact) {
        pageStack.push(editor, {
            contact: contact
        });
    }

    Component {
        id: editor

        ContactEditorDialog {
            contacts: root.contacts
            name: root.name
            number: root.number
            email: root.email
            // Saved, back to where the number came from.
            acceptDestination: pageStack.previousPage(root)
            acceptDestinationAction: S.PageStackAction.Pop
        }
    }

    SilicaListView {
        id: list

        objectName: "contactList"
        anchors.fill: parent
        model: root.saved ? [] : Contact.search(root.contacts ? root.contacts.contacts : [], root.query)
        header: Column {
            width: list.width

            PageHeader {
                title: qsTr("Save to contacts")
                description: root.number || root.email
            }

            Column {
                width: parent.width
                visible: root.saved !== null

                S.Label {
                    x: S.Theme.horizontalPageMargin
                    width: parent.width - 2 * x
                    text: root.number ? qsTr("This number is already saved as") : qsTr("This address is already saved as")
                    wrapMode: Text.Wrap
                    font.pixelSize: S.Theme.fontSizeSmall
                    color: S.Theme.secondaryHighlightColor
                }
                S.Label {
                    objectName: "savedName"
                    x: S.Theme.horizontalPageMargin
                    width: parent.width - 2 * x
                    text: root.saved ? root.saved.name || "" : ""
                    wrapMode: Text.Wrap
                    font.pixelSize: S.Theme.fontSizeLarge
                    color: S.Theme.highlightColor
                }
                Item {
                    width: 1
                    height: S.Theme.paddingLarge
                }
                Choice {
                    objectName: "openContactItem"
                    icon: "image://theme/icon-m-contact"
                    text: qsTr("Open contact")
                    onClicked: root.openContactRequested(root.saved)
                }
                Choice {
                    objectName: "editContactItem"
                    icon: "image://theme/icon-m-edit"
                    text: qsTr("Edit contact")
                    onClicked: root.addTo(root.saved)
                }
            }

            Column {
                width: parent.width
                visible: root.saved === null

                Choice {
                    objectName: "createContactItem"
                    icon: "image://theme/icon-m-add"
                    text: qsTr("Create new contact")
                    onClicked: root.createContact()
                }
                SectionHeader {
                    visible: search.visible
                    text: qsTr("Or add to an existing contact")
                }
                SearchField {
                    id: search

                    objectName: "searchField"
                    width: parent.width
                    visible: root.contacts && root.contacts.contacts.length > 0
                    placeholderText: qsTr("Search contacts")
                    onTextChanged: root.query = text
                    S.EnterKey.iconSource: "image://theme/icon-m-enter-close"
                    S.EnterKey.onClicked: focus = false
                }
                S.Label {
                    objectName: "noMatches"
                    x: S.Theme.horizontalPageMargin
                    width: parent.width - 2 * x
                    visible: search.visible && list.count === 0
                    text: qsTr("No contacts match")
                    font.pixelSize: S.Theme.fontSizeSmall
                    color: S.Theme.secondaryHighlightColor
                }
            }
        }

        delegate: ListItem {
            id: person

            required property var modelData
            readonly property var numbers: Contact.phones(modelData).filter(e => e.value !== "")

            objectName: "personItem"
            contentHeight: S.Theme.itemSizeMedium
            Accessible.name: qsTr("Add to %1").arg(modelData.name || "")
            onClicked: root.addTo(modelData)

            Column {
                x: S.Theme.horizontalPageMargin
                width: parent.width - 2 * x
                anchors.verticalCenter: parent.verticalCenter

                S.Label {
                    width: parent.width
                    text: person.modelData.name || ""
                    truncationMode: S.TruncationMode.Fade
                    color: person.highlighted ? S.Theme.highlightColor : S.Theme.primaryColor
                }
                S.Label {
                    width: parent.width
                    visible: text !== ""
                    text: person.numbers.map(e => e.value).join(", ")
                    font.pixelSize: S.Theme.fontSizeExtraSmall
                    truncationMode: S.TruncationMode.Fade
                    color: person.highlighted ? S.Theme.secondaryHighlightColor : S.Theme.secondaryColor
                }
            }
        }

        S.VerticalScrollDecorator {}
    }

    component Choice: ListItem {
        id: choice

        property string icon
        property string text

        contentHeight: S.Theme.itemSizeSmall
        Accessible.name: text

        S.Icon {
            id: choiceIcon

            x: S.Theme.horizontalPageMargin
            anchors.verticalCenter: parent.verticalCenter
            source: choice.icon
            highlighted: choice.highlighted
        }
        S.Label {
            anchors {
                left: choiceIcon.right
                leftMargin: S.Theme.paddingLarge
                right: parent.right
                rightMargin: S.Theme.horizontalPageMargin
                verticalCenter: parent.verticalCenter
            }
            text: choice.text
            truncationMode: S.TruncationMode.Fade
            color: choice.highlighted ? S.Theme.highlightColor : S.Theme.primaryColor
        }
    }
}
