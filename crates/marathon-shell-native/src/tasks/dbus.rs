//! The shell's app services, `Navigation1`, `AppLifecycle1` and `AppStore1`,
//! and its calls to the apps: a runner's `Lifecycle1`, a desktop app's
//! `org.freedesktop.Application`, Deckard's Android runtime.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use cxx_qt_lib::QString;
use futures_lite::{future, StreamExt as _};
use serde::Serialize;
use zbus::fdo;
use zbus::message::Header;
use zbus::proxy::{CacheProperties, MethodFlags};
use zbus::{DynamicType, Variant as Value};

use super::{q, Qt, Tasks};
use crate::{apps, gate, io, ipc, log};

pub(super) fn export(qt: Qt) {
    ipc::export("Navigation", Navigation1 { qt: qt.clone() });
    ipc::export("AppLifecycle", AppLifecycle1 { qt });
    ipc::export("AppStore", AppStore1);
}

pub(super) fn foreground_changed(app_id: &str) {
    ipc::signal("Navigation", "ForegroundAppChanged", (app_id.to_owned(),));
}

pub(super) fn switcher_changed(app_id: &str) {
    ipc::signal("Navigation", "SwitcherAppChanged", (app_id.to_owned(),));
}

/// To the app's runner only: the parameters can carry a secret, such as a
/// Wi-Fi join code's password.
pub(super) fn deep_link(app_id: &str, route: &str, params: &str) {
    ipc::signal_to(
        Some(runner_name(app_id)),
        "Navigation",
        "DeepLinkRequested",
        (app_id.to_owned(), route.to_owned(), params.to_owned()),
    );
}

fn launched(app_id: &str, target: &str, ok: bool) {
    if ok {
        ipc::signal("Navigation", "AppLaunched", (app_id.to_owned(),));
    } else {
        ipc::signal(
            "Navigation",
            "NavigationFailed",
            (target.to_owned(), "Failed to launch app".to_owned()),
        );
    }
}

fn not_empty(app_id: &str) -> fdo::Result<()> {
    if app_id.is_empty() {
        return Err(fdo::Error::InvalidArgs("appId cannot be empty".into()));
    }
    Ok(())
}

async fn known_caller(h: &Header<'_>) -> fdo::Result<String> {
    ipc::caller(h)
        .await
        .ok_or_else(|| fdo::Error::AccessDenied("Unknown caller".into()))
}

async fn service(h: &Header<'_>) -> fdo::Result<()> {
    if ipc::caller(h)
        .await
        .is_some_and(|c| c.starts_with("service:"))
    {
        return Ok(());
    }
    Err(fdo::Error::AccessDenied(
        "Only a session service may ask".into(),
    ))
}

#[derive(Clone)]
struct Navigation1 {
    qt: Qt,
}

// Launching needs no permission: it shows nothing a tap on the home grid
// would not.
#[zbus::interface(name = "org.marathonos.Shell.Navigation1")]
impl Navigation1 {
    async fn launch_app(&self, app_id: String) -> fdo::Result<bool> {
        not_empty(&app_id)?;
        let session_gone = super::launch::is_android_app_id(&app_id)
            && android_session_owned().await == Some(false);
        let id = app_id.clone();
        let ok = ipc::on_gui(&self.qt, move |mut obj| {
            if session_gone {
                obj.as_mut().invalidate_android_session(&id);
            }
            obj.launch(&id)
        })
        .await?;
        launched(&app_id, &app_id, ok);
        Ok(ok)
    }

    /// An external Android launcher has already sent its Binder launch. Raise
    /// its existing window, or accept the next one, without sending a second
    /// launcher intent. Like `LaunchApp`, this only changes visible UI state.
    async fn show_android_app(&self, app_id: String) -> fdo::Result<bool> {
        if !super::launch::is_android_app_id(&app_id) {
            return Err(fdo::Error::InvalidArgs("Expected an Android app ID".into()));
        }
        ipc::on_gui(&self.qt, move |obj| {
            if !obj.can_launch(&q(&app_id)) {
                return false;
            }
            obj.show_android_app(&app_id)
        })
        .await
    }

    /// Closes the app as its card's close does. Not for apps, which could
    /// otherwise close one another: the person's own tools (app-push) and
    /// session services may.
    async fn close_app(&self, app_id: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        not_empty(&app_id)?;
        if ipc::caller(&h)
            .await
            .is_some_and(|c| !c.starts_with("service:"))
        {
            return Err(fdo::Error::AccessDenied("An app may not close apps".into()));
        }
        let id = q(&app_id);
        ipc::on_gui(&self.qt, move |obj| obj.close_app(&id, false)).await
    }

    /// Starts the app without bringing it to the front (Pilot's overlay).
    async fn start_app_in_background(&self, app_id: String) -> fdo::Result<bool> {
        not_empty(&app_id)?;
        let id = q(&app_id);
        let ok = ipc::on_gui(&self.qt, move |obj| obj.start_app_in_background(&id)).await?;
        launched(&app_id, &app_id, ok);
        Ok(ok)
    }

    async fn navigate(&self, uri: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        known_caller(&h).await?;
        let Some(path) = uri.strip_prefix("marathon://") else {
            return Err(fdo::Error::InvalidArgs(
                "URI must start with marathon://".into(),
            ));
        };
        let app_id = path.split('/').next().unwrap_or_default().to_owned();
        if app_id.is_empty() {
            return Err(fdo::Error::InvalidArgs(
                "Could not parse appId from URI".into(),
            ));
        }
        let id = app_id.clone();
        let ok = ipc::on_gui(&self.qt, move |obj| obj.launch(&id)).await?;
        launched(&app_id, &uri, ok);
        Ok(ok)
    }

    /// The runner reads the route as `MARATHON_APP_ROUTE` and its parameters
    /// as `MARATHON_APP_ROUTE_PARAMS` (the lock screen's Emergency call).
    async fn launch_app_with_route(
        &self,
        app_id: String,
        route: String,
        params_json: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<bool> {
        known_caller(&h).await?;
        not_empty(&app_id)?;
        let id = q(&app_id);
        let ok = ipc::on_gui(&self.qt, move |obj| {
            obj.launch_app_with_route(&id, &q(&route), &q(&params_json))
        })
        .await?;
        launched(&app_id, &app_id, ok);
        Ok(ok)
    }

    /// What a sandboxed app's `xdg-open` asks (marathon-xdg-open): a web,
    /// mail or phone link, or a file of its storage, opened through the portal's
    /// `OpenURI` in the app that takes it. An app cannot reach the portal
    /// or start another app itself.
    async fn open_uri(&self, uri: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        const PORTAL: &str = "org.freedesktop.portal.Desktop";
        const PATH: &str = "/org/freedesktop/portal/desktop";
        const OPEN_URI: &str = "org.freedesktop.portal.OpenURI";
        let none = HashMap::<&str, Value<'_>>::new();
        let bus = io::session_bus().await?;
        if ["https://", "http://", "mailto:", "tel:"]
            .iter()
            .any(|scheme| uri.starts_with(scheme))
        {
            known_caller(&h).await?;
            bus.call_method(
                Some(PORTAL),
                PATH,
                Some(OPEN_URI),
                "OpenURI",
                &("", uri, none),
            )
            .await?;
            return Ok(());
        }
        ipc::admit(&h, "Navigation", &["storage"]).await?;
        let path = url::Url::parse(&uri)
            .ok()
            .filter(|u| u.scheme() == "file")
            .and_then(|u| u.to_file_path().ok())
            .or_else(|| uri.starts_with('/').then(|| uri.clone().into()))
            .and_then(|p| crate::sandbox::storage_file(&p, &crate::sandbox::storage_paths()))
            .ok_or_else(|| {
                fdo::Error::AccessDenied("Only a link or a file in the app's storage".into())
            })?;
        // Marathon's own apps have no desktop files for the portal to find:
        // a picture goes to Gallery.
        if mime_guess::from_path(&path)
            .first()
            .is_some_and(|m| m.type_() == mime_guess::mime::IMAGE)
        {
            let params = serde_json::json!({ "path": path }).to_string();
            let ok = ipc::on_gui(&self.qt, move |obj| {
                obj.launch_app_with_route(&q("gallery"), &q("/image"), &q(&params))
            })
            .await?;
            launched("gallery", "gallery", ok);
            return Ok(());
        }
        let file = std::fs::File::open(&path).map_err(|e| fdo::Error::Failed(e.to_string()))?;
        let fd = zbus::Fd::from(std::os::fd::OwnedFd::from(file));
        bus.call_method(
            Some(PORTAL),
            PATH,
            Some(OPEN_URI),
            "OpenFile",
            &("", fd, none),
        )
        .await?;
        Ok(())
    }

    /// Services only: an app could otherwise list what else runs.
    async fn app_id_for_pid(&self, pid: u32, #[zbus(header)] h: Header<'_>) -> fdo::Result<String> {
        service(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.app_for_pid(i64::from(pid))).await
    }

    /// "" on the home screen, the switcher or the lock screen.
    async fn get_foreground_app(&self) -> fdo::Result<String> {
        ipc::on_gui(&self.qt, |obj| obj.foreground_app_id().to_string()).await
    }

    /// The Android app the switcher shows just minimised, else "".
    async fn get_switcher_app(&self) -> fdo::Result<String> {
        ipc::on_gui(&self.qt, |obj| obj.switcher_app.clone()).await
    }

    /// Services only (Deckard): the app's window comes in front now, or
    /// the next one it maps within 10 s; false while locked.
    async fn expect_app_window(
        &self,
        app_id: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<bool> {
        service(&h).await?;
        ipc::on_gui(&self.qt, move |obj| {
            if app_id.is_empty() || obj.locked {
                return false;
            }
            obj.expect_window(&q(&app_id));
            true
        })
        .await
    }

    /// Services only: off cards and screenshots until its card goes.
    async fn set_app_window_secure(
        &self,
        app_id: String,
        secure: bool,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        service(&h).await?;
        if !app_id.is_empty() {
            ipc::on_gui(&self.qt, move |obj| obj.set_app_secure(&q(&app_id), secure)).await?;
        }
        Ok(())
    }

    /// Services only: no bars while the app is in front.
    async fn set_app_window_fullscreen(
        &self,
        app_id: String,
        fullscreen: bool,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        service(&h).await?;
        if !app_id.is_empty() {
            ipc::on_gui(&self.qt, move |obj| {
                obj.set_app_fullscreen(&q(&app_id), fullscreen);
            })
            .await?;
        }
        Ok(())
    }

    /// Services only: the app's window is see-through and stands over
    /// `under_id`'s, "" for none.
    async fn set_app_window_over(
        &self,
        app_id: String,
        under_id: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        service(&h).await?;
        ipc::on_gui(&self.qt, move |obj| {
            obj.set_app_over(&q(&app_id), &q(&under_id));
        })
        .await
    }

    // The shade has only toggles the lock screen gates already, and QML
    // keeps it shut while locked.
    async fn show_quick_settings(&self) -> fdo::Result<bool> {
        self.quick_settings(1).await
    }

    async fn hide_quick_settings(&self) -> fdo::Result<bool> {
        self.quick_settings(0).await
    }

    async fn toggle_quick_settings(&self) -> fdo::Result<bool> {
        self.quick_settings(2).await
    }
}

pub(super) async fn android_session_owned() -> Option<bool> {
    let bus = io::session_bus().await.ok()?;
    let dbus = fdo::DBusProxy::new(&bus).await.ok()?;
    let name = "org.marathonos.Deckard.Session".try_into().ok()?;
    dbus.name_has_owner(name).await.ok()
}

/// Whether `names` all came free on `bus` within `limit`: a killed
/// runner's connections close as it dies, not as it is killed.
pub(super) async fn names_released(
    bus: &zbus::Connection,
    names: &[String],
    limit: Duration,
) -> zbus::Result<bool> {
    let dbus = fdo::DBusProxy::new(bus).await?;
    let mut changes = dbus.receive_name_owner_changed().await?;
    let mut held = Vec::new();
    for name in names {
        if dbus.name_has_owner(name.as_str().try_into()?).await? {
            held.push(name.as_str());
        }
    }
    let released = async {
        while !held.is_empty() {
            let Some(change) = changes.next().await else {
                return false;
            };
            if let Ok(args) = change.args() {
                if args.new_owner().is_none() {
                    held.retain(|n| *n != args.name().as_str());
                }
            }
        }
        true
    };
    let timeout = async {
        async_io::Timer::after(limit).await;
        false
    };
    Ok(future::or(released, timeout).await)
}

impl Navigation1 {
    async fn quick_settings(&self, mode: i32) -> fdo::Result<bool> {
        ipc::on_gui(&self.qt, move |obj| obj.quick_settings_requested(mode)).await?;
        Ok(true)
    }
}

#[derive(Clone)]
struct AppLifecycle1 {
    qt: Qt,
}

/// Background work an app claims, so it does not freeze: navigation,
/// recording, a download. Playback and calls the shell sees for itself.
#[zbus::interface(name = "org.marathonos.Shell.AppLifecycle1")]
impl AppLifecycle1 {
    /// A handle, refcounted per category; only a category the app's
    /// manifest declares.
    async fn begin_background_task(
        &self,
        category: String,
        reason: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<u32> {
        // The app's own words, for no one yet.
        drop(reason);
        if h.sender()
            .is_some_and(|s| !gate::in_window(s.as_str(), "BeginBackgroundTask"))
        {
            return Err(fdo::Error::LimitsExceeded("Rate limit exceeded".into()));
        }
        let app_id = known_caller(&h).await?;
        if !apps::get(&app_id).is_some_and(|a| a.background_capabilities.contains(&category)) {
            gate::denied(&app_id, &format!("background:{category}"));
            return Err(fdo::Error::AccessDenied(format!(
                "Category '{category}' not declared in manifest"
            )));
        }
        ipc::on_gui(&self.qt, move |obj| obj.begin_claim(&app_id, &category)).await?
    }

    async fn end_background_task(
        &self,
        handle: u32,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<bool> {
        let app_id = known_caller(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.end_claim(handle, &app_id)).await
    }

    async fn get_my_capabilities(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<Vec<String>> {
        let Some(app_id) = ipc::caller(&h).await else {
            return Ok(Vec::new());
        };
        ipc::on_gui(&self.qt, move |obj| obj.capabilities_of(&app_id)).await
    }
}

#[derive(Clone)]
struct AppStore1;

async fn system(h: &Header<'_>) -> fdo::Result<()> {
    ipc::admit(h, "AppStore", &["system"]).await.map(drop)
}

/// What the Store's and Settings' sandboxes cannot do themselves.
#[zbus::interface(name = "org.marathonos.Shell.AppStore1")]
impl AppStore1 {
    /// flatpak --user must run outside the Store's private home. The
    /// handler checks each verb and ref; only the scheme is checked here.
    async fn run_store_url(&self, url: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        system(&h).await?;
        if !url.starts_with("marathon-store://") {
            return Err(fdo::Error::InvalidArgs(
                "Not a marathon-store:// URL".into(),
            ));
        }
        let mut child = std::process::Command::new("/usr/bin/marathon-store-handler")
            .arg(url)
            .spawn()
            .map_err(|e| {
                fdo::Error::Failed(format!("Could not start marathon-store-handler: {e}"))
            })?;
        io::spawn(async move {
            blocking::unblock(move || child.wait()).await.ok();
        });
        Ok(())
    }

    async fn can_uninstall(
        &self,
        app_id: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<bool> {
        system(&h).await?;
        Ok(marathon_apps::install::can_uninstall(&app_id))
    }

    /// The outcome comes as `UninstallComplete` or `UninstallFailed`.
    async fn uninstall(&self, app_id: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        system(&h).await?;
        crate::apps::with(move |apps| {
            apps.uninstall(&QString::from(&app_id));
        });
        Ok(())
    }

    /// The installed Flatpaks, id and name, which Settings can leave
    /// without the ambience's colours.
    async fn flatpak_apps(
        &self,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<Vec<(String, String)>> {
        system(&h).await?;
        Ok(apps::all()
            .into_iter()
            .filter(|a| a.kind == "flatpak")
            .map(|a| (a.id, a.name))
            .collect())
    }
}

/// An uninstall's outcome, for `AppStore1`'s callers; an empty error is
/// success.
pub(crate) fn uninstalled(app_id: &str, error: &str) {
    if error.is_empty() {
        ipc::signal("AppStore", "UninstallComplete", (app_id.to_owned(),));
    } else {
        ipc::signal(
            "AppStore",
            "UninstallFailed",
            (app_id.to_owned(), error.to_owned()),
        );
    }
}

/// The runner's bus name, as it sanitises it.
pub(crate) fn runner_name(app_id: &str) -> String {
    let id: String = app_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("org.marathonos.AppRunner.{id}")
}

async fn call_runner<B>(app_id: &str, method: &str, body: &B) -> zbus::Result<zbus::Message>
where
    B: Serialize + DynamicType,
{
    let bus = io::session_bus().await?;
    bus.call_method(
        Some(runner_name(app_id).as_str()),
        "/org/marathonos/AppRunner/Lifecycle",
        Some("org.marathonos.AppRunner.Lifecycle1"),
        method,
        body,
    )
    .await
}

/// Never waits: a runner may be waiting on a frame only the GUI thread sends.
pub(super) fn runner<B>(app_id: &str, method: &'static str, body: B)
where
    B: Serialize + DynamicType + Send + Sync + 'static,
{
    let id = app_id.to_owned();
    io::spawn(async move {
        call_runner(&id, method, &body).await.ok();
    });
}

/// Per app: whether its runner was last told its cover is shown, and a
/// count of changes, so a delayed hide knows it is still the latest.
static COVERS: LazyLock<Mutex<HashMap<String, (bool, u64)>>> = LazyLock::new(Mutex::default);

fn covers() -> MutexGuard<'static, HashMap<String, (bool, u64)>> {
    COVERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the cover is on screen, for the runner. A hide is sent only if it
/// still holds a moment later: the switcher hides and shows its cards again
/// as a window lands on one, and that Inactive/Active pair made every app
/// redraw its cover just after it appeared.
pub(super) fn cover_visible(app_id: &str, visible: bool) {
    let (show, seq) = {
        let mut covers = covers();
        let (shown, seq) = covers.entry(app_id.to_owned()).or_default();
        *seq += 1;
        let show = visible && !*shown;
        *shown |= visible;
        (show, *seq)
    };
    if show {
        runner(app_id, "SetCoverStatus", (1,));
    } else if !visible {
        let id = app_id.to_owned();
        io::spawn(async move {
            async_io::Timer::after(Duration::from_millis(250)).await;
            let hide = covers()
                .get_mut(&id)
                .is_some_and(|(shown, at)| *at == seq && std::mem::take(shown));
            if hide {
                call_runner(&id, "SetCoverStatus", &(0,)).await.ok();
            }
        });
    }
}

/// The back gesture's latest progress, for the one call at a time that
/// carries it: a finger moves faster than an app may answer.
#[derive(Default)]
struct BackDrag {
    waiting: Option<f64>,
    calling: bool,
}

static BACK_DRAG: Mutex<BackDrag> = Mutex::new(BackDrag {
    waiting: None,
    calling: false,
});

fn back_drag() -> MutexGuard<'static, BackDrag> {
    BACK_DRAG.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows the app the back gesture as it is drawn: 0 to 1, below 0 when it is
/// let go of. The app says what the back would do (`backDragAnswered`).
pub(super) fn runner_back_drag(qt: Qt, app_id: String, progress: f64) {
    {
        let mut drag = back_drag();
        drag.waiting = Some(progress);
        if std::mem::replace(&mut drag.calling, true) {
            return;
        }
    }
    io::spawn(async move {
        loop {
            let progress = {
                let mut drag = back_drag();
                let Some(progress) = drag.waiting.take() else {
                    drag.calling = false;
                    return;
                };
                progress
            };
            let outcome = call_runner(&app_id, "BackDrag", &(progress,))
                .await
                .ok()
                .and_then(|m| m.body().deserialize::<i32>().ok());
            if let Some(outcome) = outcome.filter(|_| progress >= 0.0) {
                let id = app_id.clone();
                qt.queue(move |obj| obj.back_drag_answered_by(&id, outcome))
                    .ok();
            }
        }
    });
}

/// The runner pops its own stack, or says it has nothing to pop.
pub(super) fn runner_back(qt: Qt, app_id: String) {
    // A move still waiting would start a new gesture on the page below.
    back_drag().waiting = None;
    io::spawn(async move {
        let handled = call_runner(&app_id, "Back", &())
            .await
            .ok()
            .and_then(|m| m.body().deserialize::<bool>().ok())
            .unwrap_or(false);
        if !handled {
            qt.queue(move |obj| obj.runner_back_unhandled(&app_id)).ok();
        }
    });
}

/// The runner opens the page's menu, or says it has none.
pub(super) fn runner_menu(qt: Qt, app_id: String) {
    io::spawn(async move {
        let opened = call_runner(&app_id, "Menu", &())
            .await
            .ok()
            .and_then(|m| m.body().deserialize::<bool>().ok())
            .unwrap_or(false);
        if !opened {
            qt.queue(move |obj| obj.runner_menu_unhandled(&app_id)).ok();
        }
    });
}

/// A trackpad step: an app that cannot answer has moved nothing.
pub(super) fn runner_step(qt: Qt, app_id: String, dx: i32, dy: i32) {
    io::spawn(async move {
        let result = call_runner(&app_id, "Step", &(dx, dy))
            .await
            .ok()
            .and_then(|m| m.body().deserialize::<i32>().ok())
            .unwrap_or(0);
        qt.queue(move |obj| obj.runner_step_answered(&app_id, dx, dy, result))
            .ok();
    });
}

/// A Keel host's cover action strip: its height when the cover has actions.
pub(super) fn cover_action_strip(qt: Qt, app_id: String) {
    io::spawn(async move {
        let Ok(reply) = call_runner(&app_id, "CoverActionStrip", &()).await else {
            return;
        };
        let height = match reply.body().deserialize::<(i32, i32)>() {
            Ok((count, height)) if count > 0 => height,
            _ => 0,
        };
        qt.queue(move |obj| obj.set_cover_action_strip(&app_id, height))
            .ok();
    });
}

/// `then` runs once the runner has let go of its name, or after a second.
pub(super) fn prepare_freeze(
    qt: Qt,
    app_id: String,
    then: impl FnOnce(Pin<&mut Tasks>, String) + Send + 'static,
) {
    io::spawn(async move {
        let call = async { Some(call_runner(&app_id, "PrepareFreeze", &()).await) };
        let timeout = async {
            async_io::Timer::after(Duration::from_secs(1)).await;
            None
        };
        match future::or(call, timeout).await {
            Some(Ok(_)) => {}
            Some(Err(e)) => log::warn("tasks", format_args!("PrepareFreeze for {app_id}: {e}")),
            None => log::warn(
                "tasks",
                format_args!("PrepareFreeze for {app_id}: no answer"),
            ),
        }
        qt.queue(move |obj| then(obj, app_id)).ok();
    });
}

/// Whether the running app took `org.freedesktop.Application.Activate`
/// on its desktop id (a D-Bus-activatable app, `GApplication`, `KDBusService`).
pub(super) async fn activate(app_id: &str) -> bool {
    let path = format!("/{}", app_id.replace('.', "/").replace('-', "_"));
    let call = async {
        let bus = io::session_bus().await?;
        let proxy = zbus::proxy::Builder::<zbus::Proxy<'_>>::new(&bus)
            .destination(app_id)
            .path(path.as_str())
            .interface("org.freedesktop.Application")
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        proxy
            .call_with_flags::<_, _, ()>(
                "Activate",
                MethodFlags::NO_AUTO_START,
                &(HashMap::<String, Value<'_>>::new(),),
            )
            .await
    };
    call.await.is_ok()
}

/// MPRIS's playing player is an app's: by its bus name's process, else by
/// its desktop entry (a flatpak's player reaches the bus through
/// xdg-dbus-proxy, whose process is not the app's).
pub(crate) fn playback_changed(bus_name: String, desktop_entry: String, playing: bool) {
    io::spawn(async move {
        let pid = if playing {
            player_pid(&bus_name).await
        } else {
            None
        };
        super::with(move |obj| {
            let app = pid
                .map(|p| obj.app_for_pid(i64::from(p)))
                .filter(|a| !a.is_empty());
            let app = app
                .or_else(|| (playing && obj.pid_for(&desktop_entry) > 0).then_some(desktop_entry))
                .unwrap_or_default();
            obj.playback(&app);
        });
    });
}

async fn player_pid(bus_name: &str) -> Option<u32> {
    let bus = io::session_bus().await.ok()?;
    fdo::DBusProxy::new(&bus)
        .await
        .ok()?
        .get_connection_unix_process_id(bus_name.try_into().ok()?)
        .await
        .ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use std::process::{Child, Command};
    use std::time::Duration;

    use super::names_released;

    struct Daemon(Child);

    impl Drop for Daemon {
        fn drop(&mut self) {
            self.0.kill().ok();
            self.0.wait().ok();
        }
    }

    #[test]
    fn a_replacement_waits_for_the_old_runners_names() {
        let found = std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("dbus-daemon").is_file()));
        if !found {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("bus");
        let address = format!("unix:path={}", socket.display());
        let _daemon = Daemon(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--nopidfile"])
                .arg(format!("--address={address}"))
                .spawn()
                .unwrap(),
        );
        for _ in 0..100 {
            if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let names = vec![
            "org.marathonos.AppRunner.music".to_owned(),
            "org.marathonos.music".to_owned(),
        ];
        async_io::block_on(async {
            let shell = zbus::connection::Builder::address(address.as_str())
                .build()
                .await
                .unwrap();
            assert!(names_released(&shell, &names, Duration::ZERO)
                .await
                .unwrap());

            let old = zbus::connection::Builder::address(address.as_str())
                .name("org.marathonos.music")
                .build()
                .await
                .unwrap();
            assert!(
                !names_released(&shell, &names, Duration::from_millis(200))
                    .await
                    .unwrap(),
                "held by the old runner"
            );

            let dies = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                drop(old);
            });
            assert!(
                names_released(&shell, &names, Duration::from_secs(5))
                    .await
                    .unwrap(),
                "free once its connection closes"
            );
            dies.join().unwrap();
        });
    }
}
