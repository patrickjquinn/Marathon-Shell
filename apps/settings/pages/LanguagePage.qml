pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0

Page {
    id: page

    // The language the system speaks now: the setting when it names a
    // shipped language, English otherwise — the same fallback resolve()
    // applies on the shell side.
    readonly property string current: {
        const code = Settings.language;
        return Settings.availableLanguages.some(l => l.code === code) ? code : "en";
    }

    SilicaListView {
        id: view

        objectName: "languageList"
        anchors.fill: parent
        model: Settings.availableLanguages

        header: PageHeader {
            width: view.width
            title: qsTr("Language")
        }

        delegate: ListItem {
            id: item

            required property var modelData
            readonly property bool selected: modelData.code === page.current

            objectName: "language-" + modelData.code
            contentHeight: Theme.itemSizeMedium
            Accessible.role: Accessible.RadioButton
            Accessible.name: modelData.nativeName
            Accessible.checked: selected
            onClicked: {
                Settings.language = modelData.code;
                pageStack.pop();
            }

            Column {
                anchors {
                    left: parent.left
                    leftMargin: Theme.horizontalPageMargin
                    right: tag.left
                    rightMargin: Theme.paddingMedium
                    verticalCenter: parent.verticalCenter
                }

                Label {
                    width: parent.width
                    text: item.modelData.nativeName
                    truncationMode: TruncationMode.Fade
                    color: item.selected || item.highlighted ? Theme.highlightColor : Theme.primaryColor
                }
                Label {
                    width: parent.width
                    text: item.modelData.englishName
                    visible: text !== item.modelData.nativeName
                    font.pixelSize: Theme.fontSizeExtraSmall
                    truncationMode: TruncationMode.Fade
                    color: item.selected || item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                }
            }
            Label {
                id: tag

                anchors {
                    right: parent.right
                    rightMargin: Theme.horizontalPageMargin
                    verticalCenter: parent.verticalCenter
                }
                visible: item.modelData.status === "preview"
                //: Marks a language whose translation is not finished
                text: qsTr("Preview")
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryHighlightColor
            }
        }
    }
}