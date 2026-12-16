pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import MarathonOS.Settings 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    readonly property bool on: AdBlocking.mode !== "off"

    function allowSite() {
        const dialog = pageStack.push(Qt.resolvedUrl("AllowSiteDialog.qml"));
        dialog.accepted.connect(() => AdBlocking.allow(dialog.site.trim()));
    }

    onStatusChanged: if (status === PageStatus.Active)
        AdBlocking.refresh()

    Connections {
        target: AdBlocking

        function onFailed(error) {
            Notices.show(qsTr("Couldn't change ad blocking: %1").arg(error));
        }
        function onSiteAllowed(domain) {
            Notices.show(qsTr("%1 is allowed").arg(domain));
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        trackpadSelects: true

        PullDownMenu {
            visible: page.on

            MenuItem {
                objectName: "allowSiteItem"
                text: qsTr("Allow a site")
                onClicked: page.allowSite()
            }
            MenuItem {
                objectName: "updateListItem"
                text: qsTr("Update list now")
                enabled: !AdBlocking.updating
                onClicked: AdBlocking.update()
            }
        }

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Ad blocking")
                description: Logic.adBlockSummary(AdBlocking.mode, AdBlocking.domains, AdBlocking.updating)
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryHighlightColor
                text: qsTr("Stops ads, trackers and scam sites before they load, in every app on the phone, Android apps too.")
            }
            Item {
                width: 1
                height: Theme.paddingMedium
            }
            Repeater {
                model: Logic.adBlockModes

                TextSwitch {
                    required property var modelData

                    objectName: "adBlockMode-" + modelData.id
                    automaticCheck: false
                    checked: AdBlocking.mode === modelData.id
                    enabled: AdBlocking.available
                    text: modelData.title
                    description: modelData.description
                    onClicked: AdBlocking.setMode(modelData.id)
                }
            }

            Label {
                objectName: "adBlockProblem"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                visible: text !== ""
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.errorColor
                text: !AdBlocking.available ? qsTr("Ad blocking isn't available on this phone.") : page.on ? Logic.adBlockProblem(AdBlocking.problem, AdBlocking.domains) : ""
            }

            SectionHeader {
                visible: page.on
                text: qsTr("List")
            }
            DetailItem {
                objectName: "adBlockDomains"
                visible: page.on
                label: qsTr("Blocking")
                value: AdBlocking.updating && AdBlocking.domains === 0 ? qsTr("Downloading…") : qsTr("%1 sites").arg(AdBlocking.domains.toLocaleString(Qt.locale(), "f", 0))
            }
            DetailItem {
                objectName: "adBlockUpdated"
                visible: page.on
                label: qsTr("Updated")
                value: AdBlocking.updating ? qsTr("Updating…") : AdBlocking.updated > 0 ? Format.formatDate(new Date(AdBlocking.updated * 1000), Formatter.TimepointRelative) : qsTr("Never")
            }

            SectionHeader {
                visible: page.on
                text: qsTr("Allowed sites")
            }
            Repeater {
                model: page.on ? AdBlocking.allowed : []

                ListItem {
                    id: allowedItem

                    required property string modelData

                    objectName: "allowed-" + modelData
                    menu: ContextMenu {
                        MenuItem {
                            text: qsTr("Block again")
                            onClicked: AdBlocking.disallow(allowedItem.modelData)
                        }
                    }

                    Label {
                        x: Theme.horizontalPageMargin
                        width: parent.width - 2 * Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        text: allowedItem.modelData
                        truncationMode: TruncationMode.Fade
                    }
                }
            }
            BackgroundItem {
                objectName: "allowSiteButton"
                visible: page.on
                onClicked: page.allowSite()

                Label {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter
                    text: qsTr("Allow a site…")
                    color: Theme.highlightColor
                }
            }

            SectionHeader {
                visible: page.on && AdBlocking.recent.length > 0
                text: qsTr("Recently blocked")
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                visible: page.on && AdBlocking.recent.length > 0
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryColor
                text: qsTr("If a site or app stops working, allow what it was blocked on.")
            }
            Repeater {
                model: page.on ? AdBlocking.recent : []

                ListItem {
                    id: recentItem

                    required property string modelData

                    objectName: "recent-" + modelData
                    menu: ContextMenu {
                        MenuItem {
                            text: qsTr("Allow")
                            onClicked: AdBlocking.allow(recentItem.modelData)
                        }
                    }

                    Label {
                        x: Theme.horizontalPageMargin
                        width: parent.width - 2 * Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        text: recentItem.modelData
                        font.pixelSize: Theme.fontSizeSmall
                        color: recentItem.highlighted ? Theme.highlightColor : Theme.secondaryColor
                        truncationMode: TruncationMode.Fade
                    }
                }
            }

            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                topPadding: Theme.paddingLarge
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeExtraSmall
                color: Theme.secondaryColor
                text: qsTr("Lists by HaGeZi, licensed GPL-3.0. They refresh every few days on Wi-Fi.")
            }
        }

        VerticalScrollDecorator {}
    }
}
