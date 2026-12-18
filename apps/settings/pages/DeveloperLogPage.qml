pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0

// Connection, power and update changes while the page is in front, the
// newest first. Never names, addresses or what was typed.
Page {
    id: page

    objectName: "developerLogPage"
    property bool paused: false
    readonly property bool watching: status === PageStatus.Active && visible && !paused && Qt.application.state === Qt.ApplicationActive
    readonly property int eventCount: events.count
    readonly property bool wifi: Network.wifiConnected
    readonly property bool radio: Bluetooth.enabled
    readonly property bool plugged: Power.isPluggedIn
    readonly property bool saver: Power.isPowerSaveMode
    readonly property string remote: Security.remoteConnection
    readonly property string update: Updates.state

    function record(summary) {
        if (!watching)
            return;
        if (events.count >= 100)
            events.remove(events.count - 1);
        events.insert(0, {
            "stamp": Qt.formatTime(new Date(), "hh:mm:ss"),
            "summary": summary
        });
    }

    onWifiChanged: record(wifi ? qsTr("Wi-Fi connected") : qsTr("Wi-Fi disconnected"))
    onRadioChanged: record(radio ? qsTr("Bluetooth on") : qsTr("Bluetooth off"))
    onPluggedChanged: record(plugged ? qsTr("Charger connected") : qsTr("Charger disconnected"))
    onSaverChanged: record(saver ? qsTr("Battery saver on") : qsTr("Battery saver off"))
    onRemoteChanged: record(remote === "on" ? qsTr("Remote connection on") : remote === "off" ? qsTr("Remote connection off") : qsTr("Remote connection unavailable"))
    onUpdateChanged: record(update === "rolledBack" ? qsTr("System rolled back") : update === "error" ? qsTr("Update failed") : qsTr("Update status changed"))
    onWatchingChanged: {
        if (watching)
            record(qsTr("Listening"));
    }

    ListModel {
        id: events
    }

    SilicaListView {
        id: timeline

        anchors.fill: parent
        model: events
        header: Column {
            width: timeline.width

            PageHeader {
                title: qsTr("Event log")
            }
            TextSwitch {
                objectName: "recordEvents"
                text: qsTr("Live events")
                description: qsTr("Keeps the last 100 connection, power and update changes while this page is open.")
                checked: !page.paused
                automaticCheck: false
                onClicked: page.paused = !page.paused
            }
            SectionHeader {
                text: page.paused ? qsTr("Paused") : qsTr("Recent events")
            }
        }
        delegate: DetailItem {
            required property string stamp
            required property string summary

            width: timeline.width
            label: stamp
            value: summary
        }
        footer: Item {
            width: timeline.width
            height: clearButton.height + Theme.paddingLarge * 2

            Button {
                id: clearButton

                objectName: "clearEvents"
                anchors.centerIn: parent
                text: qsTr("Clear log")
                enabled: page.eventCount > 0
                onClicked: events.clear()
            }
        }

        VerticalScrollDecorator {}
    }
}
