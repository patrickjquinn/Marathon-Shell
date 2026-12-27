import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import ".."
import "../SettingsLogic.js" as Logic

TestCase {
    id: testCase

    name: "Connectivity"
    when: windowShown
    visible: true
    width: 540
    height: 1140

    Component {
        id: appComponent

        SettingsApp {
            width: 540
            height: 1140
        }
    }

    function init() {
        Modem.reset();
        OwnNumber.reset();
        Notices._queue = [];
        Notices._dismissCurrent();
        Network.reset();
        Security.reset();
        Bluetooth.reset();
        SettingsController.reset();
    }

    function open(name) {
        const app = createTemporaryObject(appComponent, testCase);
        tryVerify(() => app.pageStack.currentPage !== null);
        verify(app.openPage(name, PageStackAction.Immediate));
        const page = app.pageStack.currentPage;
        tryCompare(page, "status", PageStatus.Active);
        return {
            app: app,
            page: page
        };
    }

    function child(parent, name) {
        let item = null;
        tryVerify(() => (item = findChild(parent, name)) !== null, 3000, name);
        return item;
    }

    function activeDialog(app) {
        tryVerify(() => app.pageStack.currentPage.hasOwnProperty("canAccept"), 3000);
        const dialog = app.pageStack.currentPage;
        tryCompare(dialog, "status", PageStatus.Active);
        return dialog;
    }

    function test_wifiScansAndToggles() {
        const s = open("wifi");
        compare(Network.calls[0], ["scanWifi"]);
        verify(s.page.scanning);
        Network.availableNetworks = [];
        verify(!s.page.scanning);
        verify(child(s.page, "noNetworks").visible);
        child(s.page, "scanItem").clicked();
        compare(Network.calls[Network.calls.length - 1], ["scanWifi"]);
        child(s.page, "wifiSwitch").clicked(null);
        tryVerify(() => !Network.wifiEnabled);
        verify(!child(s.page, "noNetworks").visible);
        compare(child(s.page, "networks").count, 0);
    }

    function test_nfcSwitchFollowsTheSetting() {
        const s = open("nfc");
        const nfc = child(s.page, "nfcSwitch");
        verify(nfc.checked);
        nfc.clicked(null);
        verify(!Settings.nfcEnabled);
        verify(!nfc.checked);
        nfc.clicked(null);
        verify(Settings.nfcEnabled);
    }

    function test_turningWifiOnScans() {
        Network.wifiEnabled = false;
        const s = open("wifi");
        compare(Network.calls.length, 0);
        child(s.page, "wifiSwitch").clicked(null);
        tryVerify(() => Network.wifiEnabled);
        compare(Network.calls[Network.calls.length - 1], ["scanWifi"]);
        verify(s.page.scanning);
        verify(!child(s.page, "noNetworks").visible);
    }

    function test_savedNetworkConnectsWithoutPassword() {
        Network.availableNetworks = [
            {
                ssid: "Home",
                strength: 80,
                security: "WPA2",
                secured: true,
                known: true
            }
        ];
        const s = open("wifi");
        child(s.page, "network-Home").clicked(null);
        compare(SettingsController.calls, [["wifiPassword", "Home", ""]]);
        verify(child(s.page, "connectingLabel").visible);
        verify(s.app.pageStack.currentPage === s.page);
        SettingsController.wifiFailed("Incorrect password");
        const dialog = activeDialog(s.app);
        compare(child(dialog, "errorLabel").text, "Incorrect password");
    }

    function test_retryKeepsThePassword() {
        Network.availableNetworks = [
            {
                ssid: "Home",
                strength: 80,
                security: "WPA2",
                secured: true
            }
        ];
        const s = open("wifi");
        child(s.page, "network-Home").clicked(null);
        const dialog = activeDialog(s.app);
        dialog.password = "hunter22x";
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        SettingsController.wifiFailed("Incorrect password");
        const retry = activeDialog(s.app);
        compare(retry.password, "hunter22x");
    }

    function test_captivePortalOffersSignIn() {
        Network.wifiConnected = true;
        Network.wifiSsid = "Cafe";
        Network.wifiSignalStrength = 80;
        Network.connectivity = "portal";
        const s = open("wifi");
        verify(child(s.page, "currentStatus").text.startsWith("Sign-in required"));
        child(s.page, "currentNetwork").clicked(null);
        compare(Network.calls[Network.calls.length - 1], ["openPortal"]);
        Network.connectivity = "limited";
        verify(child(s.page, "currentStatus").text.startsWith("Connected · No internet"));
    }

    function test_forgetSavedNetwork() {
        Network.availableNetworks = [
            {
                ssid: "Home",
                strength: 80,
                security: "WPA2",
                secured: true,
                known: true
            },
            {
                ssid: "Cafe",
                strength: 30,
                secured: false
            }
        ];
        const s = open("wifi");
        verify(child(s.page, "network-Cafe").menu === null);
        const menu = child(s.page, "network-Home").openMenu();
        tryVerify(() => menu._open && menu.height > 0);
        wait(300);
        mouseClick(findChild(menu, "forgetItem"));
        verify(!Network.calls.some(c => c[0] === "forget"));
        tryVerify(() => Network.calls.some(c => c[0] === "forget" && c[1] === "Home"), 10000);
    }

    function openHome() {
        Network.wifiConnected = true;
        Network.wifiSsid = "Home";
        Network.wifiSignalStrength = 80;
        Network.details = {
            saved: true,
            connected: true,
            secured: true,
            autoJoin: true,
            privateAddress: "fixed",
            macAddress: "ea:68:64:62:8c:a2",
            ipv4Address: "192.168.68.62",
            subnetMask: "255.255.252.0",
            router: "192.168.68.1",
            dns: "192.168.68.1"
        };
        const s = open("wifi");
        child(s.page, "currentNetwork").clicked(null);
        tryVerify(() => s.app.pageStack.currentPage.ssid === "Home");
        const page = s.app.pageStack.currentPage;
        tryCompare(page, "status", PageStatus.Active);
        return {
            app: s.app,
            page: page
        };
    }

    function test_networkPageShowsTheLink() {
        const s = openHome();
        compare(child(s.page, "ipAddress").value, "192.168.68.62");
        compare(child(s.page, "macAddress").value, "EA:68:64:62:8C:A2");
        compare(child(s.page, "privateAddressBox").currentIndex, 1);
        verify(!child(s.page, "manualIp").visible);
        child(s.page, "autoJoinSwitch").clicked(null);
        compare(Network.calls[Network.calls.length - 1], ["option", "Home", "autoJoin", "false"]);
    }

    function test_lowDataModeSetsTheNetworkMetered() {
        const s = openHome();
        const low = child(s.page, "lowDataSwitch");
        verify(!low.checked);
        low.clicked(null);
        compare(Network.calls[Network.calls.length - 1], ["option", "Home", "lowData", "true"]);
    }

    function test_manualIpFieldsFollowTheChoice() {
        const s = openHome();
        const fields = child(s.page, "manualIp");
        verify(!fields.visible);
        s.page.editIp = true;
        verify(fields.visible);
        compare(child(s.page, "addressField").text, "192.168.68.62");
        compare(child(s.page, "maskField").text, "255.255.252.0");
        s.page.editIp = false;
        verify(!fields.visible);
    }

    function test_networkPasswordNeedsThePin() {
        const s = openHome();
        compare(child(s.page, "passwordText").text, "Tap to show");
        verify(!child(s.page, "shareCode").visible);
        child(s.page, "passwordItem").clicked(null);
        let dialog = activeDialog(s.app);
        dialog.pin = "9999";
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(child(s.page, "passwordText").text, "Tap to show");
        child(s.page, "passwordItem").clicked(null);
        dialog = activeDialog(s.app);
        dialog.pin = "1234";
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(child(s.page, "passwordText").text, "hunter22");
        verify(child(s.page, "shareCode").visible);
        compare(Security.calls[Security.calls.length - 1], ["wifiPassword", "Home", "1234"]);
    }

    function test_savedNetworksListsAndOpens() {
        Network.saved = [
            {
                ssid: "Home",
                lastUsed: 2
            },
            {
                ssid: "Office",
                lastUsed: 1
            }
        ];
        const s = open("wifi");
        child(s.page, "savedNetworksItem").clicked();
        tryVerify(() => findChild(s.app.pageStack.currentPage, "saved-Office") !== null);
        const list = s.app.pageStack.currentPage;
        tryCompare(list, "status", PageStatus.Active);
        child(list, "saved-Office").clicked(null);
        tryVerify(() => s.app.pageStack.currentPage.ssid === "Office");
    }

    function test_hiddenNetwork() {
        const s = open("wifi");
        child(s.page, "addNetworkItem").clicked();
        const dialog = activeDialog(s.app);
        verify(!dialog.canAccept);
        dialog.ssid = "Secret";
        verify(!dialog.canAccept);
        dialog.password = "password1";
        verify(dialog.canAccept);
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls, [["hidden", "Secret", "wpa-psk", "password1"]]);
        verify(child(s.page, "connectingLabel").visible);
        SettingsController.wifiFailed("Incorrect password");
        const retry = activeDialog(s.app);
        compare(retry.ssid, "Secret");
        compare(retry.password, "password1");
        compare(child(retry, "errorLabel").text, "Incorrect password");
        retry.security = "none";
        verify(!child(retry, "passwordField").visible);
        verify(retry.canAccept);
    }

    function linkedApp(properties) {
        const app = createTemporaryObject(appComponent, testCase, properties || {});
        tryVerify(() => app.pageStack.currentPage !== null);
        return app;
    }

    // The camera's link: Wi-Fi, with the code it read.
    function test_joinCodeOffersItsNetworkFilledIn() {
        const app = linkedApp();
        verify(app.openLink("wifi", {
            code: "WIFI:T:WPA;S:Home;P:hunter22;;"
        }));
        const dialog = activeDialog(app);
        compare(dialog.password, "hunter22");
        verify(dialog.secured);
        verify(dialog.canAccept);
        compare(SettingsController.calls, [["wifiCode", "WIFI:T:WPA;S:Home;P:hunter22;;"]]);
        dialog.accept();
        tryVerify(() => SettingsController.calls.length === 2);
        compare(SettingsController.calls[1], ["wifiPassword", "Home", "hunter22"]);
    }

    function test_joinCodeOfAnOpenNetworkAsksNoPassword() {
        const app = linkedApp();
        app.openLink("wifi", {
            code: "WIFI:T:nopass;S:Guest;;"
        });
        const dialog = activeDialog(app);
        verify(!dialog.secured);
        verify(!child(dialog, "passwordField").visible);
        verify(dialog.canAccept);
        dialog.accept();
        tryVerify(() => SettingsController.calls.length === 2);
        compare(SettingsController.calls[1], ["wifiPassword", "Guest", ""]);
    }

    function test_joinCodeOfAHiddenNetworkAddsIt() {
        const app = linkedApp();
        app.openLink("wifi", {
            code: "WIFI:S:Attic;T:WPA;P:secret12;H:true;;"
        });
        const dialog = activeDialog(app);
        verify(dialog.hasOwnProperty("ssid"));
        compare(dialog.ssid, "Attic");
        compare(dialog.security, "wpa-psk");
        compare(dialog.password, "secret12");
        dialog.accept();
        tryVerify(() => SettingsController.calls.length === 2);
        compare(SettingsController.calls[1], ["hidden", "Attic", "wpa-psk", "secret12"]);
    }

    // Settings was not running: the route and its parameters come at launch.
    function test_joinCodeAtLaunch() {
        const app = linkedApp({
            route: "wifi",
            routeParams: JSON.stringify({
                code: "WIFI:T:WPA;S:Home;P:hunter22;;"
            })
        });
        compare(activeDialog(app).password, "hunter22");
    }

    function test_linkWithoutAJoinCodeOnlyOpensWifi() {
        const app = linkedApp({
            route: "wifi",
            routeParams: "{not json"
        });
        verify(app.openLink("wifi", {
            code: "https://example.com"
        }));
        tryCompare(app.pageStack.currentPage, "status", PageStatus.Active);
        verify(!app.pageStack.currentPage.hasOwnProperty("canAccept"));
        verify(!SettingsController.wifiDialogVisible);
    }

    function test_wifiWithoutAdapter() {
        Network.wifiAvailable = false;
        const s = open("wifi");
        compare(Network.calls.length, 0);
        verify(child(s.page, "noAdapter").visible);
        verify(!child(s.page, "wifiSwitch").enabled);
        verify(!child(s.page, "wifiSwitch").checked);
        verify(!child(s.page, "noNetworks").visible);
        verify(!child(s.page, "availableHeader").visible);
    }

    function test_wifiListsNetworksAndCurrent() {
        Network.availableNetworks = [
            {
                ssid: "Home",
                strength: 80,
                security: "WPA2",
                secured: true
            },
            {
                ssid: "Cafe",
                strength: 30,
                security: "",
                secured: false
            }
        ];
        Network.wifiConnected = true;
        Network.wifiSsid = "Home";
        Network.wifiSignalStrength = 80;
        const s = open("wifi");
        verify(child(s.page, "currentNetwork").visible);
        compare(child(s.page, "networks").count, 1);
        verify(child(s.page, "network-Cafe") !== null);
        child(child(s.page, "currentNetwork").openMenu(), "disconnectItem").clicked();
        verify(!Network.wifiConnected);
        compare(child(s.page, "networks").count, 2);
    }

    function test_wifiPasswordDialog() {
        Network.availableNetworks = [
            {
                ssid: "Home",
                strength: 80,
                security: "WPA2",
                secured: true
            }
        ];
        const s = open("wifi");
        child(s.page, "network-Home").clicked(null);
        const dialog = activeDialog(s.app);
        verify(dialog.secured);
        dialog.password = "short";
        verify(!dialog.canAccept);
        dialog.password = "longenough";
        verify(dialog.canAccept);
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls, [["wifiPassword", "Home", "longenough"]]);
        verify(child(s.page, "connectingLabel").visible);

        SettingsController.wifiFailed("Wrong password");
        const retry = activeDialog(s.app);
        compare(child(retry, "errorLabel").text, "Wrong password");
        retry.reject();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        verify(!SettingsController.wifiDialogVisible);
    }

    function test_openNetworkNeedsNoPassword() {
        Network.availableNetworks = [
            {
                ssid: "Cafe",
                strength: 30,
                security: "",
                secured: false
            }
        ];
        const s = open("wifi");
        child(s.page, "network-Cafe").clicked(null);
        const dialog = activeDialog(s.app);
        verify(!dialog.secured);
        verify(dialog.canAccept);
        verify(!child(dialog, "passwordField").visible);
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls, [["wifiPassword", "Cafe", ""]]);
        SettingsController.wifiSucceeded();
        verify(!child(s.page, "connectingLabel").visible);
        verify(s.app.pageStack.currentPage === s.page);
    }

    function test_bluetoothToggleAndConnect() {
        const s = open("bluetooth");
        compare(child(s.page, "pairedDevices").count, 0);
        child(s.page, "bluetoothSwitch").clicked(null);
        verify(Bluetooth.enabled);
        Bluetooth.pairedDevices = [
            {
                name: "Buds",
                address: "AA",
                connected: true,
                paired: true
            },
            {
                name: "Keys",
                address: "BB",
                connected: false,
                paired: true
            }
        ];
        compare(child(s.page, "pairedDevices").count, 2);
        verify(Bluetooth.scanning);
        Bluetooth.calls = [];
        child(s.page, "paired-AA").clicked(null);
        child(s.page, "paired-BB").clicked(null);
        compare(Bluetooth.calls, [["disconnect", "AA"], ["connect", "BB"]]);
        compare(child(s.page, "paired-BB").subtitle, "Connecting…");
        verify(!child(s.page, "paired-BB").enabled);
        compare(child(s.page, "paired-AA").subtitle, "Connected");
        Bluetooth.pairedDevices = [
            {
                name: "Buds",
                address: "AA",
                connected: true,
                paired: true
            },
            {
                name: "Keys",
                address: "BB",
                connected: true,
                paired: true
            }
        ];
        compare(child(s.page, "paired-BB").subtitle, "Connected");
        verify(child(s.page, "paired-BB").enabled);
        verify(child(s.page, "noDevices").visible);
        child(s.page, "scanItem").clicked();
        verify(!Bluetooth.scanning);
        child(s.page, "scanItem").clicked();
        verify(Bluetooth.scanning);
    }

    function test_bluetoothScansWhileOpen() {
        Bluetooth.enabled = true;
        const s = open("bluetooth");
        tryVerify(() => Bluetooth.scanning);
        s.app.pageStack.pop(null, PageStackAction.Immediate);
        tryVerify(() => !Bluetooth.scanning);
    }

    function test_bluetoothRemovePaired() {
        Bluetooth.enabled = true;
        Bluetooth.pairedDevices = [
            {
                name: "Buds",
                address: "AA",
                connected: false,
                paired: true
            }
        ];
        const s = open("bluetooth");
        const menu = child(s.page, "paired-AA").openMenu();
        tryVerify(() => menu._open && menu.height > 0);
        wait(300);
        mouseClick(findChild(menu, "removeItem"));
        verify(!Bluetooth.calls.some(c => c[0] === "unpair"));
        tryVerify(() => Bluetooth.calls.some(c => c[0] === "unpair" && c[1] === "AA"), 10000);
        compare(child(s.page, "pairedDevices").count, 0);
    }

    function test_bluetoothPairJustWorks() {
        Bluetooth.enabled = true;
        Bluetooth.devices = [
            {
                name: "Speaker",
                address: "CC",
                paired: false,
                rssi: -60
            },
            {
                name: "Buds",
                address: "AA",
                paired: true
            }
        ];
        const s = open("bluetooth");
        compare(child(s.page, "availableDevices").count, 1);
        child(s.page, "device-CC").clicked(null);
        const dialog = activeDialog(s.app);
        compare(dialog.mode, "justworks");
        verify(dialog.canAccept);
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls, [["pin", "CC", ""]]);
        verify(child(s.page, "pairingLabel").visible);
        SettingsController.bluetoothSucceeded();
        verify(!child(s.page, "pairingLabel").visible);
    }

    function test_bluetoothPinRequestAndFailure() {
        Bluetooth.enabled = true;
        const s = open("bluetooth");
        SettingsController.showBluetoothDialog("Car", "DD", "device", "pin");
        const dialog = activeDialog(s.app);
        const pinField = child(dialog, "pinField");
        verify(pinField.visible);
        const full = new RegExp("^(?:" + pinField.validator.regularExpression.source + ")$");
        verify(full.test("A1b2C3d4E5f6G7h8"));
        verify(!full.test("A1b2C3d4E5f6G7h89"));
        verify(!dialog.canAccept);
        dialog.pin = "1234";
        verify(dialog.canAccept);
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls, [["pin", "DD", "1234"]]);
        SettingsController.bluetoothFailed("Authentication rejected");
        const retry = activeDialog(s.app);
        compare(child(retry, "errorLabel").text, "Authentication rejected");
        retry.reject();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls[1], ["cancel", "DD"]);
    }

    function test_bluetoothPasskeyAndConfirm() {
        Bluetooth.enabled = true;
        const s = open("bluetooth");
        SettingsController.showBluetoothDialog("Watch", "EE", "device", "passkey");
        const dialog = activeDialog(s.app);
        dialog.passkey = "12345";
        verify(!dialog.canAccept);
        dialog.passkey = "123456";
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls, [["passkey", "EE", "123456"]]);
        SettingsController.bluetoothSucceeded();

        SettingsController.showBluetoothPasskeyConfirmation("Phone", "FF", "phone", 424242);
        const confirm = activeDialog(s.app);
        compare(child(confirm, "passkeyLabel").text, "424242");
        confirm.reject();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(SettingsController.calls[1], ["confirm", "FF", false]);
        verify(!SettingsController.bluetoothDialogVisible);
    }

    function test_callWaiting() {
        const s = open("cellular");
        const sw = child(s.page, "callWaitingSwitch");
        tryVerify(() => sw.visible);
        verify(!sw.checked);
        sw.clicked(null);
        verify(sw.checked);
        Modem.refuseCallWaiting = true;
        sw.clicked(null);
        verify(sw.checked);
        Modem.networkCallWaiting = null;
        Modem.loadCallWaiting();
        verify(!sw.visible);
    }

    function test_cellular() {
        const s = open("cellular");
        verify(!child(s.page, "placeholder").enabled);
        const data = child(s.page, "dataSwitch");
        verify(!data.checked);
        Modem.dataFailed = true;
        compare(data.description, "Couldn't connect. Tap to try again.");
        data.clicked(null);
        verify(Modem.dataEnabled);
        compare(data.description, "Use the mobile network for internet");
        child(s.page, "roamingSwitch").clicked(null);
        verify(Modem.dataRoamingAllowed);
        const mode = child(s.page, "modeCombo");
        compare(mode.currentIndex, 0);
        compare(mode.value, "4G, 3G and 2G");
        Modem.setAllowedModes(2);
        compare(mode.currentIndex, 2);
        compare(mode.value, "2G only");
        compare(child(s.page, "operatorItem").value, "Vodafone");
        compare(child(s.page, "networkItem").value, "LTE");
        compare(child(s.page, "signalItem").value, "Excellent");
        compare(child(s.page, "roamingItem").value, "Home network");
        Modem.registered = false;
        compare(child(s.page, "operatorItem").value, "No service");
        verify(!child(s.page, "signalItem").visible);
    }

    // The phone's own modem software could not be kept: say what doesn't work.
    function test_cellularSaysWhenModemSoftwareIsMissing() {
        const s = open("cellular");
        const notice = child(s.page, "imsMissing");
        verify(!notice.visible);
        Modem.firmwareMissing = ["ims", "gnss"];
        verify(notice.visible);
        compare(notice.text, "Texts and VoLTE calls are unavailable: this phone's modem software is missing.");
        verify(!child(s.page, "placeholder").enabled);
        Modem.firmwareMissing = ["modem", "ims", "gnss"];
        Modem.available = false;
        const placeholder = child(s.page, "placeholder");
        verify(placeholder.enabled);
        compare(placeholder.text, "No mobile network");
        compare(placeholder.hintText, "This phone's modem software is missing");
        verify(!notice.visible);
    }

    function test_cellularShowsMyNumber() {
        OwnNumber.number = "+35315550100";
        OwnNumber.text = "+353 1 555 0100";
        const s = open("cellular");
        const entry = child(s.page, "numberEntry");
        compare(entry.subtitle, "+353 1 555 0100");
        OwnNumber.text = "";
        compare(entry.subtitle, "Not known. Tap to add it.");
        Modem.simPresent = false;
        verify(!entry.visible);
    }

    // The person corrects the number; the SIM keeps it, or the phone does.
    function test_cellularSavesMyNumber() {
        OwnNumber.number = "+35315550199";
        const s = open("cellular");
        child(s.page, "numberEntry").clicked(null);
        const dialog = activeDialog(s.app);
        const field = child(dialog, "numberField");
        compare(field.text, "+35315550199");
        field.text = "call me";
        verify(!dialog.canAccept);
        verify(field.errorHighlight);
        field.text = " +353 1 555 0100 ";
        verify(dialog.canAccept);
        dialog.accept();
        tryCompare(s.app.pageStack, "currentPage", s.page);
        compare(OwnNumber.calls, ["+353 1 555 0100"]);
        tryVerify(() => Notices._current !== null);
        compare(Notices._current.text, "Number saved on the SIM");

        Notices._dismissCurrent();
        OwnNumber.kept = "phone";
        OwnNumber.save("+35315550100");
        tryVerify(() => Notices._current !== null && Notices._current.text.indexOf("this phone") >= 0);
        Notices._dismissCurrent();
        OwnNumber.failed("Not a phone number");
        tryVerify(() => Notices._current !== null && Notices._current.text === "Couldn't save the number: Not a phone number");
    }

    function test_ownNumberValidation() {
        verify(Logic.ownNumberValid("+353 (1) 555-0100"));
        verify(Logic.ownNumberValid("015550100"));
        verify(!Logic.ownNumberValid("12"));
        verify(!Logic.ownNumberValid("+353*1"));
        verify(!Logic.ownNumberValid("1".repeat(21)));
    }

    function test_cellularShowsTheApnSet() {
        Modem.apn = "wap.mymeteor.ie";
        const s = open("cellular");
        const apn = child(s.page, "apnEntry");
        compare(apn.subtitle, "wap.mymeteor.ie (automatic)");
        Modem.customApn = "data.mymeteor.ie";
        compare(apn.subtitle, "data.mymeteor.ie");
        const loads = Modem.apnLoads;
        Modem.dataConnected = true;
        compare(Modem.apnLoads, loads + 1);
    }

    function test_apnPageRereadsWhenDataConnects() {
        Modem.apn = "wap.mymeteor.ie";
        const s = open("apn");
        compare(child(s.page, "liveApn").value, "wap.mymeteor.ie");
        child(s.page, "apnField").text = "data.mymeteor.ie";
        child(s.page, "useApn").clicked(null);
        compare(Modem.customApn, "data.mymeteor.ie");
        verify(!child(s.page, "automaticSwitch").checked);
        const loads = Modem.apnLoads;
        Modem.dataConnected = true;
        compare(Modem.apnLoads, loads + 1);
        Modem.dataConnected = false;
        compare(Modem.apnLoads, loads + 2);
    }

    function test_apnPageRefusesWhatNetworkManagerWould() {
        const s = open("apn");
        const field = child(s.page, "apnField");
        field.text = "my apn";
        verify(field.errorHighlight);
        verify(field.description !== "");
        verify(!child(s.page, "useApn").enabled);
        field.text = "my.apn";
        verify(!field.errorHighlight);
        verify(child(s.page, "useApn").enabled);
    }

    function test_apnPageKeepsTheApnTheShellRefused() {
        Modem.customApn = "data.mymeteor.ie";
        Modem.refuseApn = true;
        const s = open("apn");
        const field = child(s.page, "apnField");
        field.text = "other.apn";
        child(s.page, "useApn").clicked(null);
        compare(Modem.customApn, "data.mymeteor.ie");
        verify(!child(s.page, "automaticSwitch").checked);
    }

    function test_cellularWithoutSimOrModem() {
        Modem.simPresent = false;
        const s = open("cellular");
        const placeholder = child(s.page, "placeholder");
        verify(placeholder.enabled);
        compare(placeholder.text, "No SIM card");
        verify(!child(s.page, "dataSwitch").visible);
        Modem.available = false;
        compare(placeholder.text, "No modem found");
    }
}
