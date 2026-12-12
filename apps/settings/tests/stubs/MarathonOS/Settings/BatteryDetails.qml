import QtQml

QtObject {
    property bool available: true
    property real voltage: 3.8697
    property real current: 0.1734
    readonly property real power: voltage * current
    property bool hasTemperature: false
    property real temperature: 0

    function refresh() {
    }
}
