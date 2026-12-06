pragma Singleton
import QtQml
import QtQml.Models

// The lock screen's cards as notifications.rs stacks them, over the
// NotificationService stub's rows.
ListModel {
    id: model

    property string openApp: ""
    property bool active: false
    property Connections follow: Connections {
        function onCountChanged() {
            model.sync();
        }
        function onDataChanged() {
            model.sync();
        }

        target: NotificationService
    }

    function stacks() {
        const groups = new Map();
        for (let i = 0; i < NotificationService.count; i++) {
            const n = NotificationService.get(i);
            if (n.isRead)
                continue;
            const appId = n.appId || "other";
            if (!groups.has(appId))
                groups.set(appId, []);
            groups.get(appId).push({
                "notifId": n.id,
                "appId": appId,
                "icon": n.icon || "bell",
                "title": n.title,
                "body": n.body,
                "timestamp": n.timestamp
            });
        }
        const stacks = [...groups.values()];
        for (const stack of stacks) {
            stack.sort((a, b) => b.timestamp - a.timestamp);
            stack.forEach((n, i) => {
                n.stackIndex = i;
                n.stackSize = stack.length;
            });
        }
        return stacks.sort((a, b) => b[0].timestamp - a[0].timestamp);
    }

    function ids(appId) {
        const stack = stacks().find(s => s[0].appId === appId);
        return stack ? stack.map(n => n.notifId) : [];
    }

    function sync() {
        if (!active)
            return;
        const all = stacks();
        if (openApp !== "" && !all.some(s => s[0].appId === openApp)) {
            openApp = "";
            return;
        }
        const cards = [];
        all.forEach(s => cards.push(...(s[0].appId === openApp ? s : [s[0]])));
        const shown = new Set(cards.map(c => c.notifId));
        for (let i = count - 1; i >= 0; i--) {
            if (!shown.has(get(i).notifId))
                remove(i);
        }
        cards.forEach((card, i) => {
            let at = i;
            while (at < count && get(at).notifId !== card.notifId)
                at++;
            if (at === count) {
                insert(i, card);
                return;
            }
            if (at !== i)
                move(at, i, 1);
            for (const key in card) {
                if (get(i)[key] !== card[key])
                    setProperty(i, key, card[key]);
            }
        });
    }

    onOpenAppChanged: sync()
    onActiveChanged: sync()
}
