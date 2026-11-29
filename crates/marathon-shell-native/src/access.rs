//! xdg-desktop-portal's Access backend: the yes-or-no question a portal asks
//! for an app (the camera, location, a screenshot), shown as the shell's
//! `AccessDialog` (QML `AccessPortal`). Questions wait their turn. The portal
//! itself keeps the answer in the permission store, and takes any response
//! but a grant as a lasting no; so a question nobody answered (the app gave
//! up, or home was pressed) fails instead, and is asked again next time.

#![allow(
    clippy::unused_self,
    clippy::needless_pass_by_value,
    clippy::used_underscore_binding,
    reason = "D-Bus methods: zbus hands them owned arguments and the portal's unused ones"
)]

use std::collections::{HashMap, VecDeque};
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard, OnceLock};

use cxx_qt::Threading;
use cxx_qt_lib::{QMap, QMapPair_QString_QVariant, QString};
use zbus::{fdo, interface};
use zbus::{
    DeserializeDict, ObjectPath, OwnedObjectPath, OwnedVariant as OwnedValue, Type,
    Variant as Value,
};

use crate::desktop;
use crate::portal::{export, owned, unexport};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    unsafe extern "RustQt" {
        #[qobject]
        type AccessPortal = super::AccessPortalRust;

        /// appId, appName, appIcon, title, subtitle, body, icon, denyLabel,
        /// grantLabel, choices [{id, label, options [{id, label}], value}]
        #[qsignal]
        fn requested(self: Pin<&mut AccessPortal>, request: &QMap_QString_QVariant);
        /// The question shown went: the app gave up on it.
        #[qsignal]
        fn closed(self: Pin<&mut AccessPortal>);

        /// choices: id -> value.
        #[qinvokable]
        fn answer(self: &AccessPortal, granted: bool, choices: &QMap_QString_QVariant);
        /// Left unanswered: the portal asks again next time.
        #[qinvokable]
        fn dismiss(self: &AccessPortal);
    }

    impl cxx_qt::Threading for AccessPortal {}
    impl cxx_qt::Initialize for AccessPortal {}
}

use qobject::AccessPortal;

type Choice = (String, String, Vec<(String, String)>, String);
type Answer = (u32, HashMap<String, OwnedValue>);

#[derive(DeserializeDict, Type, Default)]
#[zbus(signature = "dict")]
struct Options {
    deny_label: Option<String>,
    grant_label: Option<String>,
    icon: Option<String>,
    choices: Option<Vec<Choice>>,
}

struct Question {
    handle: OwnedObjectPath,
    shown: HashMap<String, OwnedValue>,
    /// None: unanswered.
    reply: async_channel::Sender<Option<Answer>>,
}

static QUEUE: Mutex<VecDeque<Question>> = Mutex::new(VecDeque::new());
static QT: OnceLock<cxx_qt::CxxQtThread<AccessPortal>> = OnceLock::new();

fn queue() -> MutexGuard<'static, VecDeque<Question>> {
    QUEUE.lock().unwrap_or_else(|_| std::process::abort())
}

/// Shows the question at the front, if there is one.
fn show_next() {
    let Some(shown) = queue().front().map(|q| {
        q.shown
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.try_clone().ok()?)))
            .collect::<HashMap<_, _>>()
    }) else {
        return;
    };
    if let Some(qt) = QT.get() {
        qt.queue(move |obj| obj.requested(&marathon_qt::qmap(&shown)))
            .ok();
    }
}

/// Answers the question at the front and moves on.
fn finish(answer: Option<Answer>) {
    let Some(q) = queue().pop_front() else { return };
    q.reply.try_send(answer).ok();
    unexport(q.handle);
    show_next();
}

/// The app gave up: its question goes unanswered, and if it was the one on
/// screen the next takes its place.
fn gone(handle: &ObjectPath<'_>) {
    let mut queue = queue();
    let Some(at) = queue.iter().position(|q| q.handle.as_ref() == *handle) else {
        return;
    };
    let Some(q) = queue.remove(at) else { return };
    drop(queue);
    q.reply.try_send(None).ok();
    unexport(q.handle);
    if at == 0 {
        if let Some(qt) = QT.get() {
            qt.queue(AccessPortal::closed).ok();
        }
        show_next();
    }
}

fn shown_choices(choices: Vec<Choice>) -> Vec<Value<'static>> {
    choices
        .into_iter()
        .map(|(id, label, options, initial)| {
            let options: Vec<Value<'_>> = options
                .into_iter()
                .map(|(i, l)| Value::from(HashMap::from([("id", i), ("label", l)])))
                .collect();
            Value::from(HashMap::from([
                ("id", Value::from(id)),
                ("label", Value::from(label)),
                ("options", Value::from(options)),
                ("value", Value::from(initial)),
            ]))
        })
        .collect()
}

pub(crate) struct Access;

#[interface(name = "org.freedesktop.impl.portal.Access")]
impl Access {
    #[allow(clippy::too_many_arguments, reason = "the portal's signature")]
    async fn access_dialog(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        options: Options,
    ) -> fdo::Result<Answer> {
        if QT.get().is_none() {
            return Err(fdo::Error::Failed("no access dialog".into()));
        }
        let (app_name, app_icon) = desktop::name_and_icon(&app_id).unwrap_or_default();
        let shown: HashMap<String, OwnedValue> = [
            ("appId", Value::from(app_id)),
            ("appName", Value::from(app_name)),
            ("appIcon", Value::from(app_icon)),
            ("title", Value::from(title)),
            ("subtitle", Value::from(subtitle)),
            ("body", Value::from(body)),
            ("icon", Value::from(options.icon.unwrap_or_default())),
            (
                "denyLabel",
                Value::from(options.deny_label.unwrap_or_default()),
            ),
            (
                "grantLabel",
                Value::from(options.grant_label.unwrap_or_default()),
            ),
            (
                "choices",
                Value::from(shown_choices(options.choices.unwrap_or_default())),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), owned(v)))
        .collect();

        let (tx, rx) = async_channel::bounded(1);
        let handle = OwnedObjectPath::from(handle);
        export(&handle, gone).await?;
        let first = {
            let mut queue = queue();
            queue.push_back(Question {
                handle,
                shown,
                reply: tx,
            });
            queue.len() == 1
        };
        if first {
            show_next();
        }
        rx.recv()
            .await
            .map_err(|e| fdo::Error::Failed(format!("the shell is stopping: {e}")))?
            .ok_or_else(|| fdo::Error::Failed("nobody answered".into()))
    }
}

#[derive(Default)]
pub struct AccessPortalRust;

impl cxx_qt::Initialize for AccessPortal {
    fn initialize(self: Pin<&mut Self>) {
        QT.set(self.qt_thread()).ok();
    }
}

impl AccessPortal {
    fn answer(&self, granted: bool, choices: &QMap<QMapPair_QString_QVariant>) {
        let chosen: Vec<(String, String)> = choices
            .iter()
            .map(|(k, v)| {
                (
                    k.to_string(),
                    v.value::<QString>().map_or_default(|s| s.to_string()),
                )
            })
            .collect();
        let mut results = HashMap::new();
        if !chosen.is_empty() {
            results.insert("choices".to_owned(), owned(Value::from(chosen)));
        }
        // The portal's responses: 0 granted, 1 denied.
        finish(Some((u32::from(!granted), results)));
    }

    fn dismiss(&self) {
        finish(None);
    }
}
