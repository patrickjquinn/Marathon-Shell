pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    property var app
    property string query: ""
    readonly property var results: present(Logic.search(query))
    readonly property bool searching: query.trim() !== ""
    // Only present once the app runner shares the shell's wallpaper list.
    readonly property var wallpapers: typeof Wallpapers !== "undefined" ? Wallpapers : null

    // The native name of the language the system speaks; English when the
    // setting is unset, which is what resolve() falls back to.
    function languageName(code) {
        const wanted = code || "en";
        const found = Settings.availableLanguages.find(l => l.code === wanted);
        return found ? found.nativeName : "English";
    }

    // No mobile network entry on devices without a modem, no erasing
    // where the image can't erase itself, no Android apps without Android,
    // no developer tools without SSH and no assistant key without the key.
    function present(entries) {
        return entries.filter(e => (e.page !== "cellular" || Modem.available) && (e.page !== "erase" || Security.canEraseAllContent) && (e.page !== "android" || AndroidApps.available) && (e.page !== "developer" || Security.remoteConnection !== "unavailable") && (e.page !== "assistkey" || Power.hasAssistKey) && (e.page !== "privacyswitch" || Power.hasPrivacySwitch) && (e.page !== "nfc" || Power.hasNfc) && (e.page !== "trackpad" || Power.hasTrackpad));
    }

    function summary(name) {
        switch (name) {
        case "wifi":
            return !Network.wifiAvailable ? "" : Logic.wifiSummary(Network.wifiEnabled, Network.wifiConnected, Network.wifiSsid);
        case "bluetooth":
            return Logic.bluetoothSummary(Bluetooth.enabled, Bluetooth.pairedDevices);
        case "cellular":
            return !Modem.available ? "" : !Modem.simPresent ? qsTr("No SIM card") : Modem.registered && Modem.operatorName !== "" ? Modem.operatorName : qsTr("No service");
        case "display":
            return qsTr("Brightness %1%").arg(Logic.percent(Display.brightness));
        case "ambience":
            {
                const current = page.wallpapers ? page.wallpapers.wallpapers.find(w => w.path === Settings.wallpaperPath) : undefined;
                return current ? current.name : "";
            }
        case "sound":
            return Audio.muted ? qsTr("Muted") : qsTr("Volume %1%").arg(Logic.percent(Audio.volume));
        case "datetime":
            return Logic.zoneCity(Settings.timeZone);
        case "language":
            return page.languageName(Settings.language);
        case "battery":
            return Logic.batterySummary(Power.batteryLevel, Power.isCharging);
        case "storage":
            return storage.totalSpace > 0 ? qsTr("%1 free").arg(storage.availableSpaceString) : "";
        case "security":
            return (Security.hasQuickPIN ? qsTr("PIN set") : qsTr("No PIN")) + (Security.fingerprintAvailable ? " · " + qsTr("Fingerprint") : "");
        case "hiddenapps":
            return Settings.hiddenApps.length > 0 ? qsTr("%n hidden", "", Settings.hiddenApps.length) : "";
        case "appsort":
            return Settings.appGridColumns > 0 ? qsTr("%n columns", "", Settings.appGridColumns) : qsTr("Automatic");
        case "updates":
            return Updates.updateAvailable ? qsTr("Update available") : "";
        case "android":
            return Logic.androidState((AndroidApps.runtime || {}).state) + " · " + qsTr("%n apps", "", AndroidApps.apps.length);
        case "developer":
            return Security.remoteConnection === "on" ? qsTr("Remote connection on") : "";
        case "trackpad":
            return Logic.trackpadModeTitle(Settings.trackpadMode);
        case "assistkey":
            return Logic.assistKeyActionTitle(Logic.assistKeyAction(Settings.assistKeyPress, Settings.pilotEnabled)) + " · " + Logic.assistKeyActionTitle(Logic.assistKeyAction(Settings.assistKeyHold, Settings.pilotEnabled));
        case "privacyswitch":
            return Logic.privacySwitchSummary(Settings.privacySwitch);
        case "adblock":
            return AdBlocking.available ? Logic.adBlockSummary(AdBlocking.mode, AdBlocking.domains, AdBlocking.updating) : "";
        case "nfc":
            return Settings.nfcEnabled ? qsTr("On") : qsTr("Off");
        case "pilot":
            return Settings.pilotEnabled ? qsTr("On") : qsTr("Off");
        }
        return "";
    }

    function open(entry) {
        if (entry.app)
            Navigation.launchApp(entry.app);
        else
            page.app.openPage(entry.page);
    }

    function setDoNotDisturb(on) {
        Settings.dndEnabled = on;
        Audio.setDoNotDisturb(on);
    }

    StorageInfo {
        id: storage
    }

    component EntryItem: ListItem {
        id: item

        required property var modelData
        readonly property string value: page.summary(modelData.page)

        objectName: "entry-" + (modelData.page || modelData.app)
        contentHeight: Theme.itemSizeMedium
        Accessible.name: value !== "" ? modelData.title + ", " + value : modelData.title
        onClicked: page.open(modelData)

        Icon {
            id: icon

            x: Theme.horizontalPageMargin
            anchors.verticalCenter: parent.verticalCenter
            source: item.modelData.icon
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
                text: item.modelData.title
                truncationMode: TruncationMode.Fade
                color: item.highlighted ? Theme.highlightColor : Theme.primaryColor
            }
            Label {
                width: parent.width
                visible: text !== ""
                text: item.modelData.section !== undefined ? item.modelData.section : item.value
                font.pixelSize: Theme.fontSizeExtraSmall
                truncationMode: TruncationMode.Fade
                color: item.highlighted ? Theme.secondaryHighlightColor : Theme.secondaryColor
            }
        }
    }

    // Page children can't hold focus: the flickable takes it so typing reaches the search.
    onStatusChanged: if (status === PageStatus.Active && !searchField.activeFocus)
        flickable.forceActiveFocus()

    SilicaFlickable {
        id: flickable

        objectName: "mainFlickable"
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        focus: true
        trackpadSelects: true
        Keys.onPressed: function (event) {
            if (event.key === Qt.Key_Escape && page.searching) {
                searchField.text = "";
                flickable.forceActiveFocus();
            } else if (!searchField.activeFocus && event.text.trim().length === 1 && !(event.modifiers & (Qt.ControlModifier | Qt.MetaModifier))) {
                searchField.forceActiveFocus();
                searchField.text += event.text;
            } else {
                return;
            }
            event.accepted = true;
        }

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Settings")
            }
            SearchField {
                id: searchField

                objectName: "searchField"
                width: parent.width
                placeholderText: qsTr("Search settings")
                onTextChanged: page.query = text
                EnterKey.iconSource: "image://theme/icon-m-enter-accept"
                EnterKey.onClicked: {
                    if (page.results.length > 0)
                        page.open(page.results[0]);
                    focus = false;
                }
            }

            Repeater {
                objectName: "results"
                model: page.results

                EntryItem {}
            }

            Column {
                width: parent.width
                visible: !page.searching

                TextSwitch {
                    objectName: "airplaneSwitch"
                    text: qsTr("Airplane mode")
                    description: Modem.available ? qsTr("Turns off Wi-Fi, Bluetooth and mobile network") : qsTr("Turns off Wi-Fi and Bluetooth")
                    automaticCheck: false
                    checked: Network.airplaneModeEnabled
                    onClicked: Network.setAirplaneMode(!checked)
                }
                TextSwitch {
                    objectName: "dndSwitch"
                    text: qsTr("Do not disturb")
                    description: qsTr("Silences notifications and calls")
                    automaticCheck: false
                    checked: Settings.dndEnabled
                    onClicked: page.setDoNotDisturb(!checked)
                }

                Repeater {
                    model: Logic.sections

                    Column {
                        id: section

                        required property var modelData

                        width: parent.width

                        SectionHeader {
                            text: section.modelData.title
                        }
                        Repeater {
                            model: page.present(section.modelData.entries)

                            EntryItem {}
                        }
                    }
                }
            }
        }

        ViewPlaceholder {
            objectName: "noResults"
            // Under the search field: centring in the window put it over the
            // field once the keyboard shrank the page.
            y: searchField.y + searchField.height + Theme.paddingLarge * 2
            enabled: page.searching && page.results.length === 0
            text: qsTr("No matching settings")
            hintText: qsTr("Try another word, like Wi-Fi, volume or PIN")
        }

        VerticalScrollDecorator {}
    }
}
