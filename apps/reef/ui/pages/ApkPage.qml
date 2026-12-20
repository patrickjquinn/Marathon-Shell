// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

// An Android app from a file (a download, a file manager): what it is and
// may use, as Android reads it, then Install and Open, as Android's own
// package installer asks.

pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Shipwright.Reef 1.0
import "../components"
import "../components/Texts.js" as Texts

Page {
    id: page

    property string path
    readonly property var apk: {
        void Reef.revision;
        return Reef.apkDetails();
    }
    readonly property bool loading: apk.path !== page.path || apk.loading === true
    readonly property string job: apk.jobState || ""
    readonly property bool working: job === "pending" || job === "installing"
    readonly property bool installed: job === "done"
    readonly property bool update: (apk.installedVersionName || "") !== ""
    readonly property var abilities: (apk.permissions || []).map(function (p) {
        return "perm:" + p;
    }).filter(function (k) {
        return Texts.ability(k).length > 0;
    })

    objectName: "apkPage"

    Component.onCompleted: Reef.inspectApk(page.path)

    // Install polls the handler as Reef's other jobs do.
    Timer {
        interval: 1000
        repeat: true
        running: page.working
        onTriggered: Reef.pollHandler()
    }

    BusyLabel {
        running: page.loading
        text: qsTr("Reading the app")
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge * 2
        visible: !page.loading

        Column {
            id: column

            width: page.width

            PageHeader {
                title: page.update ? qsTr("Update app") : qsTr("Install app")
            }

            Item {
                width: parent.width
                height: Math.max(icon.height, heading.height) + Theme.paddingLarge

                AppIcon {
                    id: icon

                    anchors.left: parent.left
                    anchors.leftMargin: Theme.horizontalPageMargin
                    title: page.apk.name || ""
                    size: Theme.iconSizeExtraLarge

                    Image {
                        anchors.fill: parent
                        source: page.apk.icon || ""
                        sourceSize.width: width
                        sourceSize.height: height
                        fillMode: Image.PreserveAspectFit
                    }
                }

                Column {
                    id: heading

                    anchors.left: icon.right
                    anchors.leftMargin: Theme.paddingLarge
                    anchors.right: parent.right
                    anchors.rightMargin: Theme.horizontalPageMargin
                    anchors.verticalCenter: icon.verticalCenter

                    Label {
                        objectName: "apkName"
                        width: parent.width
                        text: page.apk.name || page.path.split("/").pop()
                        color: Theme.highlightColor
                        font.pixelSize: Theme.fontSizeExtraLarge
                        font.family: Theme.fontFamilyHeading
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                    }
                    Label {
                        width: parent.width
                        text: page.apk.pkg || ""
                        color: Theme.secondaryHighlightColor
                        font.pixelSize: Theme.fontSizeExtraSmall
                        truncationMode: TruncationMode.Fade
                    }
                }
            }

            // Why Android won't take it.
            Label {
                objectName: "apkMessage"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                visible: page.apk.ok !== true || page.job === "failed"
                text: page.job === "failed" ? Texts.message(page.apk.jobError || "") : Texts.message(page.apk.message || "") || qsTr("Android can't read this file as an app.")
                wrapMode: Text.Wrap
                color: Theme.highlightColor
                font.pixelSize: Theme.fontSizeSmall
                bottomPadding: Theme.paddingLarge
            }

            Item {
                width: parent.width
                visible: page.apk.ok === true
                height: (page.working ? bar.height : button.height) + Theme.paddingLarge

                Button {
                    id: button

                    objectName: "apkButton"
                    anchors.horizontalCenter: parent.horizontalCenter
                    visible: !page.working
                    preferredWidth: Theme.buttonWidthLarge
                    text: page.installed ? qsTr("Open") : page.update ? qsTr("Update") : qsTr("Install")
                    onClicked: page.installed ? Reef.openApk() : Reef.installApk()
                }
                ProgressBar {
                    id: bar

                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * Theme.horizontalPageMargin
                    visible: page.working
                    indeterminate: (page.apk.jobPercent || -1) < 0
                    minimumValue: 0
                    maximumValue: 100
                    value: Math.max(0, page.apk.jobPercent || 0)
                    label: page.job === "pending" ? qsTr("Waiting") : qsTr("Installing")
                }
            }

            SectionHeader {
                visible: page.apk.ok === true
                text: qsTr("Permissions")
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                visible: page.apk.ok === true && page.abilities.length === 0
                text: qsTr("Asks for no permissions that need your say.")
                wrapMode: Text.Wrap
                color: Theme.secondaryHighlightColor
                font.pixelSize: Theme.fontSizeSmall
            }
            Repeater {
                model: page.apk.ok === true ? page.abilities : []

                Label {
                    required property string modelData

                    x: Theme.horizontalPageMargin
                    width: page.width - 2 * Theme.horizontalPageMargin
                    text: Texts.ability(modelData)
                    wrapMode: Text.Wrap
                    color: Theme.highlightColor
                    font.pixelSize: Theme.fontSizeSmall
                    bottomPadding: Theme.paddingSmall
                }
            }

            SectionHeader {
                visible: page.apk.ok === true
                text: qsTr("Information")
            }
            DetailItem {
                visible: page.apk.ok === true
                label: qsTr("Version")
                value: page.apk.versionName || ""
            }
            DetailItem {
                visible: page.update
                label: qsTr("Installed")
                value: page.apk.installedVersionName || ""
            }
            DetailItem {
                visible: (page.apk.size || -1) > 0
                label: qsTr("Size")
                value: Format.formatFileSize(page.apk.size || 0)
            }
            DetailItem {
                label: qsTr("File")
                value: page.path.split("/").pop()
            }
        }

        VerticalScrollDecorator {}
    }
}
