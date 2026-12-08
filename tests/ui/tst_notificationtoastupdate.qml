import QtQuick
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    id: tc
    name: "NotificationToastUpdate"
    when: windowShown
    width: 540
    height: 1140
    visible: true

    NotificationToast {
        id: toast
        width: 540
        height: 1140
    }

    function note(id, body) {
        return {
            "id": id,
            "appId": "downloads",
            "title": "Download",
            "body": body
        };
    }

    function cleanup() {
        toast.toastQueue = [];
        toast.dismissToast();
        tryCompare(toast, "currentToast", null);
    }

    function test_updatesToAShownToastChangeItInPlace() {
        for (let i = 1; i <= 5; i++)
            toast.showToast(note(7, "step " + i));
        compare(toast.currentToast.id, 7);
        compare(toast.currentToast.body, "step 5");
        compare(toast.toastQueue.length, 0);
        verify(toast.shown);
        toast.dismissToast();
        tryCompare(toast, "currentToast", null);
    }

    function test_updatesToAQueuedToastReplaceItInTheQueue() {
        toast.showToast(note(1, "first"));
        for (let i = 1; i <= 5; i++)
            toast.showToast(note(2, "step " + i));
        compare(toast.currentToast.id, 1);
        compare(toast.toastQueue.length, 1);
        compare(toast.toastQueue[0].body, "step 5");
    }
}
