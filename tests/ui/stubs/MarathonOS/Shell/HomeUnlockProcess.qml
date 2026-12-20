import QtQuick

// HomeUnlock (homeunlock.h): a test records the PINs it submits.
QtObject {
    property bool busy: false
    property var submitted: []

    signal rejected
    signal opened

    function submit(pin) {
        submitted = submitted.concat([pin]);
    }

    function release() {
    }
}
