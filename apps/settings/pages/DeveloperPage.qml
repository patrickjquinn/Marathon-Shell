pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0
import Sailfish.Share 1.0
import "../SettingsLogic.js" as Logic

Page {
    id: page

    readonly property string remoteState: Security.remoteConnection
    readonly property bool remoteOn: remoteState === "on"
    readonly property bool passwordOk: passwordField.text.length >= 8
    // The shell keeps only the password's hash: this is the one set while
    // the page is open.
    property string applied: ""
    // The password the page offered while off, until it's typed over or used.
    property string suggested: ""
    // Waiting for the shell to turn remote connection "on" or "off".
    property string pending: ""
    property var addresses: []
    property bool reporting: false
    property string reportPath: ""
    readonly property string user: Security.currentUsername()

    function refreshAddresses() {
        addresses = SettingsController.remoteAddresses();
    }

    function apply(on, pin) {
        pending = on ? "on" : "off";
        suggested = "";
        Security.setRemoteConnection(on, on ? passwordField.text : "", pin);
    }

    // Turning on and a new password take the quick PIN, where there is one.
    function allow() {
        if (!Security.hasQuickPIN)
            return apply(true, "");
        const dialog = pageStack.push(Qt.resolvedUrl("RemotePinDialog.qml"));
        dialog.accepted.connect(() => page.apply(true, dialog.pin));
    }

    onStatusChanged: {
        if (status === PageStatus.Active)
            refreshAddresses();
    }
    // Remote connection's state reaches the app after the page may be open.
    function suggest() {
        if (remoteState === "off" && passwordField.text === "") {
            passwordField.text = SettingsController.newRemotePassword();
            suggested = passwordField.text;
        } else if (remoteState === "on" && suggested !== "" && passwordField.text === suggested) {
            passwordField.text = "";
            suggested = "";
        }
    }

    onRemoteStateChanged: suggest()
    Component.onCompleted: suggest()

    Connections {
        target: Security

        function onRemoteConnectionApplied() {
            if (page.pending === "on")
                page.applied = passwordField.text;
            page.pending = "";
            page.refreshAddresses();
        }
        function onRemoteConnectionFailed(reason) {
            page.pending = "";
            Notices.show(reason);
        }
        function onBugReportCreated(path) {
            page.reporting = false;
            page.reportPath = path;
        }
        function onBugReportFailed(reason) {
            page.reporting = false;
            Notices.show(reason);
        }
    }

    Connections {
        target: Network

        function onWifiConnectedChanged() {
            page.refreshAddresses();
        }
    }

    component ToolItem: ListItem {
        id: tool

        property alias text: label.text
        property string file

        onClicked: pageStack.push(Qt.resolvedUrl(file))

        Label {
            id: label

            anchors {
                left: parent.left
                leftMargin: Theme.horizontalPageMargin
                right: parent.right
                rightMargin: Theme.horizontalPageMargin
                verticalCenter: parent.verticalCenter
            }
            color: tool.highlighted ? Theme.highlightColor : Theme.primaryColor
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge
        trackpadSelects: true

        PullDownMenu {
            MenuItem {
                objectName: "generateItem"
                text: qsTr("Generate password")
                onClicked: passwordField.text = SettingsController.newRemotePassword()
            }
        }

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Developer tools")
            }
            TextSwitch {
                objectName: "remoteSwitch"
                text: qsTr("Remote connection")
                description: qsTr("Log in over SSH from a computer on the same USB cable or network")
                automaticCheck: false
                checked: page.remoteOn
                busy: page.pending !== ""
                enabled: page.pending === "" && (page.remoteOn || page.passwordOk)
                onClicked: page.remoteOn ? page.apply(false, "") : page.allow()
            }
            PasswordField {
                id: passwordField

                objectName: "passwordField"
                width: parent.width
                label: qsTr("Password")
                placeholderText: page.remoteOn ? qsTr("New password") : label
                description: !page.passwordOk && (text !== "" || !page.remoteOn) ? qsTr("At least 8 characters") : page.remoteOn ? qsTr("Type a new password and save it to change it") : qsTr("You log in as %1 with this password. Change it if you like.").arg(page.user)
                errorHighlight: text !== "" && !page.passwordOk
                inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhSensitiveData
                EnterKey.iconSource: "image://theme/icon-m-enter-close"
                EnterKey.onClicked: focus = false
            }
            Button {
                objectName: "saveButton"
                anchors.horizontalCenter: parent.horizontalCenter
                visible: page.remoteOn
                enabled: page.pending === "" && page.passwordOk && passwordField.text !== page.applied
                text: qsTr("Save password")
                onClicked: page.allow()
            }
            Label {
                objectName: "warning"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                topPadding: Theme.paddingLarge
                bottomPadding: Theme.paddingMedium
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                text: qsTr("Anyone with this password who can reach your phone over USB or a network can read and change everything on it, and the password unlocks your phone too. Turn remote connection off when you're not using it.")
            }

            SectionHeader {
                text: qsTr("Connect")
                visible: page.remoteOn
            }
            Repeater {
                model: page.remoteOn ? page.addresses : []

                DetailItem {
                    required property var modelData

                    label: Logic.remoteAddressLabel(modelData.kind)
                    value: modelData.address
                }
            }
            Label {
                objectName: "connectHint"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                visible: page.remoteOn
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                text: page.addresses.length > 0 ? qsTr("On the computer, run ssh %1@%2").arg(page.user).arg(page.addresses[0].address) : qsTr("Connect a USB cable or join a Wi-Fi network to get an address.")
            }

            SectionHeader {
                text: qsTr("Diagnostics")
            }
            ToolItem {
                objectName: "performanceItem"
                text: qsTr("Performance")
                file: "DeveloperPerformancePage.qml"
            }
            ToolItem {
                objectName: "inputItem"
                text: qsTr("Input tester")
                file: "DeveloperInputPage.qml"
            }
            ToolItem {
                objectName: "logItem"
                text: qsTr("Event log")
                file: "DeveloperLogPage.qml"
            }
            ToolItem {
                objectName: "runtimeItem"
                text: qsTr("Runtime")
                file: "DeveloperRuntimePage.qml"
            }

            SectionHeader {
                text: qsTr("Bug report")
            }
            Label {
                objectName: "reportHint"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * Theme.horizontalPageMargin
                bottomPadding: Theme.paddingMedium
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                text: page.reportPath !== "" ? qsTr("Saved in Documents as %1").arg(page.reportPath.split("/").pop()) : qsTr("Puts the system, kernel and Android logs in one file in Documents for you to share. Logs can include network and app names, and phone numbers.")
            }
            Button {
                objectName: "reportButton"
                anchors.horizontalCenter: parent.horizontalCenter
                enabled: !page.reporting
                text: page.reporting ? qsTr("Creating bug report…") : qsTr("Create bug report")
                onClicked: {
                    page.reporting = true;
                    page.reportPath = "";
                    Security.createBugReport();
                }
            }
            Button {
                objectName: "shareReportButton"
                anchors.horizontalCenter: parent.horizontalCenter
                visible: page.reportPath !== ""
                text: qsTr("Share")
                onClicked: reportShare.trigger()
            }
        }

        VerticalScrollDecorator {}
    }

    ShareAction {
        id: reportShare

        mimeType: "text/plain"
        title: qsTr("Share bug report")
        resources: page.reportPath !== "" ? [page.reportPath] : []
    }
}
