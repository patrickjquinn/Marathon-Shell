import QtQuick
import Sailfish.Silica as S
import "TrackpadLists.js" as TrackpadLists

S.Dialog {
    id: root

    onStatusChanged: if (status === S.PageStatus.Active && !root.activeFocus)
        root.forceActiveFocus()
    Keys.onPressed: function (event) {
        const list = TrackpadLists.current();
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (root.canAccept)
                root.accept();
        } else if (event.key === Qt.Key_Escape) {
            root.reject();
        } else if (list && TrackpadLists.pageOf(list) === root && TrackpadLists.isStepKey(list, event.key)) {
            // As on a Page: the trackpad's first step shows the selection.
            list._trackpadReveal();
        } else {
            return;
        }
        event.accepted = true;
    }
}
