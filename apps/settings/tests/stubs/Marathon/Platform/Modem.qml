pragma Singleton
import QtQml

QtObject {
    property string apn: ""
    property string customApn: ""
    property var carrierApns: []
    property int apnLoads: 0
    function loadApn() {
        apnLoads++;
    }
    property bool refuseApn: false
    signal apnApplied(bool applied)
    function setApn(apn, user, password) {
        if (!refuseApn)
            customApn = apn;
        apnApplied(!refuseApn);
    }

    property bool available: true
    property bool simPresent: true
    property bool registered: true
    property string operatorName: "Vodafone"
    property int signalStrength: 80
    property string networkType: "LTE"
    property bool roaming: false
    property bool dataEnabled: false
    property bool dataConnected: false
    property bool dataFailed: false
    property bool dataRoamingAllowed: false
    property var supportedModes: [14, 6, 2]
    property int allowedModes: 14
    property var firmwareMissing: []

    property bool callWaiting: false
    property bool callWaitingKnown: false
    property bool callWaitingBusy: false
    // What the network says; null when it does not answer.
    property var networkCallWaiting: false
    property bool refuseCallWaiting: false
    signal callWaitingFailed
    function loadCallWaiting() {
        callWaitingKnown = networkCallWaiting !== null;
        callWaiting = networkCallWaiting === true;
    }
    function setCallWaiting(on) {
        if (refuseCallWaiting)
            callWaitingFailed();
        else
            callWaiting = networkCallWaiting = on;
    }

    function reset() {
        callWaiting = false;
        callWaitingKnown = false;
        callWaitingBusy = false;
        networkCallWaiting = false;
        refuseCallWaiting = false;
        apn = "";
        customApn = "";
        carrierApns = [];
        apnLoads = 0;
        refuseApn = false;
        available = true;
        simPresent = true;
        registered = true;
        operatorName = "Vodafone";
        signalStrength = 80;
        networkType = "LTE";
        roaming = false;
        dataEnabled = false;
        dataConnected = false;
        dataFailed = false;
        dataRoamingAllowed = false;
        supportedModes = [14, 6, 2];
        allowedModes = 14;
        firmwareMissing = [];
    }
    function enableData() {
        dataEnabled = true;
        dataFailed = false;
    }
    function disableData() {
        dataEnabled = false;
    }
    function setDataRoamingAllowed(allowed) {
        dataRoamingAllowed = allowed;
    }
    function setAllowedModes(mask) {
        allowedModes = mask;
    }
}
