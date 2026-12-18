pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import MarathonOS.Settings 1.0

// The updater's own state, unworded, for reading against its logs.
Page {
    id: page

    objectName: "developerRuntimePage"
    readonly property string none: "—"

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Runtime")
            }
            DetailItem {
                objectName: "osVersion"
                label: qsTr("Marathon OS")
                value: Updates.osVersion || page.none
            }
            DetailItem {
                label: qsTr("Kernel")
                value: SettingsController.kernelVersion || page.none
            }
            SectionHeader {
                text: qsTr("Updates")
            }
            DetailItem {
                objectName: "updateState"
                label: qsTr("State")
                value: Updates.state || page.none
            }
            DetailItem {
                label: qsTr("Channel")
                value: Updates.developerUpdates ? qsTr("Developer") : qsTr("Stable")
            }
            DetailItem {
                label: qsTr("Offered")
                value: Updates.availableVersion || page.none
            }
            DetailItem {
                objectName: "rolledBack"
                label: qsTr("Rolled back from")
                value: Updates.rolledBackVersion || page.none
            }
            DetailItem {
                objectName: "lastError"
                label: qsTr("Last error")
                value: Updates.lastError || page.none
            }
            DetailItem {
                label: qsTr("Restart tonight")
                value: Updates.restartScheduled ? qsTr("Yes") : qsTr("No")
            }
            DetailItem {
                label: qsTr("Last checked")
                value: Updates.lastCheckedMs > 0 ? Qt.formatDateTime(new Date(Updates.lastCheckedMs), Qt.locale().dateTimeFormat(Locale.ShortFormat)) : page.none
            }
            Button {
                objectName: "openUpdates"
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Software updates")
                onClicked: pageStack.push(Qt.resolvedUrl("UpdatesPage.qml"))
            }
        }

        VerticalScrollDecorator {}
    }
}
