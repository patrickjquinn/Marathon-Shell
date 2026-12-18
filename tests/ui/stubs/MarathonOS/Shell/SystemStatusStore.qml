pragma Singleton
import QtQml

QtObject {
    property date currentTime: new Date()
    property string timeString: "07:00"
    property string dateString: "Monday, October 12"
    property bool isWifiOn: false
    property bool wifiConnected: false
    property string wifiNetwork: ""
    property string carrier: ""
    property int wifiStrength: 80
    property int cellularStrength: 60
    property string dataType: ""
    property bool ethernetConnected: false
    property bool isAirplaneMode: false
    property bool isDndMode: false
    property bool isSilent: false
    property bool isBluetoothOn: false
    property bool isBluetoothConnected: false
    property int batteryLevel: 82
    property bool isPluggedIn: false
}
