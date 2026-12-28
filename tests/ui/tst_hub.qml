import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica
import "../../shell/qml/components"

TestCase {
    id: tc

    name: "Hub"
    when: windowShown

    Window {
        id: window

        width: 540
        height: 1140
        visible: true

        MarathonHub {
            id: hub

            anchors.fill: parent
        }
    }

    SignalSpy {
        id: closedSpy

        target: hub
        signalName: "closed"
    }

    function init() {
        NotificationService.clear();
        NotificationService.read = [];
        NotificationService.clicked = [];
        NotificationService.dismissed = [];
        NotificationService.dismissedAll = false;
        NotificationService.triggered = [];
        NotificationService.replies = [];
        NotificationService.sourceNames = {};
        AppModel.names = {};
        NavigationRouter.deepLinks = [];
        closedSpy.clear();
        hub.isInPeekMode = false;
        hub.filterApp = "";
        hub.unreadOnly = false;
        window.width = 540;
    }

    // Every role the delegate reads, since a ListView sees only the roles
    // its first row had.
    function addNotification(id, appId, icon, daysAgo) {
        NotificationService.append({
            id: id,
            appId: appId,
            title: "Ada",
            body: "Hi",
            icon: icon || "",
            timestamp: Date.now(),
            isRead: false,
            ongoing: false,
            progress: -1,
            day: isoDay(daysAgo || 0)
        });
        hub.refreshSources();
    }

    function isoDay(daysAgo) {
        const d = new Date();
        d.setDate(d.getDate() - daysAgo);
        return Qt.formatDate(d, "yyyy-MM-dd");
    }

    function test_syncedEventsJoinTheAgenda() {
        CalendarEventsClient.events = [
            {
                id: "dav:x",
                title: "Synced standup",
                date: isoDay(0),
                time: "09:00",
                endDate: isoDay(0),
                endTime: "09:15",
                allDay: false,
                recurring: "none",
                readOnly: true
            }
        ];
        tryVerify(() => hub.agenda.some(e => e.title === "Synced standup"));
        const before = CalendarEventsClient.refreshes;
        hub.visible = false;
        hub.visible = true;
        compare(CalendarEventsClient.refreshes, before + 1);
        CalendarEventsClient.events = [];
        tryVerify(() => !hub.agenda.some(e => e.title === "Synced standup"));
    }

    function test_dayLabels() {
        compare(hub.dayLabel(isoDay(0)), "Today");
        compare(hub.dayLabel(isoDay(1)), "Yesterday");
        const three = new Date();
        three.setDate(three.getDate() - 3);
        compare(hub.dayLabel(isoDay(3)), Qt.locale().dayName(three.getDay(), Locale.LongFormat));
        const ten = new Date();
        ten.setDate(ten.getDate() - 10);
        compare(hub.dayLabel(isoDay(10)), Qt.formatDate(ten, "d MMMM"));
    }

    // A row keeps its delegate for as long as the shell runs.
    function test_agesAndDaysMoveOn() {
        const now = Date.now();
        const label = () => hub.relativeTime(now - 2 * 3600000);
        const stale = () => hub.refreshedAt = now - 2 * 3600000;
        stale();
        compare(label(), "now");
        SystemStatusStore.timeString = "07:01";
        tryVerify(() => label() === "2h");
        hub.visible = false;
        stale();
        SystemStatusStore.timeString = "07:02";
        wait(0);
        compare(label(), "now");
        hub.visible = true;
        compare(label(), "2h");
        hub.refreshedAt = now + 86400000;
        compare(hub.dayLabel(isoDay(0)), "Yesterday");
        hub.refreshedAt = now;
        SystemStatusStore.timeString = "07:00";
    }

    function test_filtersOnlyWithMoreThanOneApp() {
        const filters = findChild(hub, "hubFilters");
        addNotification(1, "mail");
        addNotification(2, "mail");
        verify(!filters.visible);
        addNotification(3, "messages");
        verify(filters.visible);
        compare(hub.sources.map(s => s.app), ["mail", "messages"]);
        compare(hub.sources[0].unread, 2);
    }

    function test_aChipStaysWhenItsCountChanges() {
        addNotification(1, "mail");
        addNotification(2, "messages");
        const chips = findChild(hub, "hubChips");
        const mail = chips.itemAt(0);
        addNotification(3, "mail");
        tryVerify(() => hub.sources[0].unread === 2);
        verify(chips.itemAt(0) === mail);
        verify(mail.text.endsWith(" 2"));
    }

    function test_filterNarrowsToOneApp() {
        addNotification(1, "mail");
        addNotification(2, "messages");
        addNotification(3, "mail");
        const list = findChild(hub, "hubList");
        compare(list.count, 3);
        hub.filterApp = "mail";
        tryCompare(list, "count", 2);
        hub.filterApp = "";
        tryCompare(list, "count", 3);
    }

    function test_filterClearsWhenItsAppIsGone() {
        addNotification(1, "mail");
        addNotification(2, "messages");
        hub.filterApp = "messages";
        NotificationService.remove(1);
        hub.refreshSources();
        compare(hub.filterApp, "");
    }

    function markRead(id) {
        for (let i = 0; i < NotificationService.count; i++) {
            if (NotificationService.get(i).id === id)
                NotificationService.setProperty(i, "isRead", true);
        }
        hub.refreshSources();
    }

    function test_unreadCombinesWithTheSource() {
        addNotification(1, "mail");
        addNotification(2, "messages");
        addNotification(3, "mail");
        markRead(3);
        const list = findChild(hub, "hubList");
        hub.unreadOnly = true;
        tryCompare(list, "count", 2);
        hub.filterApp = "mail";
        tryCompare(list, "count", 1);
        hub.unreadOnly = false;
        tryCompare(list, "count", 2);
    }

    function test_unreadIsOfferedForOneAppWithSomethingRead() {
        const filters = findChild(hub, "hubFilters");
        addNotification(1, "mail");
        addNotification(2, "mail");
        verify(!filters.visible);
        markRead(1);
        verify(filters.visible);
        const chip = findChild(hub, "unreadChip");
        chip.clicked(null);
        verify(hub.unreadOnly);
        tryCompare(findChild(hub, "hubList"), "count", 1);
    }

    function test_nothingUnreadSaysSo() {
        addNotification(1, "mail");
        markRead(1);
        hub.unreadOnly = true;
        const empty = findChild(hub, "hubEmpty");
        tryVerify(() => empty.visible);
        compare(empty.text, "Nothing unread");
    }

    function test_newestNotificationsReturnsToTheTop() {
        for (let i = 1; i <= 30; i++)
            addNotification(i, i % 2 ? "mail" : "messages");
        const list = findChild(hub, "hubList");
        const newest = findChild(hub, "newestNotifications");
        list.forceLayout();
        verify(!newest.visible);
        list.contentY = list.originY + list.contentHeight - list.height;
        tryVerify(() => newest.visible);
        newest.clicked(null);
        tryCompare(list, "contentY", list.originY);
        verify(!newest.visible);
        list.forceLayout();
        compare(list.itemAtIndex(0).y - list.contentY >= 0, true);
    }

    function test_aTabletShowsASourceRail() {
        addNotification(1, "mail");
        addNotification(2, "messages");
        const rail = findChild(hub, "hubRail");
        verify(!rail.visible);
        window.width = 1280;
        tryVerify(() => hub.showRail);
        verify(rail.visible);
        verify(!findChild(hub, "hubFilters").visible);
        const list = findChild(hub, "hubList");
        compare(list.x, rail.width);
        const sources = findChild(hub, "railSources");
        tryCompare(sources, "count", 2);
        sources.itemAt(1).clicked(null);
        compare(hub.filterApp, "messages");
        tryCompare(list, "count", 1);
        findChild(hub, "railUnread").clicked(null);
        verify(hub.unreadOnly);
        hub.isInPeekMode = true;
        verify(!rail.visible);
    }

    readonly property string redPixels: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAYAAACp8Z5+AAAAEklEQVR4nGP4z8DwHxkzkC4AADxAH+HggXe0AAAAAElFTkSuQmCC"

    // Newest first: the last one added is row 0.
    function row(i) {
        const list = findChild(hub, "hubList");
        list.forceLayout();
        return list.itemAtIndex(i);
    }

    // An app's own "..." where the snippet is cut takes no "…" after it.
    function test_anAppsOwnEllipsisIsNotDoubled() {
        const preview = body => {
            NotificationService.clear();
            addNotification(1, "mail");
            NotificationService.setProperty(0, "body", body);
            const label = findChild(row(0), "hubRowSnippet");
            tryCompare(label, "text", body);
            verify(label.truncated, body);
            return label.elide;
        };
        compare(preview("Issue moved...\nSam replied...\nand more"), Text.ElideNone);
        compare(preview("Issue moved...\nSam replied\nand more"), Text.ElideRight);
        compare(preview("Sam:\n" + "wait... ".repeat(40)), Text.ElideNone);
        compare(preview("Sam:\n" + "wait ".repeat(40)), Text.ElideRight);
    }

    // clickNotification opens the app; the Hub must not too.
    function test_tapClicksTheNotificationOnce() {
        addNotification(42, "messages");
        tryVerify(() => row(0));
        mouseClick(row(0));
        compare(NotificationService.clicked, [42]);
        compare(NotificationService.read, [42]);
        compare(NavigationRouter.deepLinks.length, 0);
    }

    function test_tapInPeekClosesIt() {
        hub.isInPeekMode = true;
        addNotification(-3, "phone");
        tryVerify(() => row(0));
        mouseClick(row(0));
        compare(NotificationService.clicked, [-3]);
        compare(closedSpy.count, 1);
    }

    function test_tapWithoutAppMarksRead() {
        addNotification(7, "");
        tryVerify(() => row(0));
        mouseClick(row(0));
        compare(NotificationService.read, [7]);
        compare(NavigationRouter.deepLinks.length, 0);
    }

    function swipe(item, fraction) {
        const y = item.height / 2;
        mousePress(item, 2, y);
        for (let i = 1; i <= 10; i++)
            mouseMove(item, 2 + item.width * fraction * i / 10, y);
        mouseRelease(item, 2 + item.width * fraction, y);
    }

    // Initials are letters: an emoji, a flag or a ZWJ sequence is skipped
    // whole, never cut into half a surrogate pair.
    function test_monogramSkipsEmoji() {
        compare(hub.monogramFor("Ada Lovelace", "x"), "AL");
        compare(hub.monogramFor("ada", "x"), "AD");
        compare(hub.monogramFor("😀🚀🇮🇪❤️", "x"), "·");
        compare(hub.monogramFor("🇮🇪 Seán Ó Dálaigh", "x"), "SD");
        compare(hub.monogramFor("😀Ann", "x"), "AN");
        compare(hub.monogramFor("Ann 🚀", "x"), "AN");
        compare(hub.monogramFor("👨‍👩‍👧 Family", "x"), "FA");
        compare(hub.monogramFor("❤️ Émile", "x"), "ÉM");
    }

    function test_accountIsTheSendersAppName() {
        AppModel.names = {
            "email": "Mail"
        };
        addNotification(1, "email");
        addNotification(2, "signal");
        tryVerify(() => row(1));
        compare(row(0).account, "Signal");
        compare(row(1).account, "Mail");
    }

    function test_historyUsesReadableNamesWithoutInstalledApps() {
        addNotification(1, "deckard.com.nononsenseapps.feeder");
        addNotification(2, "org.kde.itinerary");
        tryVerify(() => row(1));
        compare(row(0).account, "Itinerary");
        compare(row(1).account, "Feeder");
        compare(hub.sources.map(s => s.label), ["Feeder", "Itinerary"]);
    }

    function test_androidAndDesktopAliasesUseRegistryNames() {
        AppModel.names = {
            "deckard.com.zhiliaoapp.musically": "TikTok",
            "org.gnome.Maps": "Maps"
        };
        compare(hub.sourceLabel("com.zhiliaoapp.musically", ""), "TikTok");
        compare(hub.sourceLabel("waydroid.com.zhiliaoapp.musically", ""), "TikTok");
        compare(hub.sourceLabel("org.gnome.Maps.desktop", ""), "Maps");
    }

    function test_senderDisplayNameSurvivesAppRemoval() {
        NotificationService.sourceNames = {
            "org.example.client": "Pocket Reader"
        };
        addNotification(1, "org.example.client");
        tryVerify(() => row(0));
        compare(row(0).account, "Pocket Reader");
    }

    function test_registryReloadUpdatesNamesWithoutCountChange() {
        AppModel.names = {
            "org.example.other": "Other"
        };
        addNotification(1, "org.example.client");
        tryVerify(() => row(0));
        compare(row(0).account, "Client");
        AppModel.names = {
            "org.example.client": "Reader"
        };
        AppModel.modelReset();
        tryCompare(row(0), "account", "Reader");
        compare(hub.sources[0].label, "Reader");
    }

    function test_swipeRightDismisses() {
        addNotification(5, "messages");
        tryVerify(() => row(0));
        swipe(row(0), 0.6);
        tryCompare(NotificationService, "dismissed", [5]);
        compare(NotificationService.clicked, []);
    }

    function test_shortSwipeSnapsBack() {
        addNotification(6, "messages");
        tryVerify(() => row(0));
        swipe(row(0), 0.15);
        wait(50);
        compare(NotificationService.dismissed, []);
        compare(NotificationService.clicked, []);
    }

    // A picture the sender sent (image-data, image-path) replaces the
    // monogram; an icon name keeps it.
    function test_rowShowsTheNotificationsPicture() {
        addNotification(1, "messages", redPixels);
        addNotification(2, "messages", "bell");
        tryVerify(() => row(1));
        tryVerify(() => findChild(row(1), "hubRowImage").hasImage);
        verify(!findChild(row(0), "hubRowImage").hasImage);
    }

    // A system notice names no sender, so its glyph stands in, as on the
    // lock screen; a message keeps its sender's monogram.
    function test_systemNotificationShowsItsGlyph() {
        NotificationService.append({
            id: 3,
            appId: "Software update",
            title: "Restart to finish updating",
            body: "",
            icon: "marathon-mark",
            timestamp: Date.now(),
            isRead: false
        });
        addNotification(4, "messages", "message-circle");
        tryVerify(() => row(1));
        verify(findChild(row(1), "hubRowImage").visible);
        verify(!findChild(row(1), "hubRowMonogram").visible);
        verify(!findChild(row(0), "hubRowImage").visible);
        verify(findChild(row(0), "hubRowMonogram").visible);
    }

    // ListModel can't hold the actions list, so the row gets it directly.
    function test_rowActionButtons() {
        addNotification(5, "messages");
        tryVerify(() => row(0));
        row(0).actions = [
            {
                "key": "default",
                "label": "Open"
            },
            {
                "key": "snooze",
                "label": "Snooze"
            }
        ];
        const actions = findChild(row(0), "hubRowActions");
        compare(actions.buttons.map(b => b.key), ["snooze"]);
        waitForPolish(actions);
        mouseClick(findChild(actions, "notificationAction-snooze"));
        compare(NotificationService.triggered, ["5:snooze"]);
        compare(NotificationService.clicked, []);
        mouseClick(row(0), row(0).width / 2, 10);
        compare(NotificationService.clicked, [5]);
    }

    // A row that arrives with buttons while the Hub is open pushes the rows
    // below it clear of them, also when its app brings the filter chips.
    function test_aNewRowMakesRoomForItsButtons() {
        const list = findChild(hub, "hubList");
        const snooze = [
            {
                "key": "snooze",
                "label": "Snooze"
            }
        ];
        // Yesterday's row: the new ones open a "Today" section above it.
        NotificationService.append({
            id: 1,
            appId: "messages",
            title: "Ada",
            body: "Hi",
            icon: "",
            timestamp: Date.now() - 86400000,
            isRead: false,
            ongoing: false,
            progress: -1,
            day: isoDay(1)
        });
        hub.refreshSources();
        tryVerify(() => row(0));
        row(0).actions = snooze;
        wait(400);
        for (let id = 2; id <= 6; id++) {
            NotificationService.insert(0, {
                id: id,
                appId: id === 2 ? "mail" : "messages",
                title: "Bob" + id,
                body: "Yo",
                icon: "",
                timestamp: Date.now(),
                isRead: false,
                ongoing: false,
                progress: -1,
                day: isoDay(0)
            });
            hub.refreshSources();
            // The real model has the actions when the row is made.
            list.forceLayout();
            list.itemAtIndex(0).actions = snooze;
            wait(50);
        }
        wait(MMotion.moderate + 300);
        // As drawn: no forceLayout, which would hide a stale layout.
        for (let i = 0; i + 1 < list.count; i++) {
            const above = list.itemAtIndex(i);
            const below = list.itemAtIndex(i + 1);
            verify(above.height > Silica.Theme.itemSizeLarge, i + ": " + above.height);
            verify(below.y >= above.y + above.height - 0.5, i + ": " + below.y + " < " + (above.y + above.height));
        }
    }

    // The model hands its actions as a sequence, not a JS array (an Android
    // app's chat through deckardd showed only "Mark read").
    function test_rowRepliesInlineFromAnySequence() {
        addNotification(13, "messages");
        tryVerify(() => row(0));
        row(0).actions = new Set([
            {
                "key": "mark-read",
                "label": "Mark read"
            },
            {
                "key": "inline-reply",
                "label": "Reply"
            }
        ]);
        verify(row(0).canReply);
        compare(findChild(row(0), "hubRowActions").buttons.map(b => b.key), ["inline-reply", "mark-read"]);
    }

    // An inline-reply sender's row offers Reply, as its banner does.
    function test_rowRepliesInline() {
        addNotification(12, "messages");
        tryVerify(() => row(0));
        row(0).actions = [
            {
                "key": "inline-reply",
                "label": "Reply"
            },
            {
                "key": "mark-read",
                "label": "Mark read"
            }
        ];
        const actions = findChild(row(0), "hubRowActions");
        compare(actions.buttons.map(b => b.key), ["inline-reply", "mark-read"]);
        const replied = createTemporaryObject(spyComponent, tc, {
            target: row(0),
            signalName: "replied"
        });
        waitForPolish(actions);
        mouseClick(findChild(actions, "notificationAction-inline-reply"));
        const field = findChild(row(0), "hubRowReplyField");
        tryVerify(() => field.visible);
        verify(!actions.visible);
        field.text = "On my way";
        const send = findChild(row(0), "hubRowReplySend");
        tryVerify(() => send.enabled && send.width > 0 && send.height > 0);
        waitForPolish(send.parent);
        mouseClick(send);
        compare(replied.count, 1);
        compare(replied.signalArguments[0][0], "On my way");
        compare(NotificationService.replies, ["12:On my way"]);
        verify(!field.visible);
        compare(NotificationService.triggered, []);
        compare(NotificationService.clicked, []);
    }

    // The field takes the keys typed after Reply, and a tap on it is the
    // field's, not the row's (which would open the app).
    function test_replyFieldTakesTyping() {
        addNotification(14, "messages");
        tryVerify(() => row(0));
        row(0).actions = [
            {
                "key": "inline-reply",
                "label": "Reply"
            }
        ];
        hub.Window.window.requestActivate();
        // active is also true while a transient parent has focus.
        tryVerify(() => hub.Window.window.activeFocusItem !== null);
        const actions = findChild(row(0), "hubRowActions");
        const activated = createTemporaryObject(spyComponent, tc, {
            target: row(0),
            signalName: "activated"
        });
        waitForPolish(actions);
        mouseClick(findChild(actions, "notificationAction-inline-reply"));
        const field = findChild(row(0), "hubRowReplyField");
        tryVerify(() => field.activeFocus);
        keyClick("O");
        keyClick("k");
        compare(field.text, "Ok");
        waitForPolish(field.parent);
        mouseClick(field);
        compare(activated.count, 0);
        const fx = field.width / 2, fy = field.height / 2;
        touchEvent(field).press(0, field, fx, fy).commit();
        touchEvent(field).release(0, field, fx, fy).commit();
        compare(activated.count, 0);
        verify(field.activeFocus);
        tryVerify(() => findChild(row(0), "hubRowReplySend").enabled);
    }

    Component {
        id: spyComponent

        SignalSpy {}
    }

    function addProgress(id, progress) {
        NotificationService.append({
            id: id,
            appId: "Software update",
            title: "Downloading Marathon OS 26101801",
            body: "42%",
            icon: "marathon-mark",
            timestamp: Date.now(),
            isRead: false,
            ongoing: true,
            progress: progress
        });
    }

    // An ongoing row draws its progress, stays put under a swipe and
    // still opens on a tap.
    function test_ongoingRowShowsProgress() {
        addProgress(9, 0.42);
        tryVerify(() => row(0));
        verify(row(0).ongoing);
        const bar = findChild(row(0), "hubRowProgress");
        verify(bar.visible);
        const fill = findChild(row(0), "hubRowProgressFill");
        tryVerify(() => Math.abs(fill.width - fill.parent.width * 0.42) < 1);

        swipe(row(0), 0.6);
        wait(50);
        compare(NotificationService.dismissed, []);
        mouseClick(row(0));
        compare(NotificationService.clicked, [9]);
    }

    function test_unknownProgressFillsAQuarter() {
        addProgress(10, -1);
        tryVerify(() => row(0));
        const fill = findChild(row(0), "hubRowProgressFill");
        compare(fill.width, fill.parent.width / 4);
    }

    function test_plainRowHasNoProgress() {
        addNotification(11, "messages");
        tryVerify(() => row(0));
        verify(!row(0).ongoing);
        verify(!findChild(row(0), "hubRowProgress").visible);
    }

    function test_clearAll() {
        addNotification(8, "messages");
        const item = findChild(hub, "clearNotifications");
        verify(item);
        item.clicked();
        verify(NotificationService.dismissedAll);
    }

    function visibleSeparators(item, count) {
        let n = 0;
        for (const child of item.children) {
            // Rows in the reuse pool, or of a model cleared a moment ago,
            // are culled, not hidden.
            if (child.index !== undefined && (child.index < 0 || child.index >= count))
                continue;
            if (child.objectName === "hubRowSeparator" && child.visible)
                n++;
            n += visibleSeparators(child, count);
        }
        return n;
    }

    // A line between the rows of a day, none after a day's last row.
    function test_separatorsOnlyBetweenRowsOfADay() {
        addNotification(1, "mail");
        addNotification(2, "mail");
        addNotification(3, "mail", "", 1);
        const list = findChild(hub, "hubList");
        tryCompare(list, "count", 3);
        tryVerify(() => visibleSeparators(list.contentItem, list.count) === 1, 2000, "one line, between today's two rows");
    }

    // The trackpad steps down the rows, opens the selected one, and hands a
    // step right on to the page view.
    function test_trackpadSelectsRows() {
        hub.selected = -1;
        addNotification(1, "mail");
        addNotification(2, "mail");
        const list = findChild(hub, "hubList");
        tryCompare(list, "count", 2);
        compare(hub.trackpadStep(0, 0), 0);
        compare(hub.selected, 0);
        compare(hub.trackpadStep(0, 1), 0);
        compare(hub.selected, 1);
        compare(hub.trackpadStep(0, 1), 0);
        compare(hub.selected, 1);
        compare(hub.trackpadStep(-1, 0), 0);
        compare(hub.trackpadStep(1, 0), 1);
        hub.trackpadActivate();
        compare(NotificationService.clicked.length, 1);
        compare(hub.selected, -1);
    }
}
