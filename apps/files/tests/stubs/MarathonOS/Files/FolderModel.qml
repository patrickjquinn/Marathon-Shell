import QtQuick

// The native FolderModel's surface: an empty folder, one media folder and one drive.
ListModel {
    property string folder
    property string sort: "name"

    signal ejected(string path, string error)

    function places() {
        return [
            {
                "id": "downloads",
                "path": "/tmp/files-test/Downloads",
                "removable": false
            },
            {
                "id": "CARD",
                "path": "/run/media/user/CARD",
                "removable": true
            }
        ];
    }
    function rename(path, name) {
        return "";
    }
    function remove(paths) {
        return "";
    }
    // The last name createFolder was asked for.
    property string created

    function createFolder(name) {
        created = name;
        return "";
    }
    function readText(path) {
        return {
            "text": "",
            "truncated": false
        };
    }
    function eject(path) {
        ejected(path, "");
    }
}
