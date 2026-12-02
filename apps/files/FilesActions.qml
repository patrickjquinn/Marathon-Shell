import QtQuick
import Keel.Actions 1.0

// keel-actions.json is actions.json from
//   keel-actions --qml FilesActions.qml --app-id org.marathonos.files --out keel-actions.json
// regenerate it after changing a declaration.
Item {
    id: root

    // The app: openRoute() and activate().
    property var store

    // A folder another app opens (marathon-files-open, the handler for
    // inode/directory), or one Pilot names.
    KeelAction {
        name: "folder.open"
        title: qsTr("Open folder")
        description: "Show a folder of the phone's Downloads, Documents, Pictures, Music, Videos or a memory card in Marathon Files, and bring Files to the front."
        idempotent: true
        parameters: [
            KeelParam {
                name: "path"
                type: "string"
                required: true
                maxLength: 4096
                description: "The folder's absolute path"
            }
        ]
        onInvoked: (args, call) => {
            const path = String(args.path);
            if (path.charAt(0) !== "/") {
                call.fail("InvalidArguments", "Not an absolute path");
                return;
            }
            root.store.openRoute("/folder", JSON.stringify({
                path: path
            }));
            root.store.activate();
            call.reply();
        }
    }
}
