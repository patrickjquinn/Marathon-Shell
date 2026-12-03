import QtQuick

// The native FileTransfer's surface; a start finishes at once.
QtObject {
    property bool busy: false
    property real progress: 0
    property string current

    signal finished(string error)

    function start(paths, folder, moving) {
        finished("");
        return "";
    }
    function cancel() {
    }
}
