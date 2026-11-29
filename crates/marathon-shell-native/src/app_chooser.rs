//! xdg-desktop-portal's `AppChooser` backend: "Open with", when an app opens
//! a file or link more than one app takes and the portal has no settled
//! choice, shown in the shell's share sheet (QML `AppChooserPortal`). One
//! request at a time, as with the file chooser. The portal remembers each
//! choice in the permission store and stops asking once it is a habit.

#![allow(
    clippy::unused_self,
    clippy::needless_pass_by_value,
    clippy::used_underscore_binding,
    reason = "D-Bus methods: zbus hands them owned arguments and the portal's unused ones"
)]

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard, OnceLock};

use cxx_qt::Threading;
use cxx_qt_lib::QString;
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
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    unsafe extern "RustQt" {
        #[qobject]
        type AppChooserPortal = super::AppChooserPortalRust;

        /// appId, text (the file's name or the link), targets [{id, name,
        /// icon}], the last choice first.
        #[qsignal]
        fn requested(self: Pin<&mut AppChooserPortal>, request: &QMap_QString_QVariant);
        /// The request went (the app gave up, or a newer one replaced it).
        #[qsignal]
        fn closed(self: Pin<&mut AppChooserPortal>);

        #[qinvokable]
        fn choose(self: &AppChooserPortal, app_id: &QString);
        #[qinvokable]
        fn cancel(self: &AppChooserPortal);
    }

    impl cxx_qt::Threading for AppChooserPortal {}
    impl cxx_qt::Initialize for AppChooserPortal {}
}

use qobject::AppChooserPortal;

type Answer = (u32, HashMap<String, OwnedValue>);

#[derive(DeserializeDict, Type, Default)]
#[zbus(signature = "dict")]
struct Options {
    last_choice: Option<String>,
    uri: Option<String>,
    filename: Option<String>,
    activation_token: Option<String>,
}

struct Pending {
    handle: OwnedObjectPath,
    app_id: String,
    text: String,
    last_choice: String,
    activation_token: Option<String>,
    reply: async_channel::Sender<Answer>,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static QT: OnceLock<cxx_qt::CxxQtThread<AppChooserPortal>> = OnceLock::new();

fn pending() -> MutexGuard<'static, Option<Pending>> {
    PENDING.lock().unwrap_or_else(|_| std::process::abort())
}

/// Ends the request in flight: 0 chosen, 1 cancelled, 2 gone.
fn finish(response: u32, results: HashMap<String, OwnedValue>) {
    let Some(p) = pending().take() else { return };
    p.reply.try_send((response, results)).ok();
    unexport(p.handle);
}

fn gone(handle: &ObjectPath<'_>) {
    if pending()
        .as_ref()
        .is_none_or(|p| p.handle.as_ref() != *handle)
    {
        return;
    }
    finish(2, HashMap::new());
    if let Some(qt) = QT.get() {
        qt.queue(AppChooserPortal::closed).ok();
    }
}

/// The apps to offer, by desktop id, with their names and icons; the last
/// choice first. One with no desktop entry is not offered.
fn targets(choices: &[String], last_choice: &str) -> Vec<Value<'static>> {
    let mut ids: Vec<&String> = choices.iter().collect();
    ids.sort_by_key(|id| *id != last_choice);
    ids.into_iter()
        .filter_map(|id| {
            let (name, icon) = desktop::name_and_icon(id)?;
            Some(Value::from(HashMap::from([
                ("id", id.clone()),
                ("name", name),
                ("icon", icon),
            ])))
        })
        .collect()
}

/// Shows the request in flight with `choices`.
fn show(choices: &[String]) {
    let shown: HashMap<String, OwnedValue> = {
        let pending = pending();
        let Some(p) = pending.as_ref() else { return };
        [
            ("appId", Value::from(p.app_id.clone())),
            ("text", Value::from(p.text.clone())),
            ("targets", Value::from(targets(choices, &p.last_choice))),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), owned(v)))
        .collect()
    };
    if let Some(qt) = QT.get() {
        qt.queue(move |obj| obj.requested(&marathon_qt::qmap(&shown)))
            .ok();
    }
}

pub(crate) struct AppChooser;

#[interface(name = "org.freedesktop.impl.portal.AppChooser")]
impl AppChooser {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }

    async fn choose_application(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        choices: Vec<String>,
        options: Options,
    ) -> fdo::Result<Answer> {
        if QT.get().is_none() {
            return Err(fdo::Error::Failed("no app chooser".into()));
        }
        let old = pending().as_ref().map(|p| p.handle.clone());
        if let Some(old) = old {
            gone(&old.as_ref());
        }
        let (tx, rx) = async_channel::bounded(1);
        let handle = OwnedObjectPath::from(handle);
        export(&handle, gone).await?;
        let text = options.filename.or(options.uri).unwrap_or_default();
        *pending() = Some(Pending {
            handle,
            app_id,
            text,
            last_choice: options.last_choice.unwrap_or_default(),
            activation_token: options.activation_token,
            reply: tx,
        });
        show(&choices);
        rx.recv()
            .await
            .map_err(|e| fdo::Error::Failed(format!("the shell is stopping: {e}")))
    }

    fn update_choices(&self, handle: ObjectPath<'_>, choices: Vec<String>) {
        if pending()
            .as_ref()
            .is_some_and(|p| p.handle.as_ref() == handle)
        {
            show(&choices);
        }
    }
}

#[derive(Default)]
pub struct AppChooserPortalRust;

impl cxx_qt::Initialize for AppChooserPortal {
    fn initialize(self: Pin<&mut Self>) {
        QT.set(self.qt_thread()).ok();
    }
}

impl AppChooserPortal {
    fn choose(&self, app_id: &QString) {
        let token = pending().as_ref().and_then(|p| p.activation_token.clone());
        let mut results =
            HashMap::from([("choice".to_owned(), owned(Value::from(app_id.to_string())))]);
        if let Some(token) = token {
            results.insert("activation_token".to_owned(), owned(Value::from(token)));
        }
        finish(0, results);
    }

    fn cancel(&self) {
        finish(1, HashMap::new());
    }
}
