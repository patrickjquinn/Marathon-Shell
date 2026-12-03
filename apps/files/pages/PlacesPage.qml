pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import MarathonOS.Files 1.0

// The folders Files starts from: the media folders, then memory cards and
// USB drives while they are mounted; press and hold a drive to eject it.
Page {
    id: page

    property var places: []
    required property Shelf shelf

    function title(place) {
        switch (place.id) {
        case "downloads":
            return qsTr("Downloads");
        case "documents":
            return qsTr("Documents");
        case "pictures":
            return qsTr("Pictures");
        case "music":
            return qsTr("Music");
        case "videos":
            return qsTr("Videos");
        case "camera":
            return qsTr("Camera");
        }
        return place.id;
    }

    function icon(place) {
        if (place.removable)
            return "image://theme/icon-m-sd-card";
        return "image://theme/icon-m-" + ({
                "downloads": "downloads",
                "documents": "file-document",
                "pictures": "image",
                "music": "music",
                "videos": "video",
                "camera": "camera"
            })[place.id];
    }

    objectName: "placesPage"
    onStatusChanged: if (status === PageStatus.Activating)
        places = model.places()
    Component.onCompleted: places = model.places()

    FolderModel {
        id: model

        onEjected: (path, error) => {
            page.places = model.places();
            Notices.show(error === "" ? qsTr("Safe to remove") : error);
        }
    }

    SilicaListView {
        id: view

        anchors.fill: parent
        model: page.places
        header: PageHeader {
            title: qsTr("Files")
        }

        delegate: ListItem {
            id: item

            required property var modelData

            objectName: "place-" + modelData.id
            width: view.width
            contentHeight: Theme.itemSizeMedium
            Accessible.name: page.title(modelData)
            onClicked: pageStack.push(Qt.resolvedUrl("FolderPage.qml"), {
                folder: item.modelData.path,
                title: page.title(item.modelData),
                shelf: page.shelf
            })
            menu: item.modelData.removable ? ejectMenu : null

            Component {
                id: ejectMenu

                ContextMenu {
                    MenuItem {
                        objectName: "ejectPlace"
                        text: qsTr("Eject")
                        onClicked: model.eject(item.modelData.path)
                    }
                }
            }

            Icon {
                id: placeIcon

                x: Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                source: page.icon(item.modelData)
                highlighted: item.highlighted
            }
            Column {
                anchors {
                    left: placeIcon.right
                    leftMargin: Theme.paddingLarge
                    right: parent.right
                    rightMargin: Theme.horizontalPageMargin
                    verticalCenter: parent.verticalCenter
                }

                Label {
                    width: parent.width
                    text: page.title(item.modelData)
                    truncationMode: TruncationMode.Fade
                    color: item.highlighted ? Theme.highlightColor : Theme.primaryColor
                }
                Label {
                    width: parent.width
                    visible: item.modelData.removable
                    text: qsTr("Memory card or USB drive")
                    truncationMode: TruncationMode.Fade
                    font.pixelSize: Theme.fontSizeSmall
                    color: item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                }
            }
        }

        VerticalScrollDecorator {}
    }
}
