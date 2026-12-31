//! `Notifications`: the shell's org.freedesktop.Notifications server, its
//! history (SQLite, kept across restarts) and the Hub's list model (QML
//! `NotificationService`). A tap opens the app; an action button tells the
//! sender, and runs the D-Bus call a Nemo.Notifications sender attached.

use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QMap, QMapPair_QString_QVariant,
    QModelIndex, QString, QVariant,
};
use futures_lite::StreamExt as _;
use serde_json::{json, Value as Json};
use zbus::fdo;
use zbus::message::Header;
use zbus::wire::StructureBuilder;
use zbus::{OwnedVariant as OwnedValue, Variant as Value};

use crate::{
    apps, audio, clock, gate, haptics, io, ipc, log, modem, power, settings, status_led, tasks,
    telephonyd, usb, variant,
};

pub use proxy::NotificationsProxy;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qproperty(i32, count, READ, NOTIFY)]
        #[qproperty(i32, unread_count, cxx_name = "unreadCount", READ, NOTIFY)]
        #[qproperty(bool, is_dnd_enabled, cxx_name = "isDndEnabled", READ, NOTIFY)]
        /// Every notification as a map, newest first.
        #[qproperty(QList_QVariant, notifications, READ, NOTIFY)]
        type Notifications = super::NotificationsRust;

        #[inherit]
        #[cxx_name = "beginResetModel"]
        fn begin_reset_model(self: Pin<&mut Notifications>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        fn end_reset_model(self: Pin<&mut Notifications>);
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        fn begin_insert_rows(
            self: Pin<&mut Notifications>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endInsertRows"]
        fn end_insert_rows(self: Pin<&mut Notifications>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        fn begin_remove_rows(
            self: Pin<&mut Notifications>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        fn end_remove_rows(self: Pin<&mut Notifications>);
        #[inherit]
        #[cxx_name = "dataChanged"]
        fn data_changed(
            self: Pin<&mut Notifications>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
        #[inherit]
        fn index(self: &Notifications, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &Notifications, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &Notifications, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &Notifications) -> QHash_i32_QByteArray;

        /// The shell's own: options carry icon, category, actions and a
        /// message's replyTarget. Nothing for an app the person silenced.
        #[qinvokable]
        #[cxx_name = "sendNotification"]
        fn send_notification(
            self: &Notifications,
            app_id: &QString,
            title: &QString,
            body: &QString,
            options: &QMap_QString_QVariant,
        );
        /// At once, with no settings check (the validation harness's seed).
        #[qinvokable]
        #[cxx_name = "addNotification"]
        fn add_notification(
            self: Pin<&mut Notifications>,
            app_id: &QString,
            title: &QString,
            body: &QString,
            icon: &QString,
        );
        /// Every notification of `app_id` posted with this `tag` hint.
        #[qinvokable]
        #[cxx_name = "dismissTagged"]
        fn dismiss_tagged(self: Pin<&mut Notifications>, app_id: &QString, tag: &QString);
        /// Every notification of `app_id` whose tag starts with `prefix`.
        #[qinvokable]
        #[cxx_name = "dismissTaggedPrefix"]
        fn dismiss_tagged_prefix(self: Pin<&mut Notifications>, app_id: &QString, prefix: &QString);
        #[qinvokable]
        #[cxx_name = "dismissNotification"]
        fn dismiss_notification(self: Pin<&mut Notifications>, id: i32);
        /// Every one but the ongoing.
        #[qinvokable]
        #[cxx_name = "dismissAllNotifications"]
        fn dismiss_all_notifications(self: Pin<&mut Notifications>);
        #[qinvokable]
        #[cxx_name = "markAsRead"]
        fn mark_as_read(self: Pin<&mut Notifications>, id: i32);
        /// A tap: the app opens, at what it was about.
        #[qinvokable]
        #[cxx_name = "clickNotification"]
        fn click_notification(self: Pin<&mut Notifications>, id: i32);
        #[qinvokable]
        #[cxx_name = "triggerAction"]
        fn trigger_action(self: Pin<&mut Notifications>, id: i32, action: &QString);
        /// The text typed into a notification's Reply.
        #[qinvokable]
        fn reply(self: Pin<&mut Notifications>, id: i32, text: &QString);
        /// Empty for none.
        #[qinvokable]
        #[cxx_name = "getNotification"]
        fn get_notification(self: &Notifications, id: i32) -> QMap_QString_QVariant;
        /// Unread, from that app.
        #[qinvokable]
        #[cxx_name = "getNotificationCountForApp"]
        fn get_notification_count_for_app(self: &Notifications, app_id: &QString) -> i32;
        /// Each app once, newest first: { appId, unread }.
        #[qinvokable]
        fn sources(self: &Notifications) -> QList_QVariant;
        #[cxx_name = "setDndEnabled"]
        fn set_dnd_enabled(self: Pin<&mut Notifications>, enabled: bool);
        /// The lock screen's model, before QML reads it.
        #[cxx_name = "setStacks"]
        unsafe fn set_stacks(self: Pin<&mut Notifications>, stacks: *mut NotificationStacks);

        /// A banner: a new notification, or a transient one shown only so.
        #[qsignal]
        #[cxx_name = "notificationReceived"]
        fn notification_received(
            self: Pin<&mut Notifications>,
            notification: &QMap_QString_QVariant,
        );
        #[qsignal]
        #[cxx_name = "notificationDismissed"]
        fn notification_dismissed(self: Pin<&mut Notifications>, id: i32);
        /// An app's toast (x-marathon-toast), shown at the bottom.
        #[qsignal]
        #[cxx_name = "toastRequested"]
        fn toast_requested(self: Pin<&mut Notifications>, notification: &QMap_QString_QVariant);
        /// A message's reply, for the phone to send.
        #[qsignal]
        fn replied(self: Pin<&mut Notifications>, id: i32, text: &QString);
    }

    unsafe extern "RustQt" {
        /// The lock screen's cards: the unread stacked by app. It follows
        /// the notifications only while `active`, and catches up then.
        #[qobject]
        #[base = QAbstractListModel]
        #[qproperty(QString, open_app, cxx_name = "openApp", READ, WRITE = set_open_app, NOTIFY)]
        #[qproperty(bool, active, READ, WRITE = set_active, NOTIFY)]
        type NotificationStacks = super::NotificationStacksRust;

        #[inherit]
        #[cxx_name = "beginInsertRows"]
        fn begin_insert_rows(
            self: Pin<&mut NotificationStacks>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endInsertRows"]
        fn end_insert_rows(self: Pin<&mut NotificationStacks>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        fn begin_remove_rows(
            self: Pin<&mut NotificationStacks>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        fn end_remove_rows(self: Pin<&mut NotificationStacks>);
        #[inherit]
        #[cxx_name = "beginMoveRows"]
        fn begin_move_rows(
            self: Pin<&mut NotificationStacks>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        #[cxx_name = "endMoveRows"]
        fn end_move_rows(self: Pin<&mut NotificationStacks>);
        #[inherit]
        #[cxx_name = "dataChanged"]
        fn data_changed(
            self: Pin<&mut NotificationStacks>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
        #[inherit]
        fn index(
            self: &NotificationStacks,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &NotificationStacks, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &NotificationStacks, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &NotificationStacks) -> QHash_i32_QByteArray;

        #[cxx_name = "setOpenApp"]
        fn set_open_app(self: Pin<&mut NotificationStacks>, app: &QString);
        #[cxx_name = "setActive"]
        fn set_active(self: Pin<&mut NotificationStacks>, active: bool);
        /// The ids in that app's stack, newest first.
        #[qinvokable]
        fn ids(self: &NotificationStacks, app: &QString) -> QList_i32;
    }

    impl cxx_qt::Threading for Notifications {}
    impl cxx_qt::Initialize for Notifications {}
}

use qobject::{NotificationStacks, Notifications};
use stacks::{Card, Op, Shown, Stacks};

mod stacks;

type Qt = cxx_qt::CxxQtThread<Notifications>;
type Map = QMap<QMapPair_QString_QVariant>;

const PATH: &str = "/org/freedesktop/Notifications";
const NAME: &str = "org.freedesktop.Notifications";
const SOURCE_NAME: &str = "x-marathon-app-name";
/// NAME's own connection, so a sender's image-data never stalls the shell's.
static SERVER_BUS: Mutex<Option<zbus::Connection>> = Mutex::new(None);
/// The Hub's history, bounded.
const KEEP: i64 = 500;
const ROLES: [&str; 12] = [
    "id",
    "appId",
    "title",
    "body",
    "icon",
    "timestamp",
    "isRead",
    "actions",
    "actionIcons",
    "ongoing",
    "progress",
    "day",
];
const USER_ROLE: i32 = 0x0100;
/// Transient notifications have ids no stored row reaches.
const TRANSIENT: u32 = 1 << 31;
/// A notification updated in place changes on the Hub at most this often;
/// the latest update wins.
const UPDATE_EVERY: Duration = Duration::from_millis(300);

static QT: OnceLock<Qt> = OnceLock::new();

/// Runs `f` on the notifications, on the GUI thread.
pub(crate) fn with(f: impl FnOnce(Pin<&mut Notifications>) + Send + 'static) {
    if let Some(qt) = QT.get() {
        qt.queue(f).ok();
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    id: i64,
    app_id: String,
    title: String,
    body: String,
    icon: String,
    timestamp_ms: i64,
    read: bool,
    /// `{key, label}` each.
    actions: Json,
    /// The freedesktop hints, and the shell's own (replyTarget, priority).
    hints: serde_json::Map<String, Json>,
}

impl Row {
    fn hint(&self, key: &str) -> &Json {
        self.hints.get(key).unwrap_or(&Json::Null)
    }

    /// How many events it stands for: the "count" hint, as three missed
    /// calls from one number.
    fn events(&self) -> i32 {
        self.hint("count")
            .as_i64()
            .and_then(|c| i32::try_from(c).ok())
            .unwrap_or(1)
            .max(1)
    }

    /// Progress: the de facto "value" hint.
    fn ongoing(&self) -> bool {
        self.hints.contains_key("value")
    }

    /// An update to it calls for attention again: not progress or a state,
    /// nor one sent with suppress-sound (Android's onlyAlertOnce, through
    /// deckard-bridge).
    fn alerts_again(&self) -> bool {
        !self.stays_on_clear() && !self.hint("suppress-sound").as_bool().unwrap_or(false)
    }

    /// Clearing the Hub leaves it: progress, and a resident notification
    /// that stands for a state ("Connected to a computer" while the cable is
    /// in), which nothing posts again until that state changes.
    fn stays_on_clear(&self) -> bool {
        self.ongoing() || self.hint("resident").as_bool().unwrap_or(false)
    }

    /// On the lock screen while unread: not a resident state, as the USB
    /// mode while the cable is in, which waits in the Hub.
    fn on_lock_screen(&self) -> bool {
        !self.read && !self.hint("resident").as_bool().unwrap_or(false)
    }

    /// What it lights on the status LED while unread: not a state, nor what
    /// waits for nobody, as a finished download, an app's own status or a
    /// low-urgency or system notice.
    fn light(&self) -> Option<status_led::Waiting> {
        let category = self.hint("category").as_str().unwrap_or_default();
        let kind = category.split('.').next().unwrap_or_default();
        if self.read
            || self.stays_on_clear()
            || self.hint("urgency").as_i64() == Some(0)
            || matches!(kind, "system" | "transfer" | "device" | "network")
            || matches!(
                category,
                "x-android.service" | "x-android.status" | "x-android.recommendation"
            )
        {
            return None;
        }
        Some(status_led::Waiting {
            at: self.timestamp_ms / 1000,
            call: kind == "call",
            app: self.app_id.clone(),
        })
    }

    /// 0..1, or -1 while unknown.
    fn progress(&self) -> f64 {
        self.hint("value")
            .as_f64()
            .filter(|v| *v >= 0.0)
            .map_or(-1.0, |v| v.min(100.0) / 100.0)
    }

    fn to_json(&self) -> Json {
        json!({
            "id": self.id, "appId": self.app_id, "title": self.title, "body": self.body,
            "icon": self.icon, "timestamp": self.timestamp_ms, "read": self.read,
            "actions": self.actions,
            "replyPlaceholder": self.hint("x-kde-reply-placeholder-text").as_str().unwrap_or_default(),
            "category": self.hint("category").as_str().unwrap_or("message"),
            "actionIcons": self.hint("action-icons").as_bool().unwrap_or(false),
            "urgency": self.hint("urgency").as_i64().unwrap_or(1),
            "ongoing": self.ongoing(), "progress": self.progress(),
            "priority": self.hint("priority").as_str().unwrap_or("normal"),
            "persistent": self.hint("persistent").as_bool().unwrap_or(false),
            "replyTarget": self.hint("replyTarget").as_str().unwrap_or_default(),
            "tag": self.hint("tag").as_str().unwrap_or_default(),
            "count": self.events(),
        })
    }
}

#[derive(Default)]
pub struct NotificationsRust {
    count: i32,
    unread_count: i32,
    is_dnd_enabled: bool,
    notifications: QList<QVariant>,
    rows: Vec<Row>,
    store: Option<rusqlite::Connection>,
    next_transient: u32,
    /// The bus name that posted each ongoing notification.
    senders: HashMap<i64, String>,
    /// Rows updated in place: when last shown, and the newest update held
    /// back until `UPDATE_EVERY` has passed.
    updates: HashMap<i64, (Instant, Option<Row>)>,
    stacks: Option<NonNull<NotificationStacks>>,
}

impl cxx_qt::Initialize for Notifications {
    fn initialize(mut self: Pin<&mut Self>) {
        QT.set(self.qt_thread()).ok();
        let store = open_store()
            .map_err(|e| log::warn("notifications", format_args!("no history: {e}")))
            .ok();
        let rows = store.as_ref().map_or_default(load);
        let mut rust = self.as_mut().rust_mut();
        rust.store = store;
        rust.next_transient = TRANSIENT;
        self.as_mut().set_rows(rows);
        serve(self.qt_thread());
    }
}

fn store_path() -> PathBuf {
    marathon_rt::dirs::data().join("Marathon OS/Marathon Shell/notifications.db")
}

fn open_store() -> rusqlite::Result<rusqlite::Connection> {
    let path = store_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let db = rusqlite::Connection::open(path)?;
    // Written on the GUI thread: WAL commits without an fsync.
    db.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS notifications (id INTEGER PRIMARY KEY AUTOINCREMENT, app_id TEXT NOT NULL,
             title TEXT, body TEXT, icon TEXT, timestamp INTEGER, read INTEGER DEFAULT 0, dismissed INTEGER DEFAULT 0,
             category TEXT, priority INTEGER, actions TEXT, metadata TEXT);
         CREATE INDEX IF NOT EXISTS idx_timestamp ON notifications(timestamp DESC);",
    )?;
    Ok(db)
}

/// Moves Android apps' notifications from the `from` prefix to `to`.
///
/// # Errors
/// The history cannot be opened or written.
pub fn rename_app_ids(from: &str, to: &str) -> rusqlite::Result<()> {
    if !store_path().exists() {
        return Ok(());
    }
    let length = i64::try_from(from.len()).unwrap_or(i64::MAX);
    open_store()?.execute(
        "UPDATE notifications SET app_id = ?2 || substr(app_id, ?3 + 1) WHERE substr(app_id, 1, ?3) = ?1",
        rusqlite::params![from, to, length],
    )?;
    Ok(())
}

/// The kept history; progress belongs to a sender of the last session.
fn load(db: &rusqlite::Connection) -> Vec<Row> {
    db.execute("UPDATE notifications SET dismissed = 1 WHERE dismissed = 0 AND metadata LIKE '%\"value\":%'", []).ok();
    // Older Store helpers surfaced Flatpak runtime maintenance as unread app
    // updates. Remove those legacy rows without touching actual app notices.
    db.execute(
        "UPDATE notifications SET dismissed = 1
         WHERE dismissed = 0 AND app_id = 'store' AND body = ''
         AND title GLOB 'org.*.Platform* updated'",
        [],
    )
    .ok();
    let query = || -> rusqlite::Result<Vec<Row>> {
        let mut select = db.prepare("SELECT id, app_id, title, body, icon, timestamp, read, actions, metadata FROM notifications WHERE dismissed = 0 ORDER BY timestamp DESC, id DESC LIMIT ?1")?;
        let rows = select.query_map([KEEP], |r| {
            let text = |i: usize| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default);
            let json = |s: String| serde_json::from_str::<Json>(&s).unwrap_or(Json::Null);
            Ok(Row {
                id: r.get(0)?,
                app_id: text(1)?,
                // Rows kept before markup was resolved on arrival.
                title: plain_text(&text(2)?),
                body: plain_text(&text(3)?),
                icon: text(4)?,
                timestamp_ms: r.get::<_, Option<i64>>(5)?.unwrap_or_default() * 1000,
                read: r.get::<_, Option<i64>>(6)?.unwrap_or_default() == 1,
                actions: json(text(7)?),
                hints: json(text(8)?).as_object().cloned().unwrap_or_default(),
            })
        })?;
        rows.collect()
    };
    query().unwrap_or_else(|e| {
        log::warn("notifications", format_args!("history: {e}"));
        Vec::new()
    })
}

fn q(s: &str) -> QString {
    QString::from(s)
}

/// A D-Bus value as JSON, for the store and QML.
fn to_json(value: &Value<'_>) -> Json {
    match value {
        Value::Bool(b) => Json::Bool(*b),
        Value::Str(s) => Json::String(s.to_string()),
        Value::ObjectPath(p) => Json::String(p.to_string()),
        Value::F64(f) => json!(f),
        Value::Variant(inner) => to_json(inner),
        Value::Array(a) => Json::Array(a.iter().map(to_json).collect()),
        Value::Dict(d) => Json::Object(
            d.iter()
                .filter_map(|(k, v)| {
                    if let Value::Str(k) = k {
                        Some((k.to_string(), to_json(v)))
                    } else {
                        None
                    }
                })
                .collect(),
        ),
        other => variant::number(other).map_or(Json::Null, |n| json!(n)),
    }
}

/// image-data's (iiibiiay) as a PNG data URL, at most 128 px, so the Hub
/// keeps its pixels across restarts.
fn image_url(hint: &Value<'_>) -> Option<String> {
    let Value::Structure(s) = hint else {
        return None;
    };
    let f = s.fields();
    let int = |i: usize| {
        f.get(i)
            .and_then(variant::number)
            .and_then(|n| u32::try_from(n).ok())
    };
    let (width, height, stride, channels) = (int(0)?, int(1)?, int(2)?, int(5)?);
    let alpha = matches!(f.get(3), Some(Value::Bool(true)));
    let Some(Value::Array(a)) = f.get(6) else {
        return None;
    };
    let bytes: Vec<u8> = a
        .iter()
        .filter_map(|b| if let Value::U8(b) = b { Some(*b) } else { None })
        .collect();
    if int(4)? != 8 || channels != if alpha { 4 } else { 3 } || stride < width * channels {
        return None;
    }
    let line = usize::try_from(width * channels).ok()?;
    let mut packed = Vec::with_capacity(line * usize::try_from(height).ok()?);
    for row in 0..usize::try_from(height).ok()? {
        let start = row * usize::try_from(stride).ok()?;
        packed.extend_from_slice(bytes.get(start..start + line)?);
    }
    let image = if alpha {
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(width, height, packed)?)
    } else {
        image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(width, height, packed)?)
    };
    let image = if width > 128 || height > 128 {
        image.thumbnail(128, 128)
    } else {
        image
    };
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png.into_inner())
    ))
}

/// The app a process runs as, from its cgroup: Marathon's marathon-app-<id>,
/// Flatpak's app-flatpak-<id>-<n>.scope, or systemd's app-[<launcher>-]<id>
/// units (systemd.unit(5), "Desktop Environment Integration").
fn app_from_cgroup(cgroup: &str) -> Option<String> {
    let unit = cgroup.rsplit('/').next()?;
    let scope = std::path::Path::new(unit)
        .extension()
        .is_some_and(|e| e == "scope");
    let name = unit
        .trim_end_matches(".scope")
        .trim_end_matches(".service")
        .replace("\\x2d", "-");
    if let Some(id) = name.strip_prefix("marathon-app-") {
        return Some(id.to_owned());
    }
    if let Some(rest) = name.strip_prefix("app-flatpak-") {
        return Some(
            rest.rsplit_once('-')
                .filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
                .map_or(rest, |(id, _)| id)
                .to_owned(),
        );
    }
    let rest = name.strip_prefix("app-")?;
    let rest = if scope {
        rest.rsplit_once('-')?.0
    } else {
        rest.split('@').next()?
    };
    // A launcher's name has no dot; an application id does.
    Some(match rest.split_once('-') {
        Some((launcher, id)) if !launcher.contains('.') && id.contains('.') => id.to_owned(),
        _ => rest.to_owned(),
    })
}

fn app_of_pid(pid: u32) -> Option<String> {
    gate::resolve(pid)
        .filter(|a| !a.starts_with("service:"))
        .or_else(|| {
            let cgroups = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
            app_from_cgroup(cgroups.lines().find_map(|l| l.strip_prefix("0::"))?)
        })
}

/// The installed app the first candidate names, by id or by name.
fn installed(candidates: &[&str]) -> Option<String> {
    installed_in(&apps::all(), candidates)
}

/// A candidate is an id, a desktop file's name, or an app's name; an id can
/// itself end in ".desktop" (Telegram's org.telegram.desktop).
fn installed_in(all: &[apps::App], candidates: &[&str]) -> Option<String> {
    let find = |c: &str| {
        all.iter()
            .find(|a| a.id == c)
            .or_else(|| {
                all.iter()
                    .find(|a| a.id.eq_ignore_ascii_case(c) || a.name.eq_ignore_ascii_case(c))
            })
            .map(|a| a.id.clone())
    };
    candidates
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .find_map(|c| find(c).or_else(|| c.strip_suffix(".desktop").and_then(find)))
}

/// Which app a notification is from: its desktop entry or the sender's own
/// scope when either is installed, else the name the sender gave.
fn app_of(provided: &str, entry: &str, sender_app: Option<&str>) -> String {
    installed(&[entry, sender_app.unwrap_or_default(), provided])
        .or_else(|| (!provided.is_empty()).then(|| provided.to_owned()))
        .or_else(|| {
            let entry = entry.strip_suffix(".desktop").unwrap_or(entry);
            (!entry.is_empty()).then(|| entry.to_owned())
        })
        .unwrap_or_else(|| "unknown".to_owned())
}

/// A source's display name survives removing its desktop entry. A later
/// notification without a name can still use one retained in its history.
fn source_summaries(rows: &[Row]) -> Vec<(&str, i32, &str)> {
    let mut order: Vec<(&str, i32, &str)> = Vec::new();
    for row in rows {
        let name = row.hint(SOURCE_NAME).as_str().unwrap_or_default();
        match order.iter_mut().find(|(app, _, _)| *app == row.app_id) {
            Some((_, unread, known_name)) => {
                if !row.read {
                    *unread += row.events();
                }
                if known_name.is_empty() {
                    *known_name = name;
                }
            }
            None => order.push((&row.app_id, if row.read { 0 } else { row.events() }, name)),
        }
    }
    order
}

/// Copy the source name before a replacement removes its only stored row.
fn retain_source_name(app: &str, hints: &mut serde_json::Map<String, Json>, rows: &[Row]) {
    if hints.contains_key(SOURCE_NAME) {
        return;
    }
    if let Some(name) = rows.iter().filter(|row| row.app_id == app).find_map(|row| {
        row.hint(SOURCE_NAME)
            .as_str()
            .filter(|name| !name.is_empty())
    }) {
        hints.insert(SOURCE_NAME.into(), json!(name));
    }
}

/// What the D-Bus side hands the GUI thread.
struct Incoming {
    app_id: String,
    replaces_id: u32,
    icon: String,
    summary: String,
    body: String,
    actions: Vec<(String, String)>,
    hints: serde_json::Map<String, Json>,
    expire_timeout: i32,
    sender: String,
    /// In the history, across restarts.
    keep: bool,
}

impl Notifications {
    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.count
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = usize::try_from(index.row())
            .ok()
            .and_then(|i| self.rows.get(i))
        else {
            return QVariant::default();
        };
        let text = |s: &str| QVariant::from(&q(s));
        match role - USER_ROLE - 1 {
            0 => QVariant::from(&i32::try_from(row.id).unwrap_or_default()),
            1 => text(&row.app_id),
            2 => text(&row.title),
            3 => text(&row.body),
            4 => text(&row.icon),
            5 => QVariant::from(&row.timestamp_ms),
            6 => QVariant::from(&row.read),
            7 => variant::from_json(&row.actions),
            8 => QVariant::from(&row.hint("action-icons").as_bool().unwrap_or(false)),
            9 => QVariant::from(&row.ongoing()),
            10 => QVariant::from(&row.progress()),
            11 => text(&clock::local(row.timestamp_ms / 1000).map_or_default(|t| {
                format!(
                    "{:04}-{:02}-{:02}",
                    t.tm_year + 1900,
                    t.tm_mon + 1,
                    t.tm_mday
                )
            })),
            _ => QVariant::default(),
        }
    }

    #[allow(clippy::unused_self, reason = "a QAbstractListModel override")]
    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        role_names(&ROLES)
    }

    /// The list changes as a whole: the Hub holds a few hundred at most.
    fn set_rows(mut self: Pin<&mut Self>, mut rows: Vec<Row>) {
        rows.truncate(usize::try_from(KEEP).unwrap_or_default());
        let unread = i32::try_from(rows.iter().filter(|r| !r.read).count()).unwrap_or(i32::MAX);
        status_led::notifications(rows.iter().filter_map(Row::light));
        let count = i32::try_from(rows.len()).unwrap_or(i32::MAX);
        let mut list = QList::<QVariant>::default();
        for row in &rows {
            list.append(QVariant::from(&variant::map(&row.to_json())));
        }
        // Row by row: a reset rebuilds every delegate in the Hub, and with
        // it a reply being typed.
        if let Some(edits) = edits(&self.rows, &rows) {
            let root = QModelIndex::default();
            let mut edits = edits.into_iter().peekable();
            while let Some(edit) = edits.next() {
                match edit {
                    // Removals come last row first: a run of them is one
                    // removal, so clearing the Hub lays it out once.
                    Edit::Remove(hi) => {
                        let mut lo = hi;
                        while let Some(&Edit::Remove(next)) = edits.peek() {
                            if next + 1 != lo {
                                break;
                            }
                            lo = next;
                            edits.next();
                        }
                        let (top, bottom) = (
                            i32::try_from(lo).unwrap_or(i32::MAX),
                            i32::try_from(hi).unwrap_or(i32::MAX),
                        );
                        for row in &self.rows[lo..=hi] {
                            self.restack(Some(row), None);
                        }
                        self.as_mut().begin_remove_rows(&root, top, bottom);
                        self.as_mut().rust_mut().rows.drain(lo..=hi);
                        self.as_mut().end_remove_rows();
                    }
                    Edit::Insert(i) => {
                        self.restack(None, Some(&rows[i]));
                        let at = i32::try_from(i).unwrap_or(i32::MAX);
                        self.as_mut().begin_insert_rows(&root, at, at);
                        self.as_mut().rust_mut().rows.insert(i, rows[i].clone());
                        self.as_mut().end_insert_rows();
                    }
                    Edit::Change(i) => {
                        self.restack(Some(&self.rows[i]), Some(&rows[i]));
                        self.as_mut().rust_mut().rows[i].clone_from(&rows[i]);
                        let at = self.index(i32::try_from(i).unwrap_or(i32::MAX), 0, &root);
                        self.as_mut().data_changed(&at, &at, &QList::default());
                    }
                }
            }
        } else {
            if let Some(model) = model(self.stacks) {
                model.reset(&rows);
            }
            self.as_mut().begin_reset_model();
            self.as_mut().rust_mut().rows = rows;
            self.as_mut().end_reset_model();
        }
        if let Some(model) = model(self.stacks) {
            model.sync();
        }
        let mut rust = self.as_mut().rust_mut();
        rust.count = count;
        rust.notifications = list;
        self.as_mut().count_changed();
        self.as_mut().notifications_changed();
        if self.unread_count != unread {
            self.as_mut().rust_mut().unread_count = unread;
            self.unread_count_changed();
        }
    }

    /// The lock screen's stacks follow each row that goes, comes or changes.
    fn restack(&self, gone: Option<&Row>, new: Option<&Row>) {
        let Some(mut model) = model(self.stacks) else {
            return;
        };
        let mut rust = model.as_mut().rust_mut();
        if let Some(row) = gone {
            rust.stacks.remove(stacks::app(&row.app_id), row.id);
        }
        if let Some(row) = new.filter(|r| r.on_lock_screen()) {
            rust.stacks.insert(Card::from(row));
        }
    }

    /// # Safety
    ///
    /// `stacks` outlives this object: main.cpp parents it to it.
    unsafe fn set_stacks(mut self: Pin<&mut Self>, stacks: *mut NotificationStacks) {
        self.as_mut().rust_mut().stacks = NonNull::new(stacks);
        if let Some(model) = model(self.stacks) {
            model.reset(&self.rows);
        }
    }

    fn row(&self, id: i32) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == i64::from(id))
    }

    fn get_notification(&self, id: i32) -> Map {
        self.row(id).map_or_default(|r| variant::map(&r.to_json()))
    }

    fn get_notification_count_for_app(&self, app_id: &QString) -> i32 {
        let app = app_id.to_string();
        i32::try_from(
            self.rows
                .iter()
                .filter(|r| r.app_id == app && !r.read)
                .map(|r| i64::from(r.events()))
                .sum::<i64>(),
        )
        .unwrap_or(i32::MAX)
    }

    fn sources(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        for (app, unread, name) in source_summaries(&self.rows) {
            list.append(QVariant::from(&variant::map(
                &json!({"appId": app, "unread": unread, "name": name}),
            )));
        }
        list
    }

    fn set_dnd_enabled(mut self: Pin<&mut Self>, enabled: bool) {
        if self.is_dnd_enabled != enabled {
            self.as_mut().rust_mut().is_dnd_enabled = enabled;
            self.is_dnd_enabled_changed();
        }
    }

    #[allow(clippy::unused_self, reason = "a QML invokable")]
    fn send_notification(&self, app_id: &QString, title: &QString, body: &QString, options: &Map) {
        let app = if app_id.is_empty() {
            "system".to_owned()
        } else {
            app_id.to_string()
        };
        let mut hints: serde_json::Map<String, Json> = marathon_qt::map(options)
            .iter()
            .map(|(k, v)| (k.clone(), to_json(v)))
            .collect();
        let (title, body) = (title.to_string(), body.to_string());
        settings::with(move |s| {
            if !s.is_notifications_enabled_for_app(&q(&app)) {
                return;
            }
            with(move |n| {
                let icon = hints
                    .remove("icon")
                    .and_then(|i| i.as_str().map(str::to_owned))
                    .unwrap_or_default();
                let actions = hints.remove("actions").unwrap_or_default();
                let actions = actions
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| {
                        Some((
                            a["key"].as_str()?.to_owned(),
                            a["label"].as_str().unwrap_or_default().to_owned(),
                        ))
                    })
                    .collect();
                n.receive(Incoming {
                    app_id: app,
                    replaces_id: 0,
                    icon,
                    summary: title,
                    body,
                    actions,
                    hints,
                    expire_timeout: -1,
                    sender: String::new(),
                    keep: true,
                });
            });
        });
    }

    fn add_notification(
        self: Pin<&mut Self>,
        app_id: &QString,
        title: &QString,
        body: &QString,
        icon: &QString,
    ) {
        let incoming = Incoming {
            app_id: app_id.to_string(),
            replaces_id: 0,
            icon: icon.to_string(),
            summary: title.to_string(),
            body: body.to_string(),
            actions: Vec::new(),
            hints: serde_json::Map::new(),
            expire_timeout: -1,
            sender: String::new(),
            keep: false,
        };
        self.receive(incoming);
    }

    fn next_transient(mut self: Pin<&mut Self>) -> u32 {
        let id = self.next_transient;
        self.as_mut().rust_mut().next_transient = id.wrapping_add(1).max(TRANSIENT);
        id
    }

    /// One notification, from the bus or the shell: a banner, a toast, a
    /// progress update in place, or a new stored row.
    #[allow(
        clippy::too_many_lines,
        reason = "notification normalization and replacement must remain one atomic state update"
    )]
    fn receive(mut self: Pin<&mut Self>, mut n: Incoming) -> u32 {
        retain_source_name(&n.app_id, &mut n.hints, &self.rows);
        let actions = Json::Array(
            n.actions
                .iter()
                .map(|(k, l)| json!({"key": k, "label": l}))
                .collect(),
        );
        let ongoing = n.hints.contains_key("value");
        // An update replaces its row where it stands, as the spec has it:
        // never closed and posted again, which flashed it off the Hub.
        if n.replaces_id > 0 {
            let id = i64::from(n.replaces_id);
            if let Some(old) = self
                .rows
                .iter()
                .find(|r| r.id == id && r.app_id == n.app_id)
                .cloned()
            {
                let mut hints = n.hints;
                hints.insert("expire_timeout".into(), json!(n.expire_timeout));
                let mut row = Row {
                    title: n.summary,
                    body: n.body,
                    icon: n.icon,
                    actions,
                    hints,
                    ..old
                };
                if row.alerts_again() {
                    (row.read, row.timestamp_ms) = (false, clock::now() * 1000);
                    self.as_mut().update(row.clone(), true);
                    let priority = priority_of(&row.hints);
                    self.as_mut().announce(&row, priority);
                } else {
                    self.as_mut().update(row, false);
                }
                return n.replaces_id;
            }
        }
        let flag = |key: &str| n.hints.get(key).and_then(Json::as_bool).unwrap_or(false);
        let toast = flag("x-marathon-toast");
        // Transient: shown, then gone, with no record or sound.
        if toast || flag("transient") {
            let id = self.as_mut().next_transient();
            let shown = variant::map(
                &json!({"id": id, "appId": n.app_id, "title": n.summary, "body": n.body, "icon": n.icon,
                "actions": actions, "actionIcons": flag("action-icons")}),
            );
            if toast {
                self.as_mut().toast_requested(&shown);
            } else {
                self.as_mut().notification_received(&shown);
            }
            let after = Duration::from_millis(
                u64::try_from(n.expire_timeout)
                    .ok()
                    .filter(|t| *t > 0)
                    .unwrap_or(5000),
            );
            io::spawn(async move {
                async_io::Timer::after(after).await;
                emit("NotificationClosed", (id, 1u32));
            });
            return id;
        }
        if n.replaces_id > 0 {
            self.as_mut().dismiss(i64::from(n.replaces_id), None);
        }
        // An urgent one keeps the phone awake while it is seen.
        if n.hints.get("urgency").and_then(Json::as_i64).unwrap_or(1) >= 2 {
            power::hold_wakelock("notification", Duration::from_secs(5));
        }
        if let Some(tag) = n.hints.get("tag").and_then(Json::as_str) {
            self.as_mut().dismiss_tagged(&q(&n.app_id), &q(tag));
        }
        let seen = seen_at(&n.hints, clock::now());
        let now = seen.unwrap_or_else(clock::now);
        let mut hints = n.hints;
        hints.insert("expire_timeout".into(), json!(n.expire_timeout));
        let category = hints
            .get("category")
            .and_then(Json::as_str)
            .unwrap_or("general")
            .to_owned();
        let priority = priority_of(&hints);
        let stored = self.store.as_ref().filter(|_| n.keep).and_then(|db| {
            db.execute(
                "INSERT INTO notifications (app_id, title, body, icon, timestamp, read, dismissed, category, priority, actions, metadata) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, ?6, ?7, ?8, ?9)",
                rusqlite::params![n.app_id, n.summary, n.body, n.icon, now, category, priority, actions.to_string(), Json::Object(hints.clone()).to_string()],
            )
            .map_err(|e| log::warn("notifications", format_args!("not kept: {e}")))
            .ok()?;
            let id = db.last_insert_rowid();
            db.execute("DELETE FROM notifications WHERE id NOT IN (SELECT id FROM notifications ORDER BY id DESC LIMIT ?1)", [KEEP]).ok();
            Some(id)
        });
        let id = match stored {
            Some(id) => id,
            None => i64::from(self.as_mut().next_transient()),
        };
        if ongoing && !n.sender.is_empty() {
            self.as_mut().rust_mut().senders.insert(id, n.sender);
        }
        let row = Row {
            id,
            app_id: n.app_id,
            title: n.summary,
            body: n.body,
            icon: n.icon,
            timestamp_ms: now * 1000,
            read: false,
            actions,
            hints,
        };
        let mut rows = self.rows.clone();
        rows.insert(0, row.clone());
        self.as_mut().set_rows(rows);
        // Progress is for the Hub, and a repeat was news once; neither calls
        // for attention.
        if !ongoing && seen.is_none() {
            self.as_mut().announce(&row, priority);
        }
        u32::try_from(id).unwrap_or_default()
    }

    /// The banner, and beyond it, unless low-urgency, a sound and a buzz.
    fn announce(mut self: Pin<&mut Self>, row: &Row, priority: i32) {
        let quiet = row.hint("suppress-sound").as_bool().unwrap_or(false);
        let mut shown = row.to_json();
        // Sounds, so it may light the screen.
        shown["alerts"] = json!(!self.is_dnd_enabled && priority > 0 && !quiet);
        self.as_mut().notification_received(&variant::map(&shown));
        if !self.is_dnd_enabled && priority > 0 {
            if !quiet {
                audio::notification_sound();
            }
            settings::with(|s| {
                if *s.vibration_enabled() {
                    haptics::vibrate(&[50, 100, 50].map(OwnedValue::from));
                }
            });
        }
    }

    /// `row` in place of the one with its id: at once when `now`, else no
    /// sooner than `UPDATE_EVERY` after the last, with the newest content.
    fn update(mut self: Pin<&mut Self>, row: Row, now: bool) {
        let id = row.id;
        let at = Instant::now();
        let last = self.updates.get(&id).map(|(t, _)| *t);
        if let Some(due) = held_until(last, at).filter(|_| !now) {
            let waiting = self
                .as_mut()
                .rust_mut()
                .updates
                .get_mut(&id)
                .and_then(|(_, held)| held.replace(row))
                .is_some();
            if !waiting {
                io::spawn(async move {
                    async_io::Timer::at(due).await;
                    with(move |n| n.show_held(id));
                });
            }
            return;
        }
        self.as_mut().rust_mut().updates.insert(id, (at, None));
        self.show_update(row);
    }

    fn show_held(mut self: Pin<&mut Self>, id: i64) {
        let held = self
            .as_mut()
            .rust_mut()
            .updates
            .get_mut(&id)
            .and_then(|(t, held)| {
                *t = Instant::now();
                held.take()
            });
        if let Some(row) = held {
            self.show_update(row);
        }
    }

    fn show_update(self: Pin<&mut Self>, row: Row) {
        let Some(at) = self.rows.iter().position(|r| r.id == row.id) else {
            return;
        };
        if let Some(db) = &self.store {
            db.execute(
                "UPDATE notifications SET title = ?1, body = ?2, icon = ?3, timestamp = ?4, read = ?5, actions = ?6, metadata = ?7 WHERE id = ?8",
                rusqlite::params![row.title, row.body, row.icon, row.timestamp_ms / 1000, row.read, row.actions.to_string(), Json::Object(row.hints.clone()).to_string(), row.id],
            )
            .map_err(|e| log::warn("notifications", format_args!("update not kept: {e}")))
            .ok();
        }
        let mut rows = self.rows.clone();
        rows[at] = row;
        self.set_rows(rows);
    }

    /// Gone from the Hub and the history; `reason` closes it on the bus too.
    fn dismiss(mut self: Pin<&mut Self>, id: i64, reason: Option<u32>) {
        let Some(at) = self.rows.iter().position(|r| r.id == id) else {
            return;
        };
        if let Some(db) = &self.store {
            db.execute("UPDATE notifications SET dismissed = 1 WHERE id = ?1", [id])
                .ok();
        }
        let mut rows = self.rows.clone();
        rows.remove(at);
        self.as_mut().rust_mut().senders.remove(&id);
        self.as_mut().rust_mut().updates.remove(&id);
        self.as_mut().set_rows(rows);
        self.as_mut()
            .notification_dismissed(i32::try_from(id).unwrap_or_default());
        if let (Some(reason), Ok(id)) = (reason, u32::try_from(id)) {
            emit("NotificationClosed", (id, reason));
        }
    }

    pub(crate) fn dismiss_tagged(self: Pin<&mut Self>, app_id: &QString, tag: &QString) {
        let tag = tag.to_string();
        self.dismiss_tagged_if(&app_id.to_string(), |t| t == tag);
    }

    fn dismiss_tagged_prefix(self: Pin<&mut Self>, app_id: &QString, prefix: &QString) {
        let prefix = prefix.to_string();
        self.dismiss_tagged_if(&app_id.to_string(), |t| t.starts_with(&prefix));
    }

    /// Every notification of `app_id` whose tag `wanted` accepts.
    pub(crate) fn dismiss_tagged_if(
        mut self: Pin<&mut Self>,
        app_id: &str,
        wanted: impl Fn(&str) -> bool,
    ) {
        let ids: Vec<i64> = self
            .rows
            .iter()
            .filter(|r| r.app_id == app_id && r.hint("tag").as_str().is_some_and(&wanted))
            .map(|r| r.id)
            .collect();
        for id in ids {
            self.as_mut().dismiss(id, Some(2));
        }
    }

    fn dismiss_notification(self: Pin<&mut Self>, id: i32) {
        self.dismiss(i64::from(id), Some(2));
    }

    /// All at once: one write and one change of the list, where one by one
    /// rebuilt the list and its bindings for each and held the shell still.
    fn dismiss_all_notifications(mut self: Pin<&mut Self>) {
        let (kept, gone): (Vec<Row>, Vec<Row>) =
            self.rows.iter().cloned().partition(Row::stays_on_clear);
        if gone.is_empty() {
            return;
        }
        let ids: Vec<i64> = gone.iter().map(|r| r.id).collect();
        if let Some(db) = &self.store {
            let marks = vec!["?"; ids.len()].join(",");
            db.execute(
                &format!("UPDATE notifications SET dismissed = 1 WHERE id IN ({marks})"),
                rusqlite::params_from_iter(&ids),
            )
            .ok();
        }
        for id in &ids {
            self.as_mut().rust_mut().senders.remove(id);
        }
        self.as_mut().set_rows(kept);
        for id in ids {
            self.as_mut()
                .notification_dismissed(i32::try_from(id).unwrap_or_default());
            if let Ok(id) = u32::try_from(id) {
                emit("NotificationClosed", (id, 2_u32));
            }
        }
    }

    fn mark_as_read(self: Pin<&mut Self>, id: i32) {
        let Some(at) = self
            .rows
            .iter()
            .position(|r| r.id == i64::from(id) && !r.read)
        else {
            return;
        };
        if let Some(db) = &self.store {
            db.execute("UPDATE notifications SET read = 1 WHERE id = ?1", [id])
                .ok();
        }
        let mut rows = self.rows.clone();
        rows[at].read = true;
        self.set_rows(rows);
    }

    /// Tells the sender, and makes the call a Nemo.Notifications sender
    /// attached to the action; as the spec has it, a button closes the
    /// notification unless it is resident.
    fn activate(self: Pin<&mut Self>, row: &Row, action: &str) {
        if let Ok(id) = u32::try_from(row.id) {
            emit("ActionInvoked", (id, action.to_owned()));
        }
        if let Some(call) = row.hint(&format!("x-nemo-remote-action-{action}")).as_str() {
            nemo_call(call.to_owned());
        }
        if action != "default" && !row.hint("resident").as_bool().unwrap_or(false) {
            self.dismiss(row.id, Some(2));
        }
    }

    fn click_notification(mut self: Pin<&mut Self>, id: i32) {
        let Some(row) = self.row(id).cloned() else {
            return;
        };
        self.as_mut().mark_as_read(id);
        self.as_mut().activate(&row, "default");
        open(&row);
        if !row.ongoing() {
            self.dismiss(row.id, Some(2));
        }
    }

    fn trigger_action(mut self: Pin<&mut Self>, id: i32, action: &QString) {
        let Some(row) = self.row(id).cloned() else {
            return;
        };
        let action = action.to_string();
        self.as_mut().mark_as_read(id);
        self.as_mut().activate(&row, &action);
        let number = row.hint("replyTarget").as_str().unwrap_or_default();
        match (row.app_id.as_str(), action.as_str()) {
            ("phone", "call_back") => {
                modem::dial(number);
                deep_link("phone", "", &json!({}));
            }
            ("usb", mode) => usb::choose(mode),
            ("phone", "message") => {
                deep_link("messages", "conversation", &json!({"number": number}));
            }
            ("messages", "inline-reply") => deep_link("messages", "", &json!({})),
            ("messages", "mark_read") => {
                telephonyd::mark_read(
                    row.hint("conversation")
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
            _ => {}
        }
    }

    fn reply(self: Pin<&mut Self>, id: i32, text: &QString) {
        if let Ok(id) = u32::try_from(id) {
            emit("NotificationReplied", (id, text.to_string()));
        }
        // Answering a text reads its thread, as opening it would.
        if let Some(thread) = self.row(id).and_then(|r| r.hint("conversation").as_str()) {
            telephonyd::mark_read(thread.to_owned());
        }
        self.replied(id, text);
    }

    /// A sender that left the bus can no longer finish its progress.
    fn sender_gone(mut self: Pin<&mut Self>, sender: &str) {
        let ids: Vec<i64> = self
            .senders
            .iter()
            .filter(|(_, s)| *s == sender)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.as_mut().dismiss(id, Some(3));
        }
    }
}

fn role_names(names: &[&str]) -> QHash<QHashPair_i32_QByteArray> {
    let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
    for (role, name) in (USER_ROLE + 1..).zip(names) {
        roles.insert(role, QByteArray::from(*name));
    }
    roles
}

/// The stacks `set_stacks` was handed.
fn model<'a>(
    stacks: Option<NonNull<NotificationStacks>>,
) -> Option<Pin<&'a mut NotificationStacks>> {
    // SAFETY: set_stacks's contract keeps it alive, and only the GUI thread
    // touches it; it is never moved, being a QObject.
    stacks.map(|mut p| unsafe { Pin::new_unchecked(p.as_mut()) })
}

impl From<&Row> for Card {
    fn from(row: &Row) -> Self {
        Self {
            id: row.id,
            app_id: stacks::app(&row.app_id).to_owned(),
            icon: if row.icon.is_empty() {
                "bell".to_owned()
            } else {
                row.icon.clone()
            },
            title: row.title.clone(),
            body: row.body.clone(),
            timestamp_ms: row.timestamp_ms,
        }
    }
}

#[derive(Default)]
pub struct NotificationStacksRust {
    open_app: QString,
    active: bool,
    stacks: Stacks,
    rows: Vec<Shown>,
}

const STACK_ROLES: [&str; 8] = [
    "notifId",
    "appId",
    "icon",
    "title",
    "body",
    "timestamp",
    "stackIndex",
    "stackSize",
];

impl NotificationStacks {
    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            i32::try_from(self.rows.len()).unwrap_or(i32::MAX)
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(shown) = usize::try_from(index.row())
            .ok()
            .and_then(|i| self.rows.get(i))
        else {
            return QVariant::default();
        };
        let card = &shown.card;
        let text = |s: &str| QVariant::from(&q(s));
        let int = |n: usize| QVariant::from(&i32::try_from(n).unwrap_or(i32::MAX));
        match role - USER_ROLE - 1 {
            0 => QVariant::from(&i32::try_from(card.id).unwrap_or_default()),
            1 => text(&card.app_id),
            2 => text(&card.icon),
            3 => text(&card.title),
            4 => text(&card.body),
            5 => QVariant::from(&card.timestamp_ms),
            6 => int(shown.index),
            7 => int(shown.size),
            _ => QVariant::default(),
        }
    }

    #[allow(clippy::unused_self, reason = "a QAbstractListModel override")]
    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        role_names(&STACK_ROLES)
    }

    fn set_open_app(mut self: Pin<&mut Self>, app: &QString) {
        if self.open_app != *app {
            self.as_mut().rust_mut().open_app = app.clone();
            self.as_mut().open_app_changed();
            self.sync();
        }
    }

    fn set_active(mut self: Pin<&mut Self>, active: bool) {
        if self.active != active {
            self.as_mut().rust_mut().active = active;
            self.as_mut().active_changed();
            self.sync();
        }
    }

    fn ids(&self, app: &QString) -> QList<i32> {
        let mut ids = QList::default();
        for id in self.stacks.ids(&app.to_string()) {
            ids.append(i32::try_from(id).unwrap_or_default());
        }
        ids
    }

    fn reset(self: Pin<&mut Self>, rows: &[Row]) {
        let mut rust = self.rust_mut();
        rust.stacks.clear();
        for row in rows.iter().filter(|r| r.on_lock_screen()) {
            rust.stacks.insert(Card::from(row));
        }
    }

    /// The cards in line with the stacks, row by row: a card already made
    /// stays (C9).
    fn sync(mut self: Pin<&mut Self>) {
        if !self.active {
            return;
        }
        if !self.open_app.is_empty() && !self.stacks.has(&self.open_app.to_string()) {
            self.as_mut().rust_mut().open_app = QString::default();
            self.as_mut().open_app_changed();
        }
        let new = self.stacks.shown(&self.open_app.to_string());
        let root = QModelIndex::default();
        let at = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
        for op in stacks::ops(&self.rows, &new) {
            match op {
                Op::Remove(i) => {
                    self.as_mut().begin_remove_rows(&root, at(i), at(i));
                    self.as_mut().rust_mut().rows.remove(i);
                    self.as_mut().end_remove_rows();
                }
                Op::Insert(i) => {
                    self.as_mut().begin_insert_rows(&root, at(i), at(i));
                    self.as_mut().rust_mut().rows.insert(i, new[i].clone());
                    self.as_mut().end_insert_rows();
                }
                Op::Move(from, to) => {
                    if self
                        .as_mut()
                        .begin_move_rows(&root, at(from), at(from), &root, at(to))
                    {
                        let mut rust = self.as_mut().rust_mut();
                        let row = rust.rows.remove(from);
                        rust.rows.insert(to, row);
                        self.as_mut().end_move_rows();
                    }
                }
                Op::Change(i) => {
                    self.as_mut().rust_mut().rows[i].clone_from(&new[i]);
                    let index = self.index(at(i), 0, &root);
                    self.as_mut()
                        .data_changed(&index, &index, &QList::default());
                }
            }
        }
    }
}

fn deep_link(app_id: &str, route: &str, params: &Json) {
    let (app, route, params) = (q(app_id), q(route), q(&params.to_string()));
    tasks::with(move |t| {
        t.launch_app_with_route(&app, &route, &params);
    });
}

/// The app it is from, at what it was about.
fn open(row: &Row) {
    if let Some(route) = row.hint("route").as_str() {
        let params = row.hint("routeParams");
        let empty = json!({});
        return deep_link(
            &row.app_id,
            route,
            if params.is_object() { params } else { &empty },
        );
    }
    match row.app_id.as_str() {
        "phone" => return deep_link("phone", "history", &json!({})),
        "messages" => {
            let target = row.hint("replyTarget").as_str().unwrap_or_default();
            return if target.is_empty() {
                deep_link("messages", "", &json!({}));
            } else {
                deep_link("messages", "conversation", &json!({"number": target}));
            };
        }
        _ => {}
    }
    let entry = row
        .hint("desktop-entry")
        .as_str()
        .unwrap_or_default()
        .to_owned();
    if let Some(app) = installed(&[&row.app_id, &entry]) {
        return deep_link(&app, "", &json!({}));
    }
    // An Android or desktop app the catalogue does not list: its window, or
    // the one its default action opens.
    let opens_itself = row
        .actions
        .as_array()
        .into_iter()
        .flatten()
        .any(|a| a["key"] == "default");
    let app = q(&row.app_id);
    tasks::with(move |mut t| {
        if !t.can_launch(&app) {
            return log::warn("notifications", format_args!("no app to show for {app}"));
        }
        if !t.as_mut().expect_window(&app) && !opens_itself {
            t.launch(&app.to_string());
        }
    });
}

fn emit<B>(member: &'static str, body: B)
where
    B: serde::Serialize + zbus::DynamicType + Send + Sync + 'static,
{
    io::spawn(async move {
        let Some(bus) = SERVER_BUS
            .lock()
            .unwrap_or_else(|_| std::process::abort())
            .clone()
        else {
            return;
        };
        if let Err(e) = bus
            .emit_signal(None::<&str>, PATH, NAME, member, &body)
            .await
        {
            log::warn("notifications", format_args!("{member}: {e}"));
        }
    });
}

/// A `QDataStream`'d `QVariant` (Qt 6: type id, null flag, value) as the D-Bus
/// value it stands for: the types a Nemo action passes.
fn unstream(mut b: &[u8]) -> Option<Value<'static>> {
    let mut take = |n: usize| -> Option<Vec<u8>> {
        let (head, rest) = b.split_at_checked(n)?;
        b = rest;
        Some(head.to_vec())
    };
    let kind = u32::from_be_bytes(take(4)?.try_into().ok()?);
    take(1)?;
    Some(match kind {
        1 => Value::Bool(take(1)?[0] != 0),
        2 => Value::I32(i32::from_be_bytes(take(4)?.try_into().ok()?)),
        3 => Value::U32(u32::from_be_bytes(take(4)?.try_into().ok()?)),
        4 => Value::I64(i64::from_be_bytes(take(8)?.try_into().ok()?)),
        5 => Value::U64(u64::from_be_bytes(take(8)?.try_into().ok()?)),
        6 => Value::F64(f64::from_be_bytes(take(8)?.try_into().ok()?)),
        10 => {
            let len = u32::from_be_bytes(take(4)?.try_into().ok()?);
            if len == u32::MAX {
                return Some(Value::from(String::new()));
            }
            let units: Vec<u16> = take(usize::try_from(len).ok()?)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            Value::from(String::from_utf16_lossy(&units))
        }
        _ => return None,
    })
}

/// "<service> <path> <interface> <method> <base64 arg>...".
fn nemo_call(hint: String) {
    io::spawn(async move {
        let parts: Vec<&str> = hint.split_whitespace().collect();
        let [service, path, interface, method, args @ ..] = parts.as_slice() else {
            return;
        };
        let mut body = StructureBuilder::new();
        for arg in args {
            let Some(value) = base64::engine::general_purpose::STANDARD
                .decode(arg)
                .ok()
                .and_then(|b| unstream(&b))
            else {
                return log::warn(
                    "notifications",
                    format_args!("{method}: an argument it cannot read"),
                );
            };
            body = body.append_field(value);
        }
        let call = async {
            let bus = io::session_bus().await?;
            if args.is_empty() {
                bus.call_method(Some(*service), *path, Some(*interface), *method, &())
                    .await
            } else {
                bus.call_method(
                    Some(*service),
                    *path,
                    Some(*interface),
                    *method,
                    &body.build()?,
                )
                .await
            }
        };
        if let Err(e) = call.await {
            log::warn("notifications", format_args!("{interface}.{method}: {e}"));
        }
    });
}

struct Server {
    qt: Qt,
}

/// The text of a "body-markup" string: tags dropped, entities resolved.
fn plain_text(markup: &str) -> String {
    let mut text = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some(open) = rest.find('<') {
        let tag = &rest[open + 1..];
        let named = tag
            .trim_start_matches('/')
            .starts_with(|c: char| c.is_ascii_alphabetic());
        if let Some(close) = tag.find('>').filter(|_| named) {
            text.push_str(&rest[..open]);
            if tag[..close]
                .trim_end_matches('/')
                .trim()
                .eq_ignore_ascii_case("br")
            {
                text.push('\n');
            }
            rest = &tag[close + 1..];
        } else {
            text.push_str(&rest[..=open]);
            rest = tag;
        }
    }
    text.push_str(rest);
    let entity = |e: &str| {
        quick_xml::escape::resolve_xml_entity(e).or_else(|| (e == "nbsp").then_some("\u{a0}"))
    };
    match quick_xml::escape::unescape_with(&text, entity) {
        Ok(std::borrow::Cow::Owned(resolved)) => resolved,
        _ => text,
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments, reason = "the spec's signature")]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        mut hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<u32> {
        let sender = h.sender().map_or_default(ToString::to_string);
        let pid = match h.sender() {
            Some(s) => fdo::DBusProxy::new(&io::session_bus().await?)
                .await?
                .get_connection_unix_process_id(s.clone().into())
                .await
                .ok(),
            None => None,
        };
        let text = |hints: &HashMap<String, OwnedValue>, key: &str| {
            hints
                .get(key)
                .and_then(|v| v.downcast_ref::<String>().ok())
                .unwrap_or_default()
        };
        let app_id = app_of(
            &app_name,
            &text(&hints, "desktop-entry"),
            pid.and_then(app_of_pid).as_deref(),
        );
        let image = hints.remove("image-data").and_then(|v| image_url(&v));
        let path = text(&hints, "image-path");
        let icon = image
            .or_else(|| (!path.is_empty()).then_some(path))
            .unwrap_or(app_icon);
        let mut metadata: serde_json::Map<String, Json> =
            hints.iter().map(|(k, v)| (k.clone(), to_json(v))).collect();
        metadata.remove(SOURCE_NAME);
        if !app_name.trim().is_empty() {
            metadata.insert(SOURCE_NAME.into(), Json::String(app_name));
        }
        let incoming = Incoming {
            app_id,
            replaces_id,
            icon,
            summary: plain_text(&summary),
            body: plain_text(&body),
            actions: actions
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[k, l]| (k.clone(), l.clone()))
                .collect(),
            hints: metadata,
            expire_timeout,
            sender,
            keep: true,
        };
        ipc::on_gui(&self.qt, move |n| n.receive(incoming)).await
    }

    async fn close_notification(&self, id: u32) -> fdo::Result<()> {
        ipc::on_gui(&self.qt, move |n| n.dismiss(i64::from(id), Some(3))).await
    }

    #[allow(clippy::unused_self, reason = "a D-Bus method")]
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec![
            "actions",
            "body",
            "body-markup",
            "icon-static",
            "persistence",
            "action-icons",
            "inline-reply",
        ]
    }

    #[allow(clippy::unused_self, reason = "a D-Bus method")]
    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        (
            "Marathon Notification Service",
            "Marathon OS",
            env!("CARGO_PKG_VERSION"),
            "1.2",
        )
    }

    /// KDE's inline reply.
    async fn invoke_reply(&self, id: u32, text: String) -> fdo::Result<()> {
        ipc::on_gui(&self.qt, move |n| {
            n.reply(i32::try_from(id).unwrap_or_default(), &q(&text));
        })
        .await
    }
}

/// Takes org.freedesktop.Notifications, and closes the progress of senders
/// that leave the bus. A connection the bus closes is replaced.
fn serve(qt: Qt) {
    io::spawn(async move {
        loop {
            let served = async {
                let bus = zbus::Connection::session().await?;
                bus.object_server()
                    .at(PATH, Server { qt: qt.clone() })
                    .await?;
                bus.request_name(NAME).await?;
                *SERVER_BUS.lock().unwrap_or_else(|_| std::process::abort()) = Some(bus.clone());
                let mut changes = fdo::DBusProxy::new(&bus)
                    .await?
                    .receive_name_owner_changed()
                    .await?;
                while let Some(change) = changes.next().await {
                    if let Ok(args) = change.args() {
                        if args.new_owner().is_none() {
                            let name = args.name().to_string();
                            qt.queue(move |n| n.sender_gone(&name)).ok();
                        }
                    }
                }
                zbus::Result::Ok(())
            };
            if let Err(e) = served.await {
                return log::warn("notifications", format_args!("cannot serve {NAME}: {e}"));
            }
            log::warn(
                "notifications",
                format_args!("LOST {NAME}'s connection; reconnecting"),
            );
            async_io::Timer::after(Duration::from_secs(1)).await;
        }
    });
}

mod proxy {
    use std::collections::HashMap;

    use zbus::Variant as Value;

    /// The server, as the shell's other Rust posts to it.
    #[zbus::proxy(
        interface = "org.freedesktop.Notifications",
        default_service = "org.freedesktop.Notifications",
        default_path = "/org/freedesktop/Notifications"
    )]
    pub trait Notifications {
        #[allow(clippy::too_many_arguments, reason = "the spec's signature")]
        fn notify(
            &self,
            app_name: &str,
            replaces_id: u32,
            app_icon: &str,
            summary: &str,
            body: &str,
            actions: &[&str],
            hints: HashMap<&str, Value<'_>>,
            expire_timeout: i32,
        ) -> zbus::Result<u32>;
        fn close_notification(&self, id: u32) -> zbus::Result<()>;
        #[zbus(signal)]
        fn action_invoked(&self, id: u32, action_key: String) -> zbus::Result<()>;
    }
}

enum Edit {
    Remove(usize),
    Insert(usize),
    Change(usize),
}

/// The removals (back to front), then the insertions and changes (front to
/// back) that make `old` into `new`; `None` if kept rows changed order.
/// The Hub's priority for the freedesktop urgency hint.
/// When the person was first shown a notification its sender posts again
/// (`x-marathon-seen`, ms since the epoch), in seconds no later than `now`.
fn seen_at(hints: &serde_json::Map<String, Json>, now: i64) -> Option<i64> {
    let at = hints.get("x-marathon-seen")?.as_i64()?;
    Some((at / 1000).clamp(0, now))
}

fn priority_of(hints: &serde_json::Map<String, Json>) -> i32 {
    match hints.get("urgency").and_then(Json::as_i64) {
        Some(0) => 0,
        Some(2) => 3,
        _ => 1,
    }
}

/// When an update arriving at `now` may show, if not at once: `UPDATE_EVERY`
/// after the last one shown at `last`.
fn held_until(last: Option<Instant>, now: Instant) -> Option<Instant> {
    last.map(|t| t + UPDATE_EVERY).filter(|due| *due > now)
}

fn edits(old: &[Row], new: &[Row]) -> Option<Vec<Edit>> {
    let new_at: HashMap<i64, usize> = new.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let old_at: HashMap<i64, usize> = old.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let kept_old = old
        .iter()
        .map(|r| r.id)
        .filter(|id| new_at.contains_key(id));
    let kept_new = new
        .iter()
        .map(|r| r.id)
        .filter(|id| old_at.contains_key(id));
    if !kept_old.eq(kept_new) {
        return None;
    }
    let mut out: Vec<Edit> = (0..old.len())
        .rev()
        .filter(|&i| !new_at.contains_key(&old[i].id))
        .map(Edit::Remove)
        .collect();
    for (i, row) in new.iter().enumerate() {
        match old_at.get(&row.id) {
            Some(&j) if old[j] != *row => out.push(Edit::Change(i)),
            Some(_) => {}
            None => out.push(Edit::Insert(i)),
        }
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{
        app_from_cgroup, edits, held_until, installed_in, plain_text, retain_source_name, seen_at,
        source_summaries, Edit, Row, SOURCE_NAME, UPDATE_EVERY,
    };
    use crate::apps::App;
    use serde_json::json;

    #[test]
    fn an_id_ending_in_desktop_is_found_as_it_is() {
        let app = |id: &str, name: &str| App {
            id: id.into(),
            name: name.into(),
            ..App::default()
        };
        let all = [
            app("org.telegram.desktop", "Telegram"),
            app("org.gnome.Fractal", "Fractal"),
        ];
        let found = |c: &[&str]| installed_in(&all, c);
        assert_eq!(
            found(&["org.telegram.desktop"]).as_deref(),
            Some("org.telegram.desktop")
        );
        assert_eq!(
            found(&["org.gnome.Fractal.desktop"]).as_deref(),
            Some("org.gnome.Fractal")
        );
        assert_eq!(
            found(&["", "fractal"]).as_deref(),
            Some("org.gnome.Fractal")
        );
        assert_eq!(found(&["Telegram Desktop"]), None);
    }

    #[test]
    fn a_repeat_keeps_the_time_it_was_first_shown() {
        let hints = |value: serde_json::Value| value.as_object().unwrap().clone();
        assert_eq!(seen_at(&hints(json!({})), 2_000), None);
        assert_eq!(
            seen_at(&hints(json!({"x-marathon-seen": 1_500_999})), 2_000),
            Some(1_500)
        );
        assert_eq!(
            seen_at(&hints(json!({"x-marathon-seen": 9_000_000})), 2_000),
            Some(2_000)
        );
        assert_eq!(
            seen_at(&hints(json!({"x-marathon-seen": "x"})), 2_000),
            None
        );
    }

    #[test]
    fn an_update_in_place_is_one_change_not_a_removal_and_a_post() {
        let row = |id: i64, body: &str| Row {
            id,
            body: body.into(),
            ..Row::default()
        };
        let old = [row(9, "Syncing 1 of 40"), row(8, "")];
        let new = [row(9, "Syncing 2 of 40"), row(8, "")];
        assert!(matches!(
            edits(&old, &new).as_deref(),
            Some([Edit::Change(0)])
        ));
    }

    #[test]
    fn only_a_plain_update_calls_for_attention_again() {
        let row = |hints: serde_json::Value| Row {
            hints: hints.as_object().unwrap().clone(),
            ..Row::default()
        };
        assert!(row(json!({"category": "im.received"})).alerts_again());
        assert!(!row(json!({"resident": true})).alerts_again());
        assert!(!row(json!({"value": 40})).alerts_again());
        assert!(!row(json!({"suppress-sound": true})).alerts_again());
    }

    #[test]
    fn updates_show_at_most_every_update_interval() {
        let t = std::time::Instant::now();
        assert_eq!(held_until(None, t), None);
        let soon = t + UPDATE_EVERY / 3;
        assert_eq!(held_until(Some(t), soon), Some(t + UPDATE_EVERY));
        assert_eq!(held_until(Some(t), t + UPDATE_EVERY), None);
    }

    #[test]
    fn clearing_the_hub_keeps_progress_and_resident_rows() {
        let row = |hints: serde_json::Value| Row {
            hints: hints.as_object().unwrap().clone(),
            ..Row::default()
        };
        assert!(row(json!({"resident": true, "tag": "usb"})).stays_on_clear());
        assert!(row(json!({"value": 40})).stays_on_clear());
        assert!(!row(json!({"resident": false})).stays_on_clear());
        assert!(!row(json!({"category": "im.received"})).stays_on_clear());
    }

    #[test]
    fn the_lock_screen_shows_unread_events_not_states() {
        let row = |hints: serde_json::Value| Row {
            hints: hints.as_object().unwrap().clone(),
            ..Row::default()
        };
        assert!(row(json!({"category": "email.arrived"})).on_lock_screen());
        assert!(row(json!({"resident": false})).on_lock_screen());
        assert!(!row(json!({"resident": true, "tag": "usb"})).on_lock_screen());
        let read = Row {
            read: true,
            ..row(json!({}))
        };
        assert!(!read.on_lock_screen());
    }

    #[test]
    fn what_waits_for_someone_lights_the_status_led() {
        let row = |hints: serde_json::Value| Row {
            app_id: "phone".into(),
            timestamp_ms: 5_000,
            hints: hints.as_object().unwrap().clone(),
            ..Row::default()
        };
        let light = |hints| row(hints).light().map(|w| (w.at, w.call, w.app));
        assert_eq!(
            light(json!({"category": "call"})),
            Some((5, true, "phone".into()))
        );
        for hints in [json!({"category": "message"}), json!({})] {
            assert_eq!(light(hints), Some((5, false, "phone".into())));
        }
        for quiet in [
            json!({"category": "system"}),
            json!({"category": "transfer.complete"}),
            json!({"category": "x-android.status"}),
            json!({"urgency": 0}),
            json!({"value": 40}),
            json!({"resident": true}),
        ] {
            assert_eq!(row(quiet).light(), None);
        }
        let read = Row {
            read: true,
            ..row(json!({"category": "call"}))
        };
        assert_eq!(read.light(), None);
    }

    #[test]
    fn rows_change_in_place_without_a_reset() {
        let row = |id, title: &str| Row {
            id,
            title: title.into(),
            ..Row::default()
        };
        let old = vec![row(3, "c"), row(2, "b"), row(1, "a")];
        let new = vec![row(4, "d"), row(3, "c"), row(1, "a, read")];
        let mut rows = old.clone();
        for edit in edits(&old, &new).unwrap() {
            match edit {
                Edit::Remove(i) => drop(rows.remove(i)),
                Edit::Insert(i) => rows.insert(i, new[i].clone()),
                Edit::Change(i) => rows[i].clone_from(&new[i]),
            }
        }
        assert_eq!(rows, new);
        // A kept row that moved can't be patched in place.
        assert!(edits(&old, &[row(1, "a"), row(3, "c")]).is_none());
    }

    #[test]
    fn source_names_survive_later_updates_without_a_name() {
        let row = |id, app: &str, read, name: &str| Row {
            id,
            app_id: app.into(),
            title: String::new(),
            body: String::new(),
            icon: String::new(),
            timestamp_ms: id,
            read,
            actions: json!([]),
            hints: if name.is_empty() {
                serde_json::Map::new()
            } else {
                serde_json::Map::from_iter([(SOURCE_NAME.into(), json!(name))])
            },
        };
        let rows = [
            row(3, "org.example.client", true, ""),
            row(2, "org.example.other", false, "Other"),
            row(1, "org.example.client", false, "Pocket Reader"),
        ];
        let mut replacement = serde_json::Map::new();
        retain_source_name("org.example.client", &mut replacement, &rows);
        assert_eq!(replacement[SOURCE_NAME], "Pocket Reader");
        replacement.insert(SOURCE_NAME.into(), json!("Renamed Reader"));
        retain_source_name("org.example.client", &mut replacement, &rows);
        assert_eq!(replacement[SOURCE_NAME], "Renamed Reader");
        assert_eq!(
            source_summaries(&rows),
            [
                ("org.example.client", 1, "Pocket Reader"),
                ("org.example.other", 1, "Other"),
            ]
        );
    }

    #[test]
    fn a_process_is_the_app_its_cgroup_says() {
        assert_eq!(
            app_from_cgroup("/user.slice/marathon-apps/marathon-app-clock").as_deref(),
            Some("clock")
        );
        assert_eq!(
            app_from_cgroup("/app.slice/app-flatpak-org.gnome.Maps-12345.scope").as_deref(),
            Some("org.gnome.Maps")
        );
        assert_eq!(
            app_from_cgroup("/app.slice/app-gnome-org.gnome.Nautilus-3456.scope").as_deref(),
            Some("org.gnome.Nautilus")
        );
        assert_eq!(
            app_from_cgroup("/app.slice/app-org.kde.kate@1.service").as_deref(),
            Some("org.kde.kate")
        );
        assert_eq!(app_from_cgroup("/user.slice/session.scope"), None);
    }

    #[test]
    fn markup_becomes_plain_text() {
        assert_eq!(
            plain_text("Reposted &quot;Watches&quot;"),
            "Reposted \"Watches\""
        );
        assert_eq!(
            plain_text("<b>Ann</b>: it&#8217;s &lt;3 &amp; more"),
            "Ann: it\u{2019}s <3 & more"
        );
        assert_eq!(plain_text("one<br/>two<br>three"), "one\ntwo\nthree");
        assert_eq!(
            plain_text("<a href=\"x\">link</a>&nbsp;&#x1F600;"),
            "link\u{a0}\u{1F600}"
        );
    }

    #[test]
    fn plain_text_is_left_alone() {
        assert_eq!(plain_text("a < b > c"), "a < b > c");
        assert_eq!(plain_text("Tom & Jerry"), "Tom & Jerry");
        assert_eq!(plain_text("5 <3"), "5 <3");
        assert_eq!(plain_text("an &unknown; entity"), "an &unknown; entity");
    }
}
