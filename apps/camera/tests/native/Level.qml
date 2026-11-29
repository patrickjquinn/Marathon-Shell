import QtQuick

// The C++ Level's QML surface: no accelerometer.
QtObject {
    property bool active
    readonly property bool available: false
    readonly property real roll: 0
    readonly property bool flat: false
}
