pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import "../KeyRemap.js" as KeyRemap

// Keys given another key's job, an app or a shell action (Settings.keyRemaps).
// The compositor captures the key pressed, so the phone's own keys (back,
// call, the trackpad's press) can be chosen too.
Page {
    id: page

    readonly property var apps: (Apps.getAllAppIds() || []).map(id => Apps.getApp(id)).concat(AndroidApps.apps || []).filter(a => a && a.name).sort((a, b) => a.name.localeCompare(b.name))
    readonly property var codes: KeyRemap.codes(Settings.keyRemaps)
    // The widest key on the left, so every arrow lines up.
    readonly property real fromWidth: codes.reduce((w, code) => Math.max(w, capFont.advanceWidth(KeyRemap.keyName(code))), 0) + 2 * Theme.paddingMedium

    function nameOf(appId) {
        const app = apps.find(a => a.id === appId);
        if (app)
            return app.name;
        const last = appId.split(/[-.]/).pop();
        return last.charAt(0).toUpperCase() + last.slice(1);
    }

    function assign(code, target) {
        Settings.keyRemaps = KeyRemap.assigned(Settings.keyRemaps, code, target);
    }

    FontMetrics {
        id: capFont

        font.pixelSize: Theme.fontSizeSmall
    }

    // A key as its cap: "Sym", "Esc", "Q".
    component Keycap: Rectangle {
        id: cap

        property alias text: capLabel.text
        property bool highlighted
        property bool large

        implicitHeight: large ? Theme.itemSizeLarge : Theme.itemSizeExtraSmall * 0.7
        implicitWidth: Math.max(implicitHeight, capLabel.implicitWidth + 2 * (large ? Theme.paddingLarge : Theme.paddingMedium))
        radius: large ? Theme.paddingMedium : Theme.paddingSmall
        color: Theme.rgba(cap.highlighted ? Theme.highlightBackgroundColor : Theme.primaryColor, cap.highlighted ? 0.25 : 0.08)
        border.width: 1
        border.color: Theme.rgba(cap.highlighted ? Theme.highlightColor : Theme.primaryColor, 0.35)

        Label {
            id: capLabel

            anchors.centerIn: parent
            font.pixelSize: cap.large ? Theme.fontSizeExtraLarge : Theme.fontSizeSmall
            color: cap.highlighted ? Theme.highlightColor : Theme.primaryColor
        }
    }

    // The key pressed next, taken by the compositor before anything else
    // sees it: the key to remap, or (forCode set) the key it becomes.
    Component {
        id: capture

        Page {
            id: capturePage

            property int forCode: -1
            property int pressedCode: -1
            readonly property bool capturing: status === PageStatus.Active && Application.state === Qt.ApplicationActive

            objectName: "keyRemapCapture"
            onCapturingChanged: Settings.keyCapture = capturing
            Component.onDestruction: if (capturing)
                Settings.keyCapture = false

            Connections {
                target: Settings
                function onKeyCaptured(code) {
                    if (capturePage.status !== PageStatus.Active || code === capturePage.forCode)
                        return;
                    capturePage.pressedCode = code;
                    if (capturePage.forCode < 0) {
                        pageStack.replace(targets, {
                            code: code
                        });
                    } else {
                        page.assign(capturePage.forCode, "key:" + code);
                        pageStack.pop(page);
                    }
                }
            }

            PageHeader {
                id: captureHeader

                title: capturePage.forCode < 0 ? qsTr("Remap a key") : qsTr("Remap %1").arg(KeyRemap.keyName(capturePage.forCode))
            }

            Column {
                anchors.centerIn: parent
                anchors.verticalCenterOffset: -captureHeader.height / 2
                width: parent.width - 2 * Theme.horizontalPageMargin
                spacing: Theme.paddingLarge

                Keycap {
                    anchors.horizontalCenter: parent.horizontalCenter
                    large: true
                    highlighted: true
                    text: capturePage.pressedCode < 0 ? "" : KeyRemap.keyName(capturePage.pressedCode)

                    SequentialAnimation on opacity {
                        running: capturePage.capturing && capturePage.pressedCode < 0 && !Theme.reduceMotion
                        loops: Animation.Infinite
                        NumberAnimation {
                            to: 0.4
                            duration: 700
                            easing.type: Easing.InOutQuad
                        }
                        NumberAnimation {
                            to: 1
                            duration: 700
                            easing.type: Easing.InOutQuad
                        }
                    }
                }
                Label {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.fontSizeLarge
                    color: Theme.highlightColor
                    text: capturePage.forCode < 0 ? qsTr("Press the key to change") : qsTr("Press the key it should be")
                }
                Label {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.fontSizeSmall
                    color: Theme.secondaryColor
                    text: qsTr("The power and volume keys keep their own jobs.")
                }
            }
        }
    }

    // What a key does: an action, an app, or another key.
    Component {
        id: targets

        Page {
            id: targetPage

            property int code
            readonly property string current: (Settings.keyRemaps || {})[String(code)] || ""
            readonly property var entries: {
                const out = [];
                if (current !== "")
                    out.push({
                        section: "",
                        value: "",
                        name: qsTr("Its own job")
                    });
                for (const action of KeyRemap.actions())
                    out.push({
                        section: qsTr("Actions"),
                        value: "action:" + action.id,
                        name: action.name
                    });
                out.push({
                    section: qsTr("Apps"),
                    value: current.startsWith("app:") ? current : "app",
                    name: current.startsWith("app:") ? KeyRemap.targetName(current, page.nameOf) : qsTr("Open an app…")
                });
                for (const key of KeyRemap.keys)
                    if (key !== code)
                        out.push({
                            section: qsTr("Keys"),
                            value: "key:" + key,
                            name: KeyRemap.keyName(key),
                            keycap: true
                        });
                const other = current.startsWith("key:") && KeyRemap.keys.indexOf(Number(current.slice(4))) < 0;
                out.push({
                    section: qsTr("Keys"),
                    value: other ? current : "press",
                    name: other ? KeyRemap.keyName(current.slice(4)) : qsTr("Press another key…"),
                    keycap: other
                });
                return out;
            }

            objectName: "keyRemapTargets"

            SilicaListView {
                id: targetList

                objectName: "keyRemapTargetList"
                anchors.fill: parent
                Component.onCompleted: {
                    const chosen = targetPage.entries.findIndex(e => e.value === targetPage.current);
                    if (chosen > 0)
                        positionViewAtIndex(chosen, ListView.Center);
                }
                model: targetPage.entries
                header: PageHeader {
                    title: qsTr("%1 key").arg(KeyRemap.keyName(targetPage.code))
                    description: qsTr("Choose what it does")
                }
                section.property: "section"
                section.delegate: SectionHeader {
                    required property string section

                    text: section
                }
                delegate: ListItem {
                    id: entry

                    required property var modelData
                    readonly property bool chosen: modelData.value === targetPage.current

                    objectName: "keyRemapTarget-" + (modelData.value || "none")
                    contentHeight: Theme.itemSizeSmall
                    onClicked: {
                        if (modelData.value === "app") {
                            pageStack.push(appPicker, {
                                code: targetPage.code
                            });
                        } else if (modelData.value === "press") {
                            pageStack.push(capture, {
                                forCode: targetPage.code
                            });
                        } else {
                            page.assign(targetPage.code, modelData.value);
                            pageStack.pop(page);
                        }
                    }

                    Keycap {
                        visible: entry.modelData.keycap === true
                        x: Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.modelData.name
                        highlighted: entry.chosen || entry.highlighted
                    }
                    Label {
                        visible: entry.modelData.keycap !== true
                        x: Theme.horizontalPageMargin
                        width: parent.width - 2 * Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.modelData.name
                        truncationMode: TruncationMode.Fade
                        color: entry.chosen || entry.highlighted ? Theme.highlightColor : Theme.primaryColor
                    }
                }
                VerticalScrollDecorator {}
            }
        }
    }

    Component {
        id: appPicker

        Page {
            id: appPage

            property int code

            objectName: "keyRemapApps"

            SilicaListView {
                anchors.fill: parent
                header: PageHeader {
                    title: qsTr("%1 opens").arg(KeyRemap.keyName(appPage.code))
                }
                model: page.apps
                delegate: ListItem {
                    id: appItem

                    required property var modelData

                    objectName: "keyRemapApp-" + modelData.id
                    contentHeight: Theme.itemSizeSmall
                    onClicked: {
                        page.assign(appPage.code, "app:" + modelData.id);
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
    }

    RemorsePopup {
        id: resetRemorse
    }

    SilicaListView {
        id: view

        anchors.fill: parent
        model: page.codes

        PullDownMenu {
            MenuItem {
                objectName: "resetKeyRemaps"
                visible: view.count > 0
                text: qsTr("Reset all keys")
                onClicked: resetRemorse.execute(qsTr("Resetting all keys"), () => {
                    Settings.keyRemaps = {};
                })
            }
            MenuItem {
                objectName: "addKeyRemap"
                text: qsTr("Remap a key")
                onClicked: pageStack.push(capture)
            }
        }

        header: Column {
            width: view.width

            PageHeader {
                title: qsTr("Key remapping")
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                bottomPadding: Theme.paddingLarge
                text: qsTr("Give a key another key's job, an app or an action. On the lock screen every key keeps its usual job.")
            }
        }

        delegate: ListItem {
            id: remapItem

            required property int modelData
            readonly property string target: (Settings.keyRemaps || {})[String(modelData)] || ""

            objectName: "keyRemap-" + modelData
            contentHeight: Theme.itemSizeSmall
            onClicked: pageStack.push(targets, {
                code: remapItem.modelData
            })
            menu: Component {
                ContextMenu {
                    MenuItem {
                        text: qsTr("Remove")
                        onClicked: remapItem.remorseDelete(() => page.assign(remapItem.modelData, ""))
                    }
                }
            }

            Row {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                spacing: Theme.paddingMedium

                Item {
                    id: fromCap

                    width: Math.max(page.fromWidth, fromKey.implicitWidth)
                    height: fromKey.height
                    anchors.verticalCenter: parent.verticalCenter

                    Keycap {
                        id: fromKey

                        text: KeyRemap.keyName(remapItem.modelData)
                        highlighted: remapItem.highlighted
                    }
                }
                Label {
                    id: arrow

                    anchors.verticalCenter: parent.verticalCenter
                    text: "→"
                    color: Theme.secondaryColor
                }
                Keycap {
                    visible: remapItem.target.startsWith("key:")
                    anchors.verticalCenter: parent.verticalCenter
                    text: KeyRemap.targetName(remapItem.target, page.nameOf)
                    highlighted: remapItem.highlighted
                }
                Label {
                    visible: !remapItem.target.startsWith("key:")
                    width: parent.width - fromCap.width - arrow.width - 2 * parent.spacing
                    anchors.verticalCenter: parent.verticalCenter
                    text: KeyRemap.targetName(remapItem.target, page.nameOf)
                    truncationMode: TruncationMode.Fade
                    color: remapItem.highlighted ? Theme.highlightColor : Theme.primaryColor
                }
            }
        }

        ViewPlaceholder {
            enabled: view.count === 0
            text: qsTr("No keys remapped")
            hintText: qsTr("Pull down to remap a key")
        }

        VerticalScrollDecorator {}
    }
}
