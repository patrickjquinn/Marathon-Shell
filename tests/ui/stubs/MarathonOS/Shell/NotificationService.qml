pragma Singleton
import QtQml.Models

ListModel {
    property int unreadCount: 0
    property var read: []
    property var clicked: []
    property var notifications: []
    property var dismissed: []
    property bool dismissedAll: false
    property var triggered: []
    property var replies: []
    property var sourceNames: ({})
    property var sent: []
    signal notificationDismissed(int id)
    signal notificationReceived(var notification)
    function addNotification(appId, title, body, icon) {
        append({
            id: count + 1,
            appId: appId,
            title: title,
            body: body,
            icon: icon,
            timestamp: Date.now(),
            isRead: false,
            ongoing: false,
            progress: -1,
            day: ""
        });
    }
    function sendNotification(appId, title, body, options) {
        sent = sent.concat([
            {
                appId: appId,
                title: title,
                options: options
            }
        ]);
    }
    function dismissTagged(appId, tag) {
        dismissed = dismissed.concat([appId + ":" + tag]);
    }
    function markAsRead(id) {
        read = read.concat([id]);
    }
    function sources() {
        const out = [];
        for (let i = 0; i < count; i++) {
            const n = get(i);
            let s = out.find(o => o.appId === n.appId);
            if (!s) {
                s = {
                    appId: n.appId,
                    name: sourceNames[n.appId] || "",
                    unread: 0
                };
                out.push(s);
            }
            if (!n.isRead)
                s.unread++;
        }
        return out;
    }
    function getNotificationCountForApp(appId) {
        return notifications.filter(n => n.appId === appId && !n.read).length;
    }
    function clickNotification(id) {
        clicked = clicked.concat([id]);
    }
    function triggerAction(id, key) {
        triggered = triggered.concat([id + ":" + key]);
    }
    function reply(id, text) {
        replies = replies.concat([id + ":" + text]);
    }
    function dismissNotification(id) {
        dismissed = dismissed.concat([id]);
    }
    function dismissAllNotifications() {
        dismissedAll = true;
    }
}
