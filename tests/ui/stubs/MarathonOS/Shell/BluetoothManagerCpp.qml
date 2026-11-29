pragma Singleton
import QtQml

QtObject {
    property bool enabled: false
    property var pairedDevices: []

    signal pairingSucceeded(string address)
}
