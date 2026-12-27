pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import Nemo.Configuration 1.0
import "Phone.js" as Phone
import "pages"
import "cover"

ApplicationWindow {
    id: root

    // "/emergency" comes from the lock screen's Emergency affordance: dialer only.
    property string route: typeof MARATHON_APP_ROUTE !== "undefined" ? MARATHON_APP_ROUTE : ""
    readonly property bool emergencyOnly: route === "/emergency"
    property string routeParams: typeof MARATHON_APP_ROUTE_PARAMS !== "undefined" ? MARATHON_APP_ROUTE_PARAMS : ""

    property bool hasContactsPermission: false
    readonly property var contacts: hasContactsPermission ? Contacts.contacts : []
    readonly property var callHistory: CallHistory.history

    property string dialedNumber: ""
    property string callNumber: ""
    property string callName: ""
    property real callStartedAt: 0
    readonly property string callState: Telephony.callState
    readonly property bool inCall: callState !== "idle" && callState !== "terminated"
    // Every call, the one in front first: { number, state, incoming, answeredMs }.
    readonly property var calls: Phone.parseCalls(Telephony.calls)
    // The one that is not in front; a waiting call is the shell's to answer.
    readonly property var otherCall: calls.find((c, i) => i > 0 && c.state !== "waiting") || null

    property var callLogSeen: ConfigurationValue {
        key: "/apps/phone/callLogSeen"
        defaultValue: 0
    }
    readonly property int missedCount: Phone.missedSince(callHistory, Number(callLogSeen.value) || 0)

    property Item callPage: null
    property Item incomingPage: null
    // A call page to close once the page stack settles.
    property Item closingPage: null
    // The call page, to show once the page stack settles.
    property bool callPageWanted: false

    property Component mainPage: Component {
        MainPage {
            phone: root
        }
    }
    property Component emergencyPage: Component {
        EmergencyPage {
            phone: root
        }
    }
    property Component contactEditor: Component {
        ContactEditorDialog {
            contacts: Contacts
        }
    }
    property Component saveContactPage: Component {
        SaveContactPage {
            contacts: Contacts
            onOpenContactRequested: contact => root.openContact(contact.id)
        }
    }

    function contactFor(number) {
        return contacts.find(c => Phone.contactEntries(c, "phones", "phone", "mobile").some(e => Phone.sameNumber(e.value, number))) || null;
    }

    function contactName(number) {
        const match = contactFor(number);
        return match ? match.name : "";
    }

    function openContact(id) {
        pageStack.push(Qt.resolvedUrl("pages/ContactPage.qml"), {
            phone: root,
            contactId: id
        });
    }

    // A number or address from the call log or another app.
    function saveContact(number, email, name) {
        requestContacts();
        pageStack.push(saveContactPage, {
            number: number || "",
            email: email || "",
            name: name || ""
        });
    }

    // "/call" fills the dialer; another app never places the call itself.
    // "history", a missed call's notification, shows the call log.
    // "/contact/save" saves a number or address; "/contact" opens the
    // number's contact, or saves the number when nobody has it.
    function handleRoute(name, params) {
        if (name === "history" && !inCall) {
            const main = pageStack.currentPage as MainPage;
            if (main && main.tabs)
                main.tabs.moveTo(1);
            markCallLogSeen();
            return;
        }
        if ((name === "/contact/save" || name === "/contact") && !inCall) {
            const number = String((params && params.number) || "").trim();
            const email = String((params && params.email) || "").trim();
            if (number === "" && email === "")
                return;
            const known = name === "/contact" && number !== "" ? contactFor(number) : null;
            if (known)
                openContact(known.id);
            else
                saveContact(number, email, params.name);
            return;
        }
        if (name !== "/call" || inCall)
            return;
        const number = String((params && params.number) || "").trim();
        if (number.length === 0)
            return;
        dialedNumber = number;
        const page = pageStack.currentPage as MainPage;
        if (page && page.tabs)
            page.tabs.moveTo(0);
    }

    function call(number) {
        number = String(number || "").trim();
        if (number.length === 0)
            return;
        if (!emergencyOnly && Phone.isUssd(number)) {
            pageStack.push(Qt.resolvedUrl("pages/UssdPage.qml"), {
                code: number
            });
            return;
        }
        const emergency = emergencyOnly || Phone.isEmergency(number);
        // dialEmergency leaves an audit record before dialling.
        if (emergency)
            Telephony.dialEmergency(number);
        else
            Telephony.dial(number);
        callNumber = number;
        callName = emergency ? qsTr("Emergency call") : contactName(number);
        callStartedAt = 0;
        showCallPage();
    }

    function showCallPage() {
        if (callPage)
            return;
        // The page stack refuses a push mid-transition: a call answered from
        // the shell while the incoming page still slides in.
        callPageWanted = pageStack.busy;
        if (callPageWanted)
            return;
        if (incomingPage && pageStack.currentPage === incomingPage) {
            callPage = pageStack.replace(Qt.resolvedUrl("pages/ActiveCallPage.qml"), {
                phone: root
            });
            incomingPage = null;
        } else {
            callPage = pageStack.push(Qt.resolvedUrl("pages/ActiveCallPage.qml"), {
                phone: root
            });
        }
    }

    function showIncoming(number) {
        if (endedTimer.running) {
            endedTimer.stop();
            closeCallPages();
        }
        callNumber = number;
        callName = contactName(number);
        callStartedAt = 0;
        if (!incomingPage && !callPage)
            incomingPage = pageStack.push(Qt.resolvedUrl("pages/IncomingCallPage.qml"), {
                phone: root
            });
    }

    // To the dialer; its banner leads back to the call.
    function addCall() {
        const page = callPage;
        callPage = null;
        dialedNumber = "";
        popBelow(page);
        const main = pageStack.currentPage as MainPage;
        if (main && main.tabs)
            main.tabs.moveTo(0);
    }

    function finishCall() {
        callNumber = "";
        callName = "";
        closeCallPages();
    }

    function closeCallPages() {
        const lowest = incomingPage || callPage;
        callPageWanted = false;
        callPage = null;
        incomingPage = null;
        if (lowest)
            popBelow(lowest);
    }

    // The page stack refuses a pop mid-transition: a call that ends while its
    // page is still sliding in is closed once the slide is over.
    function popBelow(page) {
        if (pageStack.busy) {
            closingPage = page;
            return;
        }
        closingPage = null;
        if (pageStack.find(p => p === page))
            pageStack.pop(pageStack.previousPage(page));
    }

    function requestContacts() {
        if (emergencyOnly || hasContactsPermission)
            return;
        if (Permissions.hasPermission(appId, "contacts"))
            hasContactsPermission = true;
        else
            Permissions.requestPermission(appId, "contacts");
    }

    function markCallLogSeen() {
        callLogSeen.value = Date.now();
    }

    function sendMessage(number) {
        Navigation.launchAppWithRoute("messages", "conversation", JSON.stringify({
            number: number,
            name: contactName(number)
        }));
    }

    appId: "phone"

    cover: Component {
        PhoneCover {
            phone: root
            onHangupRequested: Telephony.hangup()
        }
    }

    initialPage: emergencyOnly ? emergencyPage : mainPage

    PhoneActions {
        phone: root
    }

    Timer {
        id: endedTimer

        interval: 1500
        onTriggered: root.finishCall()
    }

    Connections {
        target: pageStack

        function onBusyChanged() {
            if (!pageStack.busy && root.closingPage)
                root.popBelow(root.closingPage);
            else if (!pageStack.busy && root.callPageWanted)
                root.showCallPage();
        }
    }

    Connections {
        target: Telephony

        function onIncomingCall(number) {
            root.showIncoming(number);
        }
        function onCallStateChanged() {
            const state = Telephony.callState;
            if (state === "idle" || state === "terminated") {
                root.dialedNumber = "";
                // The other side hung up: leave "Call ended" and the length on screen briefly.
                if (root.callPage && root.callStartedAt > 0) {
                    if (!endedTimer.running) {
                        root.callPage.endedAt = Date.now();
                        endedTimer.start();
                    }
                } else {
                    root.finishCall();
                }
            } else if (state === "dialing" || state === "ringing") {
                root.callStartedAt = 0;
            } else if (state === "active") {
                if (root.callStartedAt === 0)
                    root.callStartedAt = Date.now();
                if (root.callNumber === "" && Telephony.activeNumber !== "") {
                    root.callNumber = Telephony.activeNumber;
                    root.callName = root.contactName(root.callNumber);
                }
                root.showCallPage();
            }
        }
        // Another call came to the front: swapped, answered, or the last one left.
        function onCallsChanged() {
            const front = Phone.parseCalls(Telephony.calls)[0];
            if (!front || front.number === "" || front.number === root.callNumber || Phone.sameNumber(front.number, root.callNumber))
                return;
            root.callNumber = front.number;
            root.callName = root.contactName(front.number);
            root.callStartedAt = front.answeredMs;
        }
        function onCallActionFailed() {
            Notices.show(qsTr("The network didn't allow that."));
        }
        function onCallFailed(reason) {
            // The call that was up is still there.
            if (!root.inCall)
                root.closeCallPages();
            Notices.show(reason === "No modem available" ? qsTr("Calls aren't available: no SIM or modem was found.") : qsTr("The call couldn't be connected. Check your signal and try again."));
        }
    }

    Connections {
        target: typeof NavigationRouter !== "undefined" ? NavigationRouter : null
        ignoreUnknownSignals: true

        function onDeepLinkRequested(appId, name, params) {
            if (appId === root.appId) {
                root.activate();
                root.handleRoute(name, params);
            }
        }
    }

    Connections {
        target: Permissions

        function onPermissionGranted(appId, permission) {
            if (appId === root.appId && permission === "contacts")
                root.hasContactsPermission = true;
        }
        function onPermissionDenied(appId, permission) {
            if (appId === root.appId && permission === "contacts")
                root.hasContactsPermission = false;
        }
    }

    Component.onCompleted: {
        if (!emergencyOnly && Permissions.hasPermission(appId, "contacts"))
            hasContactsPermission = true;
        if (Telephony.callState === "active") {
            callNumber = Telephony.activeNumber;
            callName = contactName(callNumber);
            callStartedAt = Date.now();
            showCallPage();
        }
        if (route === "/call" || route === "history" || route === "/contact/save" || route === "/contact") {
            let params = {};
            try {
                params = JSON.parse(routeParams || "{}");
            } catch (e) {}
            Qt.callLater(handleRoute, route, params);
        }
    }
}
