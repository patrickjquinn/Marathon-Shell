pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Sailfish.Share 1.0
import Marathon.Silica 1.0
import MarathonOS.Files 1.0

// One folder: its folders, then its files. A tap opens a folder here, a text
// file in a preview and any other file in the app that takes it; press and
// hold to share, copy, move, rename or delete.
Page {
    id: page

    property alias folder: entries.folder
    property string title: folder.substring(folder.lastIndexOf("/") + 1)
    required property Shelf shelf

    readonly property var textTypes: ["application/json", "application/xml", "application/x-yaml", "application/toml", "application/x-sh", "application/javascript"]

    // A text file in the preview; anything else, or a file that turns out
    // not to be text, in the app that takes it.
    function open(item) {
        const text = item.mimeType.startsWith("text/") || textTypes.includes(item.mimeType) || item.mimeType === "application/octet-stream";
        const read = text ? entries.readText(item.path) : {
            "error": "not text"
        };
        if (read.error === undefined)
            pageStack.push(Qt.resolvedUrl("TextPage.qml"), {
                name: item.name,
                text: read.text,
                truncated: read.truncated
            });
        else
            Qt.openUrlExternally(item.url);
    }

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
                objectName: "paste"
                visible: page.shelf.paths.length > 0 && !page.shelf.transfer.busy
                text: page.shelf.moving ? qsTr("Move here") : qsTr("Paste")
                onClicked: page.report(page.shelf.paste(page.folder))
            }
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
                        folder: path,
                        shelf: page.shelf
                    });
                else
                    page.open(item);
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
                        objectName: "copyItem"
                        text: qsTr("Copy")
                        onClicked: page.shelf.put([item.path], false)
                    }
                    MenuItem {
                        objectName: "moveItem"
                        text: qsTr("Move")
                        onClicked: page.shelf.put([item.path], true)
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

    DockedPanel {
        objectName: "transferPanel"
        width: parent.width
        height: Theme.itemSizeLarge
        dock: Dock.Bottom
        open: page.shelf.transfer.busy

        ProgressBar {
            anchors {
                left: parent.left
                right: cancelButton.left
                verticalCenter: parent.verticalCenter
            }
            minimumValue: 0
            maximumValue: 1
            value: page.shelf.transfer.progress
            label: page.shelf.transfer.current
        }
        IconButton {
            id: cancelButton

            objectName: "cancelTransfer"
            anchors {
                right: parent.right
                rightMargin: Theme.horizontalPageMargin
                verticalCenter: parent.verticalCenter
            }
            icon.source: "image://theme/icon-m-clear"
            Accessible.name: qsTr("Stop")
            onClicked: page.shelf.transfer.cancel()
        }
    }
}
