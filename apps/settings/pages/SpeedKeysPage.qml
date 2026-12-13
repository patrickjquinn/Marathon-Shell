pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0

// Letters that open apps (Settings.speedKeys, letter to app id): held on the
// home screen, or pressed with the convenience key (or Super) anywhere.
Page {
    id: page

    readonly property var apps: (Apps.getAllAppIds() || []).map(id => Apps.getApp(id)).concat(AndroidApps.apps || []).filter(a => a && a.name).sort((a, b) => a.name.localeCompare(b.name))
    readonly property var letters: Object.keys(Settings.speedKeys || {}).sort()

    // An app this list doesn't have (a Shipwright or desktop app): its id's
    // last part, "shipwright-pacific" as "Pacific".
    function nameOf(appId) {
        const app = apps.find(a => a.id === appId);
        if (app)
            return app.name;
        const last = appId.split(/[-.]/).pop();
        return last.charAt(0).toUpperCase() + last.slice(1);
    }

    function assign(letter, appId) {
        const keys = Object.assign({}, Settings.speedKeys);
        if (appId === "")
            delete keys[letter];
        else
            keys[letter] = appId;
        Settings.speedKeys = keys;
    }

    // Its app, chosen from the list.
    component AppPicker: Page {
        id: picker

        property string letter

        objectName: "speedKeyApps"

        SilicaListView {
            anchors.fill: parent
            header: PageHeader {
                title: qsTr("Open with %1").arg(picker.letter.toUpperCase())
            }
            model: page.apps
            delegate: ListItem {
                id: appItem

                required property var modelData

                objectName: "speedKeyApp-" + modelData.id
                contentHeight: Theme.itemSizeSmall
                onClicked: {
                    page.assign(picker.letter, modelData.id);
                    pageStack.pop(page);
                }

                Label {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter
                    text: appItem.modelData.name
                    truncationMode: TruncationMode.Fade
                    color: appItem.highlighted ? Theme.highlightColor : Theme.primaryColor
                }
            }
            VerticalScrollDecorator {}
        }
    }

    Component {
        id: appPicker

        AppPicker {}
    }

    // Press a key to assign: the letter pressed, then its app.
    Component {
        id: keyCapture

        Page {
            objectName: "speedKeyCapture"
            onStatusChanged: if (status === PageStatus.Active)
                keyArea.forceActiveFocus()

            Column {
                width: parent.width

                PageHeader {
                    title: qsTr("Assign a key")
                }
                Label {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * Theme.horizontalPageMargin
                    wrapMode: Text.Wrap
                    color: Theme.highlightColor
                    text: qsTr("Press a letter on the keyboard.")
                }
            }

            Item {
                id: keyArea

                objectName: "speedKeyCaptureArea"
                focus: true
                Keys.onPressed: event => {
                    const text = String(event.text || "").toLowerCase();
                    if (text.length !== 1 || !/[a-z]/.test(text))
                        return;
                    event.accepted = true;
                    pageStack.replace(appPicker, {
                        letter: text
                    });
                }
            }
        }
    }

    SilicaListView {
        id: view

        anchors.fill: parent
        model: page.letters

        PullDownMenu {
            MenuItem {
                objectName: "assignSpeedKey"
                text: qsTr("Assign a key")
                onClicked: pageStack.push(keyCapture)
            }
        }

        header: Column {
            width: view.width

            PageHeader {
                title: qsTr("Speed keys")
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                bottomPadding: Theme.paddingLarge
                text: (Power.speedKey === "assist" ? qsTr("Anywhere, press the convenience key and a letter together.") : qsTr("Anywhere, press Super and a letter on a keyboard.")) + " " + qsTr("On the home screen, hold the letter. A tap still starts a search.")
            }
        }

        delegate: ListItem {
            id: keyItem

            required property string modelData

            objectName: "speedKey-" + modelData
            contentHeight: Theme.itemSizeSmall
            onClicked: pageStack.push(appPicker, {
                letter: keyItem.modelData
            })
            menu: Component {
                ContextMenu {
                    MenuItem {
                        text: qsTr("Remove")
                        onClicked: page.assign(keyItem.modelData, "")
                    }
                }
            }

            Label {
                id: letterLabel

                x: Theme.horizontalPageMargin
                width: Theme.itemSizeExtraSmall
                anchors.verticalCenter: parent.verticalCenter
                text: keyItem.modelData.toUpperCase()
                font.pixelSize: Theme.fontSizeLarge
                color: keyItem.highlighted ? Theme.highlightColor : Theme.primaryColor
            }
            Label {
                anchors.left: letterLabel.right
                anchors.right: parent.right
                anchors.rightMargin: Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                text: page.nameOf(Settings.speedKeys[keyItem.modelData] || "")
                truncationMode: TruncationMode.Fade
                color: keyItem.highlighted ? Theme.highlightColor : Theme.secondaryColor
            }
        }

        ViewPlaceholder {
            enabled: view.count === 0
            text: qsTr("No speed keys")
            hintText: qsTr("Pull down to assign a key")
        }

        VerticalScrollDecorator {}
    }
}
