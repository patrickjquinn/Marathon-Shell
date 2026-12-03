import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import MarathonOS.Files 1.0

// What Copy or Move put aside, and the copy or move that Paste starts.
QtObject {
    id: shelf

    property var paths: []
    property bool moving: false
    readonly property FileTransfer transfer: FileTransfer {
        onFinished: error => {
            if (error === "")
                Notices.show(shelf.lastMoving ? qsTr("Moved") : qsTr("Copied"));
            else if (error === "cancelled")
                Notices.show(qsTr("Stopped"));
            else
                Notices.show(error);
        }
    }
    property bool lastMoving: false

    function put(list, move) {
        paths = list;
        moving = move;
    }

    // "" when the copy or move started, else why not.
    function paste(folder) {
        const error = transfer.start(paths, folder, moving);
        if (error === "") {
            lastMoving = moving;
            paths = [];
        }
        return error;
    }
}
