pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import QtQml.Models
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica
import "../core/Agenda.js" as Agenda
import "../core/Clock.js" as Clock
import "../ui/PhosphorGlyphs.js" as Phosphor

// The Hub: today's date and calendar agenda,
// then the notifications by day, on the lightly frosted ambience. Like
// BB10's Hub it narrows to one source, here with a row of filter chips, or
// on a tablet a rail of sources beside the list.
Rectangle {
    id: hub

    property bool isInPeekMode: false
    // Peeking over the screen, what it frosts, bottom to top; empty, the ambience.
    property var backdrops: []
    // As a page, it frosts only while on screen.
    property bool frostShown: true
    readonly property bool onScreen: visible && frostShown
    // What the ages and day headings are measured from.
    property double refreshedAt: Date.now()
    property var agenda: []
    // An app id narrows the list to that app; "" shows everything.
    property string filterApp: ""
    // Only what hasn't been read; with filterApp, that app's.
    property bool unreadOnly: false
    // The apps with notifications, newest first: { app, label, unread }.
    property var sources: []
    readonly property bool hasRead: NotificationService.count > sources.reduce((n, s) => n + s.unread, 0)
    // Wide enough for the sources to stay beside the list.
    readonly property bool showRail: !isInPeekMode && width >= 680 * Constants.scaleFactor && (sources.length > 1 || hasRead || unreadOnly)

    function refreshSources() {
        const apps = NotificationService.sources();
        sources = apps.map(s => ({
                    "app": s.appId,
                    "label": sourceLabel(s.appId, s.name || ""),
                    "unread": s.unread
                }));
        if (filterApp !== "" && !apps.some(s => s.appId === filterApp))
            filterApp = "";
    }

    // "Today", "Yesterday", a weekday within the week, then the date.
    function dayLabel(day) {
        const date = new Date(day + "T00:00:00");
        const today = new Date(refreshedAt);
        today.setHours(0, 0, 0, 0);
        const days = Math.round((today - date) / 86400000);
        if (days <= 0)
            return qsTr("Today");
        if (days === 1)
            return qsTr("Yesterday");
        if (days < 7)
            return Qt.locale().dayName(date.getDay(), Locale.LongFormat);
        //: Qt date format pattern: keep the letters d, M, y; reorder or add separators only. Day and month for notification group headings, e.g. 26 October
        return Qt.formatDate(date, qsTr("d MMMM"));
    }
    readonly property bool overlayOpen: weatherSheet.open

    // Back: true when it closed the weather.
    function closeOverlay() {
        return weatherSheet.back();
    }

    function dismissOverlay() {
        weatherSheet.open = false;
    }

    function refreshAgenda() {
        let events = SettingsManagerCpp.get("calendar/events", []);
        if (typeof events === "string") {
            try {
                events = JSON.parse(events);
            } catch (e) {
                events = [];
            }
        }
        hub.agenda = Agenda.forDay(events.concat(CalendarEventsClient.events), new Date());
    }

    onOnScreenChanged: {
        if (onScreen)
            refreshedAt = Date.now();
    }
    onVisibleChanged: {
        if (visible) {
            list.contentY = list.originY;
            list.atTop = true;
            refreshAgenda();
            WeatherClient.refresh();
            CalendarEventsClient.refresh();
        } else {
            dismissOverlay();
        }
    }
    Component.onCompleted: {
        refreshAgenda();
        WeatherClient.refresh();
        refreshSources();
    }

    Connections {
        target: SystemStatusStore
        enabled: hub.onScreen
        function onTimeStringChanged() {
            hub.refreshedAt = Date.now();
        }
    }

    Connections {
        target: CalendarEventsClient
        function onEventsChanged() {
            hub.refreshAgenda();
        }
    }

    Connections {
        target: NotificationService
        function onRowsInserted() {
            Qt.callLater(hub.refreshSources);
        }
        function onRowsRemoved() {
            Qt.callLater(hub.refreshSources);
        }
        function onModelReset() {
            Qt.callLater(hub.refreshSources);
        }
    }

    Connections {
        target: AppModel
        function onCountChanged() {
            Qt.callLater(hub.refreshSources);
        }
        function onRowsInserted() {
            Qt.callLater(hub.refreshSources);
        }
        function onRowsRemoved() {
            Qt.callLater(hub.refreshSources);
        }
        function onDataChanged() {
            Qt.callLater(hub.refreshSources);
        }
    }

    SortFilterProxyModel {
        id: shownNotifications

        model: NotificationService
        filters: [
            ValueFilter {
                roleName: "appId"
                value: hub.filterApp
                enabled: hub.filterApp !== ""
            },
            ValueFilter {
                roleName: "isRead"
                value: false
                enabled: hub.unreadOnly
            }
        ]
        // Newest first; the same second, the later one first.
        sorters: [
            RoleSorter {
                roleName: "timestamp"
                sortOrder: Qt.DescendingOrder
            },
            RoleSorter {
                roleName: "id"
                sortOrder: Qt.DescendingOrder
            }
        ]
    }

    // clickNotification opens the sender's app, if one is installed.
    function openNotification(notifId, appId) {
        NotificationService.clickNotification(notifId);
        NotificationService.markAsRead(notifId);
        if (appId && isInPeekMode)
            closed();
    }

    signal closed

    // The trackpad's selection: a row, -1 for none.
    property int selected: -1

    // One step of the trackpad down the rows. The first only shows the
    // selection; a step right returns 1 for the page view to move on, else 0.
    function trackpadStep(dx, dy) {
        if (dx > 0)
            return dx;
        if (list.count === 0)
            return 0;
        if (selected < 0 || selected >= list.count) {
            selected = Math.max(0, list.indexAt(list.width / 2, list.contentY + list.height / 4));
            list.positionViewAtIndex(selected, ListView.Contain);
            return 0;
        }
        const next = Math.max(0, Math.min(list.count - 1, selected + dy));
        if (next !== selected) {
            selected = next;
            list.positionViewAtIndex(next, ListView.Contain);
            HapticManager.light();
        }
        return 0;
    }

    function trackpadActivate() {
        const row = list.itemAtIndex(selected) as MHubRow;
        if (row === null) {
            trackpadStep(0, 0);
            return;
        }
        selected = -1;
        row.activated();
    }

    // The screen it peeks over, frosted live, or the ambience.
    color: "transparent"

    // Over the whole scene, sampled where the Hub lies, so it stays put
    // while the peek slides the Hub.
    FrostedBackdrop {
        id: frost

        anchors.fill: parent
        visible: supported && hub.backdrops.length > 0 && hub.frostShown
        sources: hub.backdrops
        region: Qt.rect(0, 0, ambience.width, ambience.height)
        light: AmbienceService.light
        tone: ambience.tone
    }

    // The scene's size, not the hub's: each new size reloads the blurred
    // wallpaper.
    KeelAmbienceBackground {
        id: ambience

        visible: !frost.visible
        width: hub.Window.contentItem ? hub.Window.contentItem.width : 0
        height: hub.Window.contentItem ? hub.Window.contentItem.height : 0
        wallpaper: AmbienceService.wallpaperUrl
        toneOpacity: 0.4
        light: AmbienceService.light
        brightest: AmbienceService.brightest
        darkest: AmbienceService.darkest
    }

    component RailItem: Silica.BackgroundItem {
        id: railItem

        property alias text: railLabel.text
        property int unread: 0
        property bool chosen: false

        width: parent.width
        Accessible.name: unread > 0 ? text + " " + unread : text
        Accessible.selected: chosen

        Rectangle {
            anchors.fill: parent
            anchors.leftMargin: Silica.Theme.paddingSmall
            anchors.rightMargin: Silica.Theme.paddingSmall
            radius: Silica.Theme.paddingMedium
            visible: railItem.chosen
            color: railItem.highlightedColor
        }

        Silica.Label {
            id: railLabel

            x: Silica.Theme.horizontalPageMargin
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - 2 * x - (railCount.visible ? railCount.width + Silica.Theme.paddingSmall : 0)
            truncationMode: Silica.TruncationMode.Fade
            color: railItem.chosen ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
        }
        Silica.Label {
            id: railCount

            anchors.right: parent.right
            anchors.rightMargin: Silica.Theme.horizontalPageMargin
            anchors.verticalCenter: parent.verticalCenter
            visible: railItem.unread > 0
            text: railItem.unread
            font.pixelSize: Silica.Theme.fontSizeSmall
            color: Silica.Theme.highlightColor
        }
    }

    // On a tablet the sources stay put beside the list: the same filters
    // as the chips.
    Flickable {
        id: rail

        objectName: "hubRail"
        visible: hub.showRail
        width: visible ? Math.min(hub.width * 0.3, 4 * Silica.Theme.itemSizeLarge) : 0
        height: parent.height
        topMargin: Constants.statusBarHeight + Silica.Theme.paddingLarge
        contentHeight: railColumn.height
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        Column {
            id: railColumn

            width: rail.width

            RailItem {
                objectName: "railUnread"
                text: qsTr("Unread")
                chosen: hub.unreadOnly
                onClicked: hub.unreadOnly = !hub.unreadOnly
            }
            RailItem {
                text: qsTr("All")
                chosen: hub.filterApp === ""
                onClicked: hub.filterApp = ""
            }
            Repeater {
                objectName: "railSources"
                model: hub.showRail ? hub.sources.length : 0

                RailItem {
                    required property int index
                    readonly property var source: hub.sources[index]

                    text: source?.label ?? ""
                    unread: source?.unread ?? 0
                    chosen: hub.filterApp === source?.app
                    onClicked: hub.filterApp = chosen ? "" : source.app
                }
            }
        }
    }

    Silica.SilicaListView {
        id: list

        objectName: "hubList"
        anchors.fill: parent
        anchors.leftMargin: rail.width
        clip: true
        model: shownNotifications
        spacing: 0
        // cacheBuffer must be non-negative — the height transition
        // through 0 during peek expand briefly produces an
        // intermediate that Qt complains about. Clamp to 0.
        cacheBuffer: Math.max(0, height * 2)
        reuseItems: true

        // At the top it stays at the top: a new row, or the filter chips
        // appearing once a second app posts, grow the list above its first
        // row and would push the date out of view.
        property bool atTop: true
        onMovementEnded: atTop = atYBeginning
        // A touch scroll puts the trackpad's selection away.
        onMovementStarted: hub.selected = -1
        onOriginYChanged: if (atTop)
            Qt.callLater(() => list.contentY = list.originY)

        add: Transition {
            NumberAnimation {
                property: "opacity"
                from: 0
                to: 1
                duration: MMotion.durationFor("entrance")
                easing.type: Easing.OutCubic
            }
        }

        // Rows make room for a new one; an interrupted add still ends opaque.
        // A dismissed row animates its own exit (MHubRow).
        displaced: Transition {
            NumberAnimation {
                property: "y"
                duration: MMotion.ms(MMotion.moderate)
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                property: "opacity"
                to: 1
                duration: MMotion.ms(MMotion.moderate)
                easing.type: Easing.OutCubic
            }
        }

        section.property: "day"
        section.delegate: Silica.SectionHeader {
            required property string section

            text: hub.dayLabel(section)
        }

        Silica.PullDownMenu {
            // The status bar is drawn over the Hub's top.
            topInset: Constants.statusBarHeight
            visible: list.count > 0

            Silica.MenuItem {
                objectName: "clearNotifications"
                text: qsTr("Clear notifications")
                onClicked: NotificationService.dismissAllNotifications()
            }
        }

        // ── Today: the date, then the calendar's agenda ─────────
        header: Column {
            id: header

            x: Silica.Theme.horizontalPageMargin
            width: list.width - 2 * x
            topPadding: Constants.statusBarHeight + Silica.Theme.paddingLarge
            spacing: Silica.Theme.paddingMedium
            bottomPadding: Silica.Theme.paddingLarge

            Silica.Label {
                width: parent.width
                // Re-read when the date string turns over at midnight.
                //: Qt date format pattern: keep the letters d, M, y; reorder or add separators only. Weekday, day and month for the date heading, e.g. Monday, 26 October
                text: Qt.formatDate(SystemStatusStore.dateString ? new Date() : new Date(), qsTr("dddd, d MMMM"))
                color: Silica.Theme.secondaryHighlightColor
                font.pixelSize: Silica.Theme.fontSizeSmall
            }

            HubWeather {
                id: hubWeather

                width: parent.width
                onOpenRequested: {
                    weatherSheet.open = true;
                    weatherSheet.choosing = hubWeather.current === null;
                }
            }

            Repeater {
                model: hub.agenda

                Item {
                    id: entry

                    required property var modelData

                    width: header.width
                    height: entryTitle.height + Silica.Theme.paddingSmall * 2

                    Rectangle {
                        width: Math.max(2, Math.round(Silica.Theme.paddingSmall / 3))
                        height: parent.height
                        color: Silica.Theme.highlightColor
                    }
                    Silica.Label {
                        id: entryTime

                        x: Silica.Theme.paddingMedium
                        width: Silica.Theme.itemSizeLarge
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.modelData.allDay ? qsTr("All day") : hub.agendaTime(entry.modelData.time)
                        color: Silica.Theme.secondaryColor
                        font.pixelSize: Silica.Theme.fontSizeExtraSmall
                    }
                    Silica.Label {
                        id: entryTitle

                        anchors.left: entryTime.right
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.modelData.title
                        truncationMode: Silica.TruncationMode.Fade
                    }
                }
            }

            // BB10's account list as chips: one per app, with what is
            // unread, after Unread. Only when there is something to choose.
            Flickable {
                objectName: "hubFilters"
                width: parent.width + Silica.Theme.horizontalPageMargin
                height: Silica.Theme.itemSizeExtraSmall
                contentWidth: chips.width
                flickableDirection: Flickable.HorizontalFlick
                boundsBehavior: Flickable.DragAndOvershootBounds
                clip: true
                visible: !hub.showRail && (hub.sources.length > 1 || hub.hasRead || hub.unreadOnly)

                Row {
                    id: chips

                    Silica.FilterChip {
                        objectName: "unreadChip"
                        text: qsTr("Unread")
                        checked: hub.unreadOnly
                        automaticCheck: false
                        onClicked: hub.unreadOnly = !hub.unreadOnly
                    }

                    Silica.FilterChip {
                        text: qsTr("All")
                        checked: hub.filterApp === ""
                        automaticCheck: false
                        onClicked: hub.filterApp = ""
                    }

                    // By count: a new count or name updates the chips, where a
                    // new array would make every one again on each notification.
                    Repeater {
                        objectName: "hubChips"
                        model: hub.sources.length

                        Silica.FilterChip {
                            required property int index
                            // Gone a moment before the chip is, as an app leaves.
                            readonly property var source: hub.sources[index]

                            text: source?.unread > 0 ? source.label + " " + source.unread : source?.label ?? ""
                            checked: hub.filterApp === source?.app
                            automaticCheck: false
                            onClicked: hub.filterApp = checked ? "" : source.app
                        }
                    }
                }
            }

            // Only when there is nothing at all: one quiet line.
            Silica.Label {
                width: parent.width
                objectName: "hubEmpty"
                visible: list.count === 0 && (hub.unreadOnly || hub.agenda.length === 0)
                text: hub.unreadOnly ? qsTr("Nothing unread") : qsTr("Nothing new")
                color: Silica.Theme.secondaryColor
                font.pixelSize: Silica.Theme.fontSizeSmall
            }
        }

        // In the pager the page bar sits over the bottom; the last row can
        // scroll clear of it.
        footer: Item {
            width: list.width
            height: hub.isInPeekMode ? Silica.Theme.paddingLarge : Silica.Theme.itemSizeMedium
        }

        delegate: MHubRow {
            required property var model
            required property int index
            required property string appId
            required property string title
            required property string body
            required property string icon
            required property var timestamp
            required property bool isRead

            width: list.width

            // The freedesktop app_name is a display name picked by the
            // sender -- "Messages", "Thunderbird". Fold it once here so
            // every helper below compares against the same key.
            readonly property string appKey: String(appId || "").toLowerCase()
            // People get their monogram; anything else its app, as BB10
            // marked each row with its service.
            readonly property bool fromPerson: ["messages", "phone", "call", "email", "mail"].indexOf(appKey) >= 0
            // AppModel.count: look again once the apps have loaded.
            // By the id as given: Flatpak ids have capitals (org.gnome.Fractal).
            readonly property string appIcon: fromPerson || AppModel.count === 0 ? "" : (AppModel.findById(String(appId || "")).icon || "")

            selected: index === hub.selected
            unread: !isRead
            separator: ListView.section === ListView.nextSection
            avatarText: appIcon ? "" : hub.monogramFor(title, appKey)
            avatarIcon: appKey === "phone" ? "phone" : appKey === "messages" ? "user" : ""
            // A person keeps their monogram over a theme icon ("mail-unread"),
            // which draws dark on the disc; only a picture of them replaces it.
            image: fromPerson && icon !== "" && !icon.startsWith("/") && icon.indexOf(":") < 0 && !Phosphor.Glyphs[icon] ? "" : icon || appIcon
            glyphReplacesMonogram: appKey !== "messages"
            actions: model.actions || []
            actionIcons: !!model.actionIcons
            name: title
            time: hub.relativeTime(timestamp)
            account: hub.accountFor(appId)
            snippet: body
            ongoing: !!model.ongoing
            progress: model.ongoing ? model.progress : -1

            onActivated: hub.openNotification(model.id, appId)
            onDismissed: NotificationService.dismissNotification(model.id)
            onActionInvoked: key => NotificationService.triggerAction(model.id, key)
            onReplied: text => NotificationService.reply(model.id, text)
        }
    }

    // What scrolls up fades out under the status bar; on e-paper it goes
    // under flat paper.
    Rectangle {
        width: parent.width
        height: Constants.statusBarHeight + Silica.Theme.paddingLarge
        color: MColors.background
        gradient: MColors.eink ? undefined : topFade

        Gradient {
            id: topFade

            GradientStop {
                position: 0.6
                color: Silica.Theme.rgba("black", 0.85)
            }
            GradientStop {
                position: 1.0
                color: "transparent"
            }
        }
        visible: !list.atYBeginning
    }

    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: Silica.Theme.itemSizeMedium + Silica.Theme.paddingLarge
        color: MColors.background
        gradient: MColors.eink ? undefined : bottomFade

        Gradient {
            id: bottomFade

            GradientStop {
                position: 0.0
                color: "transparent"
            }
            GradientStop {
                position: 0.5
                color: Silica.Theme.rgba("black", 0.85)
            }
        }
        visible: !hub.isInPeekMode && !list.atYEnd
    }

    // Back to the top, once the newest notification has scrolled away.
    Silica.Button {
        objectName: "newestNotifications"
        anchors.horizontalCenter: list.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: (hub.isInPeekMode ? 0 : Silica.Theme.itemSizeMedium) + Silica.Theme.paddingLarge
        visible: !hub.overlayOpen && list.count > 0 && list.headerItem !== null && list.contentY > list.originY + list.headerItem.height
        preferredWidth: Silica.Theme.buttonWidthLarge
        text: qsTr("Newest notifications")
        // Solid, over the rows it floats above.
        backgroundColor: Silica.Theme.highlightDimmerColor
        onClicked: {
            list.cancelFlick();
            list.atTop = true;
            list.positionViewAtBeginning();
            list.contentY = list.originY;
        }
    }

    WeatherSheet {
        id: weatherSheet

        wallpaper: ambience.wallpaper
        lightAmbience: ambience.light
        width: parent.width
        height: parent.height
    }

    // ── Helpers ─────────────────────────────────────────────
    // Emoji, flags, variation selectors, ZWJ, symbols and punctuation give
    // no initial. V4 has no \p{L}, and its Array.from splits surrogates.
    function isSymbol(cp) {
        return (cp < 0x80 && !/[A-Za-z0-9]/.test(String.fromCodePoint(cp))) || (cp >= 0x2000 && cp <= 0x2BFF) || (cp >= 0x3000 && cp <= 0x303F) || (cp >= 0xFE00 && cp <= 0xFE0F) || (cp >= 0x1F000 && cp <= 0x1FAFF) || (cp >= 0xE0000 && cp <= 0xE007F);
    }

    function initialsOf(word) {
        const out = [];
        for (let i = 0; i < word.length; ) {
            const cp = word.codePointAt(i);
            const ch = String.fromCodePoint(cp);
            if (!hub.isSymbol(cp))
                out.push(ch.toUpperCase());
            i += ch.length;
        }
        return out;
    }

    function monogramFor(name, appId) {
        // A bare number has no initials: the person glyph, as phones show it.
        if (appId === "phone" || appId === "call" || /^[+\d\s().#*-]+$/.test(name || ""))
            return "";
        const parts = (name || "").split(/\s+/).map(p => hub.initialsOf(p)).filter(p => p.length > 0);
        if (parts.length === 0)
            return "·";
        if (parts.length === 1)
            return parts[0].slice(0, 2).join("");
        return parts[0][0] + parts[parts.length - 1][0];
    }

    // Source labels stay reactive when a registry reload keeps the same count.
    function accountFor(rawAppId) {
        const raw = String(rawAppId || "");
        const source = sources.find(s => s.app === raw);
        return source ? source.label : sourceLabel(raw, "");
    }

    function sourceLabel(rawAppId, senderName) {
        const raw = String(rawAppId || "");
        const desktop = raw.replace(/\.desktop$/, "");
        // An id can itself end in .desktop (org.telegram.desktop).
        const candidates = [raw, desktop, desktop.replace(/^waydroid\./, "deckard."), "deckard." + desktop];
        if (AppModel.count > 0) {
            for (const id of candidates) {
                const name = AppModel.findById(id).name;
                if (name)
                    return name;
            }
        }
        if (senderName)
            return senderName;
        if (!desktop)
            return qsTr("System");
        // History can outlive its app. Never expose a reverse-domain package id.
        const shortName = /^[\w-]+(?:\.[\w-]+)+$/.test(desktop) ? desktop.split(".").pop() : desktop;
        const words = shortName.replace(/[_-]+/g, " ");
        return words.charAt(0).toUpperCase() + words.slice(1);
    }

    // An event's "HH:mm" in the 12/24-hour setting.
    function agendaTime(time) {
        const m = /^(\d{1,2}):(\d{2})$/.exec(time || "");
        if (!m)
            return time || "";
        const d = new Date();
        d.setHours(Number(m[1]), Number(m[2]), 0, 0);
        return Clock.format(d, SettingsManagerCpp.timeFormat);
    }

    function relativeTime(ts) {
        if (!ts)
            return "";
        const diff = refreshedAt - ts;
        if (diff < 60 * 1000)
            //: Age of a notification under a minute
            return qsTr("now");
        if (diff < 60 * 60 * 1000)
            //: Age of a notification in minutes, e.g. 5m
            return qsTr("%1m").arg(Math.floor(diff / 60 / 1000));
        if (diff < 24 * 60 * 60 * 1000)
            //: Age of a notification in hours, e.g. 3h
            return qsTr("%1h").arg(Math.floor(diff / 60 / 60 / 1000));
        if (diff < 7 * 24 * 60 * 60 * 1000)
            //: Age of a notification in days, e.g. 2d
            return qsTr("%1d").arg(Math.floor(diff / 24 / 60 / 60 / 1000));
        return new Date(ts).toLocaleDateString();
    }
}
