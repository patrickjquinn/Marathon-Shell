pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Sailfish.Share 1.0
import Marathon.Silica 1.0
import MarathonOS.Files 1.0

// One folder: its folders, then its files. A tap opens a folder here and a
// file in the app that takes it; press and hold to share, rename or delete.
Page {
    id: page

    property alias folder: entries.folder
    property string title: folder.substring(folder.lastIndexOf("/") + 1)

    function sortTitle(sort) {
        return sort === "modified" ? qsTr("Sort by date") : sort === "size" ? qsTr("Sort by size") : qsTr("Sort by name");
    }

    // What a FolderModel call answered: "" for done, else why not.
    function report(error) {
        if (error === "exists")
            Notices.show(qsTr("There's already something with that name"));
        else if (error !== "")
            Notices.show(error);
    }

    objectName: "folderPage"

    FolderModel {
        id: entries

        sort: "name"
    }

    ShareAction {
        id: share

        title: qsTr("Share file")
    }

    SilicaListView {
        id: view

        objectName: "folderView"
        anchors.fill: parent
        model: entries
        header: PageHeader {
            title: page.title
            description: page.folder
        }

        PullDownMenu {
            MenuItem {
                objectName: "newFolder"
                text: qsTr("New folder")
                onClicked: {
                    const dialog = pageStack.push(Qt.resolvedUrl("NameDialog.qml"), {
                        title: qsTr("New folder")
                    });
                    dialog.named.connect(name => page.report(entries.createFolder(name)));
                }
            }
            Repeater {
                model: ["name", "modified", "size"].filter(s => s !== entries.sort)

                MenuItem {
                    required property string modelData

                    objectName: "sort-" + modelData
                    text: page.sortTitle(modelData)
                    onClicked: entries.sort = modelData
                }
            }
        }

        delegate: ListItem {
            id: item

            required property string name
            required property string path
            required property string url
            required property bool isDir
            required property double size
            required property double modified
            required property string mimeType

            objectName: "entry-" + name
            width: view.width
            contentHeight: Theme.itemSizeMedium
            Accessible.name: name
            onClicked: {
                if (isDir)
                    pageStack.push(Qt.resolvedUrl("FolderPage.qml"), {
                        folder: path
                    });
                else
                    Qt.openUrlExternally(url);
            }
            menu: Component {
                ContextMenu {
                    MenuItem {
                        objectName: "shareItem"
                        visible: !item.isDir
                        text: qsTr("Share")
                        onClicked: {
                            share.mimeType = item.mimeType;
                            share.resources = [item.path];
                            share.trigger();
                        }
                    }
                    MenuItem {
                        objectName: "renameItem"
                        text: qsTr("Rename")
                        onClicked: {
                            const dialog = pageStack.push(Qt.resolvedUrl("NameDialog.qml"), {
                                title: qsTr("Rename"),
                                name: item.name
                            });
                            const path = item.path;
                            dialog.named.connect(name => page.report(entries.rename(path, name)));
                        }
                    }
                    MenuItem {
                        objectName: "deleteItem"
                        text: qsTr("Delete")
                        onClicked: {
                            const path = item.path;
                            item.remorseDelete(() => page.report(entries.remove([path])));
                        }
                    }
                }
            }

            Icon {
                id: entryIcon

                x: Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                source: Theme.iconForMimeType(item.mimeType)
                highlighted: item.highlighted
            }
            Column {
                anchors {
                    left: entryIcon.right
                    leftMargin: Theme.paddingLarge
                    right: parent.right
                    rightMargin: Theme.horizontalPageMargin
                    verticalCenter: parent.verticalCenter
                }

                Label {
                    width: parent.width
                    text: item.name
                    truncationMode: TruncationMode.Fade
                    color: item.highlighted ? Theme.highlightColor : Theme.primaryColor
                }
                Label {
                    width: parent.width
                    text: (item.isDir ? "" : Format.formatFileSize(item.size) + " · ") + Format.formatDate(new Date(item.modified), Formatter.DurationElapsed)
                    truncationMode: TruncationMode.Fade
                    font.pixelSize: Theme.fontSizeSmall
                    color: item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                }
            }
        }

        ViewPlaceholder {
            objectName: "emptyFolder"
            enabled: view.count === 0
            text: qsTr("No files")
            hintText: qsTr("Pull down to make a folder")
        }

        VerticalScrollDecorator {}
    }
}
