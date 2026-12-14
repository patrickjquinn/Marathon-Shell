pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import "../SettingsLogic.js" as Logic

// qmllint disable required
// (qmllint cannot see a ListModel filled at run time give its delegates their index.)

Page {
    id: page

    property bool scanning: false
    // The controller keeps the password dialog's state; it is shown again after a failed attempt.
    readonly property bool dialogWanted: SettingsController.wifiDialogVisible && !SettingsController.wifiDialogConnecting
    readonly property var others: Network.availableNetworks.filter(n => !(Network.wifiConnected && n.ssid === Network.wifiSsid))
    // Rows keep their places while the page is open (Logic.syncKeys); each
    // shows its network's latest scan.
    readonly property var networkBySsid: Logic.byKey(page.others, "ssid")

    function syncNetworks() {
        Logic.syncKeys(networkOrder, Network.wifiEnabled ? page.others : [], "ssid");
    }

    onOthersChanged: page.syncNetworks()

    function scan() {
        scanning = true;
        scanTimeout.restart();
        Network.scanWifi();
    }

    function select(network) {
        if (network.known)
            SettingsController.connectSavedNetwork(network.ssid, network.strength, network.security || "Open", !!network.secured);
        else
            SettingsController.showWifiDialog(network.ssid, network.strength, network.security || "Open", !!network.secured);
    }

    function openNetwork(ssid) {
        pageStack.push(Qt.resolvedUrl("NetworkPage.qml"), {
            ssid: ssid
        });
    }

    function showDialog() {
        if (!dialogWanted || status !== PageStatus.Active)
            return;
        pageStack.push(Qt.resolvedUrl(SettingsController.wifiDialogHidden ? "HiddenNetworkDialog.qml" : "WiFiDialog.qml"));
    }

    onDialogWantedChanged: Qt.callLater(showDialog)
    onStatusChanged: Qt.callLater(showDialog)
    Component.onCompleted: {
        page.syncNetworks();
        if (Network.wifiAvailable && Network.wifiEnabled)
            scan();
    }

    ListModel {
        id: networkOrder
    }

    Timer {
        id: scanTimeout

        interval: 15000
        onTriggered: page.scanning = false
    }

    Connections {
        target: Network

        function onAvailableNetworksChanged() {
            page.scanning = false;
        }
        function onWifiEnabledChanged() {
            page.syncNetworks();
            if (Network.wifiEnabled)
                page.scan();
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        trackpadSelects: true

        PullDownMenu {
            busy: page.scanning

            MenuItem {
                objectName: "savedNetworksItem"
                text: qsTr("Saved networks")
                onClicked: pageStack.push(Qt.resolvedUrl("SavedNetworksPage.qml"))
            }
            MenuItem {
                objectName: "addNetworkItem"
                text: qsTr("Add network")
                enabled: Network.wifiEnabled
                onClicked: SettingsController.showHiddenNetworkDialog()
            }
            MenuItem {
                objectName: "scanItem"
                text: qsTr("Scan")
                enabled: Network.wifiEnabled && !page.scanning
                onClicked: page.scan()
            }
        }

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Wi-Fi")
            }
            TextSwitch {
                id: wifiSwitch

                // The state asked for, shown until Wi-Fi reaches it (10 s at most).
                property var pending: undefined

                objectName: "wifiSwitch"
                text: qsTr("Wi-Fi")
                description: Network.wifiEnabled ? qsTr("Connect to wireless networks") : qsTr("Turn on to see networks")
                automaticCheck: false
                enabled: Network.wifiAvailable
                checked: pending !== undefined ? pending : Network.wifiAvailable && Network.wifiEnabled
                busy: pending !== undefined
                onClicked: {
                    if (pending !== undefined)
                        return;
                    pending = !Network.wifiEnabled;
                    wifiTimeout.restart();
                    Network.toggleWifi();
                }

                Connections {
                    target: Network

                    function onWifiEnabledChanged() {
                        if (wifiSwitch.pending === Network.wifiEnabled) {
                            wifiSwitch.pending = undefined;
                            wifiTimeout.stop();
                        }
                    }
                }
                Timer {
                    id: wifiTimeout

                    interval: 10000
                    onTriggered: {
                        const on = wifiSwitch.pending;
                        wifiSwitch.pending = undefined;
                        Notices.show(on ? qsTr("Wi-Fi didn't turn on") : qsTr("Wi-Fi didn't turn off"));
                    }
                }
            }

            Row {
                x: Theme.horizontalPageMargin
                height: Theme.itemSizeSmall
                spacing: Theme.paddingMedium
                visible: SettingsController.wifiDialogConnecting

                BusyIndicator {
                    anchors.verticalCenter: parent.verticalCenter
                    size: BusyIndicatorSize.ExtraSmall
                    running: parent.visible
                }
                Label {
                    objectName: "connectingLabel"
                    anchors.verticalCenter: parent.verticalCenter
                    text: qsTr("Connecting to %1…").arg(SettingsController.wifiDialogSsid)
                    color: Theme.highlightColor
                }
            }

            SectionHeader {
                text: qsTr("Connected")
                visible: current.visible
            }
            ListItem {
                id: current

                // The network's sign-in page, behind a captive portal.
                readonly property bool portal: Network.connectivity === "portal"
                readonly property bool noInternet: Network.connectivity === "limited" || Network.connectivity === "none"

                objectName: "currentNetwork"
                visible: Network.wifiEnabled && Network.wifiConnected
                contentHeight: Theme.itemSizeMedium
                Accessible.name: qsTr("Connected to %1").arg(Network.wifiSsid)
                menu: Component {
                    ContextMenu {
                        MenuItem {
                            objectName: "signInItem"
                            visible: current.portal
                            text: qsTr("Sign in to network")
                            onClicked: Network.openPortal()
                        }
                        MenuItem {
                            objectName: "disconnectItem"
                            text: qsTr("Disconnect")
                            onClicked: Network.disconnectWifi()
                        }
                        MenuItem {
                            objectName: "forgetCurrentItem"
                            text: qsTr("Forget network")
                            onClicked: {
                                const ssid = Network.wifiSsid;
                                current.remorseDelete(() => Network.forgetNetwork(ssid));
                            }
                        }
                    }
                }
                onClicked: current.portal ? Network.openPortal() : page.openNetwork(Network.wifiSsid)

                Icon {
                    id: currentIcon

                    x: Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter
                    source: Logic.wlanIcon(Network.wifiSignalStrength)
                    color: Theme.highlightColor
                }
                Column {
                    anchors {
                        left: currentIcon.right
                        leftMargin: Theme.paddingLarge
                        right: parent.right
                        rightMargin: Theme.horizontalPageMargin
                        verticalCenter: parent.verticalCenter
                    }

                    Label {
                        width: parent.width
                        text: Network.wifiSsid || qsTr("Connected")
                        color: Theme.highlightColor
                        truncationMode: TruncationMode.Fade
                    }
                    Label {
                        width: parent.width
                        objectName: "currentStatus"
                        text: (current.portal ? qsTr("Sign-in required") : current.noInternet ? qsTr("Connected · No internet") : qsTr("Connected")) + " · " + Logic.signalText(Network.wifiSignalStrength)
                        font.pixelSize: Theme.fontSizeExtraSmall
                        color: Theme.secondaryHighlightColor
                    }
                }
            }

            SectionHeader {
                objectName: "availableHeader"
                text: qsTr("Available networks")
                visible: Network.wifiAvailable && Network.wifiEnabled
            }
            Repeater {
                objectName: "networks"
                model: networkOrder

                ListItem {
                    id: item

                    required property int index
                    // A row's network never changes; only its index does.
                    readonly property string ssid: (networkOrder.get(index) || {}).ssid || ""
                    readonly property var modelData: page.networkBySsid[item.ssid] || ({
                            ssid: item.ssid
                        })

                    objectName: "network-" + modelData.ssid
                    contentHeight: Theme.itemSizeMedium
                    menu: modelData.known ? forgetMenu : null
                    Accessible.name: modelData.ssid + ", " + Logic.networkSubtitle(modelData)
                    onClicked: page.select(modelData)

                    Component {
                        id: forgetMenu

                        ContextMenu {
                            MenuItem {
                                objectName: "detailsItem"
                                text: qsTr("Details")
                                onClicked: page.openNetwork(item.modelData.ssid)
                            }
                            MenuItem {
                                objectName: "forgetItem"
                                text: qsTr("Forget network")
                                onClicked: {
                                    const ssid = item.modelData.ssid;
                                    item.remorseDelete(() => Network.forgetNetwork(ssid));
                                }
                            }
                        }
                    }

                    Icon {
                        id: icon

                        x: Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        source: Logic.wlanIcon(item.modelData.strength)
                        color: item.highlighted ? Theme.highlightColor : Theme.primaryColor
                    }
                    Column {
                        anchors {
                            left: icon.right
                            leftMargin: Theme.paddingLarge
                            right: parent.right
                            rightMargin: Theme.horizontalPageMargin
                            verticalCenter: parent.verticalCenter
                        }

                        Label {
                            width: parent.width
                            text: item.modelData.ssid
                            truncationMode: TruncationMode.Fade
                            color: item.highlighted ? Theme.highlightColor : Theme.primaryColor
                        }
                        Label {
                            width: parent.width
                            text: Logic.networkSubtitle(item.modelData)
                            font.pixelSize: Theme.fontSizeExtraSmall
                            truncationMode: TruncationMode.Fade
                            color: item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                        }
                    }
                }
            }

            Row {
                x: Theme.horizontalPageMargin
                height: Theme.itemSizeSmall
                spacing: Theme.paddingMedium
                visible: Network.wifiEnabled && page.scanning && page.others.length === 0

                BusyIndicator {
                    anchors.verticalCenter: parent.verticalCenter
                    size: BusyIndicatorSize.ExtraSmall
                    running: parent.visible
                }
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    text: qsTr("Scanning for networks…")
                    color: Theme.secondaryHighlightColor
                }
            }
            InfoLabel {
                objectName: "noAdapter"
                topPadding: Theme.paddingLarge * 2
                visible: !Network.wifiAvailable
                text: qsTr("No Wi-Fi adapter found")
                font.pixelSize: Theme.fontSizeLarge
            }
            InfoLabel {
                objectName: "noNetworks"
                visible: Network.wifiAvailable && Network.wifiEnabled && !page.scanning && page.others.length === 0
                text: qsTr("No networks found")
                font.pixelSize: Theme.fontSizeLarge
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                visible: Network.wifiAvailable && Network.wifiEnabled && !page.scanning && page.others.length === 0
                text: qsTr("Move closer to a router, or pull down to scan again.")
                wrapMode: Text.Wrap
                horizontalAlignment: Text.AlignHCenter
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
            }
        }

        VerticalScrollDecorator {}
    }
}
