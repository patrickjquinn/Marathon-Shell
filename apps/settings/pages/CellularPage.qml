pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    readonly property bool ready: Modem.available && Modem.simPresent
    readonly property bool connected: Modem.dataConnected
    readonly property bool modemMissing: Modem.firmwareMissing.indexOf("modem") >= 0

    function editNumber() {
        const dialog = pageStack.push(Qt.resolvedUrl("OwnNumberDialog.qml"), {
            number: OwnNumber.number
        });
        dialog.accepted.connect(() => OwnNumber.save(dialog.number.trim()));
    }

    onStatusChanged: if (status === PageStatus.Active && ready) {
        Modem.loadApn();
        Modem.loadCallWaiting();
    }
    onConnectedChanged: if (ready)
        Modem.loadApn()

    Connections {
        target: OwnNumber

        function onSaved(kept) {
            Notices.show(kept === "sim" ? qsTr("Number saved on the SIM") : kept === "phone" ? qsTr("Number saved on this phone. The SIM wouldn't store it.") : qsTr("Number removed"));
        }
        function onFailed(error) {
            Notices.show(qsTr("Couldn't save the number: %1").arg(error));
        }
    }

    Connections {
        target: Modem

        function onCallWaitingFailed() {
            Notices.show(qsTr("The network didn't allow that."));
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        trackpadSelects: true

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Mobile network")
            }
            Label {
                objectName: "imsMissing"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                bottomPadding: Theme.paddingLarge
                visible: page.ready && Modem.firmwareMissing.indexOf("ims") >= 0
                text: qsTr("Texts and VoLTE calls are unavailable: this phone's modem software is missing.")
                wrapMode: Text.Wrap
                color: Theme.highlightColor
            }
            TextSwitch {
                objectName: "dataSwitch"
                visible: page.ready
                text: qsTr("Mobile data")
                description: Modem.dataFailed ? qsTr("Couldn't connect. Tap to try again.") : qsTr("Use the mobile network for internet")
                automaticCheck: false
                checked: Modem.dataEnabled
                onClicked: Modem.dataEnabled ? Modem.disableData() : Modem.enableData()
            }
            TextSwitch {
                objectName: "roamingSwitch"
                visible: page.ready
                text: qsTr("Data roaming")
                description: qsTr("Use mobile data on other operators' networks, such as abroad. Charges may apply.")
                automaticCheck: false
                checked: Modem.dataRoamingAllowed
                onClicked: Modem.setDataRoamingAllowed(!Modem.dataRoamingAllowed)
            }
            TextSwitch {
                objectName: "callWaitingSwitch"
                visible: page.ready && Modem.callWaitingKnown
                text: qsTr("Call waiting")
                description: qsTr("Hear about a second call while you're on one. Your operator keeps this setting.")
                automaticCheck: false
                busy: Modem.callWaitingBusy
                checked: Modem.callWaiting
                onClicked: if (!busy)
                    Modem.setCallWaiting(!Modem.callWaiting)
            }
            ComboBox {
                objectName: "modeCombo"
                width: parent.width
                visible: page.ready && Modem.supportedModes.length > 1
                label: qsTr("Network mode")
                Binding on currentIndex {
                    value: Modem.supportedModes.indexOf(Modem.allowedModes)
                }
                menu: ContextMenu {
                    Repeater {
                        model: Modem.supportedModes

                        MenuItem {
                            required property int modelData

                            text: Logic.networkModeTitle(modelData)
                            onClicked: Modem.setAllowedModes(modelData)
                        }
                    }
                }
            }
            ListItem {
                id: numberEntry

                readonly property string subtitle: OwnNumber.text !== "" ? OwnNumber.text : qsTr("Not known. Tap to add it.")

                objectName: "numberEntry"
                visible: page.ready
                contentHeight: Theme.itemSizeMedium
                Accessible.name: qsTr("My number") + ", " + subtitle
                onClicked: page.editNumber()

                Column {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter

                    Label {
                        width: parent.width
                        text: qsTr("My number")
                        color: numberEntry.highlighted ? Theme.highlightColor : Theme.primaryColor
                    }
                    Label {
                        width: parent.width
                        text: numberEntry.subtitle
                        truncationMode: TruncationMode.Fade
                        font.pixelSize: Theme.fontSizeExtraSmall
                        color: numberEntry.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                    }
                }
            }
            ListItem {
                id: apnEntry

                readonly property string subtitle: Modem.customApn !== "" ? Modem.customApn : Modem.apn !== "" ? qsTr("%1 (automatic)").arg(Modem.apn) : qsTr("Automatic")

                objectName: "apnEntry"
                visible: page.ready
                contentHeight: Theme.itemSizeMedium
                Accessible.name: qsTr("Access point (APN)") + ", " + subtitle
                onClicked: pageStack.push(Qt.resolvedUrl("ApnPage.qml"))

                Column {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter

                    Label {
                        width: parent.width
                        text: qsTr("Access point (APN)")
                        color: apnEntry.highlighted ? Theme.highlightColor : Theme.primaryColor
                    }
                    Label {
                        width: parent.width
                        text: apnEntry.subtitle
                        truncationMode: TruncationMode.Fade
                        font.pixelSize: Theme.fontSizeExtraSmall
                        color: apnEntry.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                    }
                }
            }
            ListItem {
                id: mmsEntry

                readonly property string subtitle: !MmsSettings.available ? qsTr("Not available") : Logic.mmsValue(MmsSettings.apn) !== "" ? Logic.mmsValue(MmsSettings.apn) : qsTr("Not set")

                objectName: "mmsEntry"
                visible: page.ready
                contentHeight: Theme.itemSizeMedium
                Accessible.name: qsTr("MMS") + ", " + subtitle
                onClicked: pageStack.push(Qt.resolvedUrl("MmsPage.qml"))

                Column {
                    x: Theme.horizontalPageMargin
                    width: parent.width - 2 * Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter

                    Label {
                        width: parent.width
                        text: qsTr("MMS")
                        color: mmsEntry.highlighted ? Theme.highlightColor : Theme.primaryColor
                    }
                    Label {
                        width: parent.width
                        text: mmsEntry.subtitle
                        truncationMode: TruncationMode.Fade
                        font.pixelSize: Theme.fontSizeExtraSmall
                        color: mmsEntry.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
                    }
                }
            }

            SectionHeader {
                text: qsTr("Status")
                visible: page.ready
            }
            DetailItem {
                objectName: "operatorItem"
                visible: page.ready
                label: qsTr("Operator")
                value: Modem.registered && Modem.operatorName !== "" ? Modem.operatorName : qsTr("No service")
            }
            DetailItem {
                objectName: "networkItem"
                visible: page.ready && Modem.registered && Modem.networkType !== "" && Modem.networkType !== "Unknown"
                label: qsTr("Network")
                value: Modem.networkType
            }
            DetailItem {
                objectName: "signalItem"
                visible: page.ready && Modem.registered
                label: qsTr("Signal")
                value: Logic.signalQuality(Modem.signalStrength)
            }
            DetailItem {
                objectName: "roamingItem"
                visible: page.ready && Modem.registered
                label: qsTr("Roaming")
                value: Modem.roaming ? qsTr("Roaming") : qsTr("Home network")
            }
        }

        ViewPlaceholder {
            objectName: "placeholder"
            enabled: !page.ready
            text: page.modemMissing ? qsTr("No mobile network") : !Modem.available ? qsTr("No modem found") : qsTr("No SIM card")
            hintText: page.modemMissing ? qsTr("This phone's modem software is missing") : !Modem.available ? qsTr("This device has no mobile modem, or it is switched off") : qsTr("Insert a SIM card to use the mobile network")
        }

        VerticalScrollDecorator {}
    }
}
