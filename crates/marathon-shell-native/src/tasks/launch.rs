//! Launching: an app comes forward if it runs, else it starts, from a warm
//! spare where it can; its process and its windows are matched to it as
//! they come.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::pin::Pin;
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList, QVariant};

use super::{dbus, later, pool, q, Launch, Map, Tasks, TasksRust};
use crate::apps::{self, App};
use crate::{app_ids, bus_proxy, desktop, io, log, sandbox};

/// A launcher process (`deckard-launch app launch`) is not the app: its window
/// may come this long after it exits.
const EXITED_LAUNCH_GRACE: Duration = Duration::from_secs(30);
/// An app with no process of its own keeps its card this long after its
/// last window, for a replacement.
const WINDOW_GRACE: Duration = Duration::from_secs(1);
/// How long after a back an Android app's window going is its closing.
const BACK_CLOSES: Duration = Duration::from_secs(3);
const EXPECT_WINDOW: Duration = Duration::from_secs(10);
/// Android can replace its first toplevel while the cold session finishes booting.
const ANDROID_HANDOFF_GRACE: Duration = Duration::from_secs(45);
/// A second tap within this of the first starts no second copy.
const LAUNCH_HOLD: Duration = Duration::from_secs(10);
/// How long a launcher may take to start before its launch is dropped.
const LAUNCHER_START_LIMIT: Duration = Duration::from_secs(10);
/// How long a replacement waits for a killed runner to let go of its names.
const NAMES_RELEASE_LIMIT: Duration = Duration::from_secs(3);

/// Flatpak hands a sandbox the accessibility bus, and Qt then runs as if a
/// screen reader were on (Telegram's "Screen Reader mode"). The shell's
/// `GBM_BACKENDS_PATH` names the host's `/usr/lib/gbm`, which in a runtime is
/// the runtime's own: Element's Chromium found no GBM backend there and
/// never opened a window.
const FLATPAK_RUN: &str = "flatpak run --no-a11y-bus --unset-env=GBM_BACKENDS_PATH ";

/// A Flatpak left on its toolkit's own colours: no generated gtk.css or KDE
/// palette, no KDE platform theme, libadwaita's own accent. The portal still
/// gives it the light or dark scheme.
const UNTHEMED_FLATPAK: &str = "flatpak run --no-a11y-bus --unset-env=GBM_BACKENDS_PATH \
    --nofilesystem=xdg-config/gtk-4.0 \
    --nofilesystem=xdg-config/kdeglobals --nofilesystem=xdg-data/color-schemes \
    --unset-env=QT_QPA_PLATFORMTHEME --env=ADW_DEBUG_ACCENT_COLOR=blue ";

/// Chromium keeps its keys in plain text on a desktop it doesn't know, so an
/// Electron app (Signal, Element) said it found no keyring; GNOME's name
/// makes it use the Secret Service. Only those apps get it: Qt picks its
/// platform theme from the same variable. Signal's Flatpak passes its own
/// store, plain text unless `SIGNAL_PASSWORD_STORE` says otherwise, and first
/// shows a dialog warning of it.
const ELECTRON_DESKTOP: &str =
    "--env=XDG_CURRENT_DESKTOP=marathon:GNOME --env=SIGNAL_PASSWORD_STORE=gnome-libsecret ";

/// The command a Flatpak's desktop entry runs, with Marathon's options.
fn flatpak_exec(exec: &str, themed: bool, electron: bool) -> String {
    let run = if themed {
        FLATPAK_RUN
    } else {
        UNTHEMED_FLATPAK
    };
    let run = if electron {
        format!("{run}{ELECTRON_DESKTOP}")
    } else {
        run.to_owned()
    };
    exec.replacen("flatpak run ", &run, 1)
}

/// Whether a Flatpak's `metadata` builds it on Electron's base app.
fn electron_base(metadata: &str) -> bool {
    metadata
        .lines()
        .filter_map(|l| l.trim().strip_prefix("base="))
        .any(|base| base.split('/').nth(1) == Some("org.electronjs.Electron2.BaseApp"))
}

/// The installed Flatpak's metadata, the user's installation first.
pub(crate) fn is_electron_flatpak(app_id: &str) -> bool {
    [
        marathon_rt::dirs::home().join(".local/share/flatpak/app"),
        Path::new("/var/lib/flatpak/app").to_path_buf(),
    ]
    .iter()
    .find_map(|dir| std::fs::read_to_string(dir.join(app_id).join("current/active/metadata")).ok())
    .is_some_and(|m| electron_base(&m))
}

/// Android desktop files are rewritten during a session cutover. The
/// catalogue may still hold the old launcher until Shell restarts.
fn android_exec(app: &App) -> String {
    desktop_entry(&app.id)
        .map(|entry| entry.exec)
        .filter(|command| !command.is_empty())
        .unwrap_or_else(|| app.exec.clone())
}

pub(super) fn is_android_app_id(app_id: &str) -> bool {
    app_ids::android_package(app_id).is_some_and(|package| package.contains('.'))
}

fn is_foreground_flatpak_run(command: &str) -> bool {
    let words: Vec<&str> = command.split_ascii_whitespace().collect();
    let Some(flatpak) = words.iter().position(|program| {
        Path::new(program)
            .file_name()
            .is_some_and(|name| name == "flatpak")
    }) else {
        return false;
    };
    words.get(flatpak + 1) == Some(&"run") && !words[flatpak + 2..].contains(&"--background")
}

fn process_is_live(pid: i64) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| stat.rsplit_once(')').map(|(_, rest)| rest.to_owned()))
        .and_then(|rest| rest.split_whitespace().next().map(str::to_owned))
        .is_some_and(|state| state != "Z")
}

fn discard_app_windows(
    windows: &mut HashMap<String, Vec<i32>>,
    clients: &mut HashMap<i32, i64>,
    app_id: &str,
) {
    if let Some(old_windows) = windows.remove(app_id) {
        clients.retain(|surface, _| !old_windows.contains(surface));
    }
}

#[derive(Default)]
pub(super) struct ForegroundLaunches {
    next: u64,
    current: u64,
}

#[derive(Clone, Copy)]
pub(super) struct AndroidHandoff {
    deadline: Instant,
    foreground_generation: u64,
}

impl AndroidHandoff {
    fn active(self, now: Instant, launches: &ForegroundLaunches) -> bool {
        now < self.deadline && launches.owns_foreground(self.foreground_generation)
    }
}

impl ForegroundLaunches {
    fn begin(&mut self) -> u64 {
        self.next = self.next.wrapping_add(1).max(1);
        self.current = self.next;
        self.current
    }

    fn owns_foreground(&self, generation: u64) -> bool {
        generation != 0 && generation == self.current
    }
}

/// Its process tree reaches `ancestor`.
pub(super) fn descends_from(pid: i64, ancestor: i64) -> bool {
    let mut cursor = pid;
    for _ in 0..64 {
        if cursor == ancestor {
            return true;
        }
        let Ok(stat) = fs::read_to_string(format!("/proc/{cursor}/stat")) else {
            return false;
        };
        let Some(parent) = stat
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().nth(1))
            .and_then(|p| p.parse::<i64>().ok())
        else {
            return false;
        };
        if parent <= 1 {
            return false;
        }
        cursor = parent;
    }
    false
}

/// A launch of the app not yet started or still running: it owns the app's
/// card and registration, whatever an older process of the app does.
fn has_launch<'a>(mut launches: impl Iterator<Item = &'a Launch>, app_id: &str) -> bool {
    launches.any(|launch| launch.app_id == app_id)
}

impl TasksRust {
    fn launch_of(&self, app_id: &str) -> bool {
        has_launch(
            self.pending_by_command
                .values()
                .chain(self.active_by_pid.values()),
            app_id,
        )
    }

    /// A background start that can still map a window: a launch in
    /// flight, or a live process.
    fn background_start_live(&self, app_id: &str) -> bool {
        self.background_launches.contains(app_id)
            && (self.launch_of(app_id)
                || self.exited_launches.contains_key(app_id)
                || self
                    .app_to_pid
                    .get(app_id)
                    .is_some_and(|pid| process_is_live(*pid)))
    }

    /// `pid` exited: its launch, and whether a newer launch keeps its app.
    fn end_launch(&mut self, pid: i64) -> Option<(Launch, bool)> {
        let launch = self.active_by_pid.remove(&pid)?;
        let kept = self.launch_of(&launch.app_id);
        Some((launch, kept))
    }

    /// `command` never started: its launch, and whether the app stays.
    fn fail_launch(&mut self, command: &str) -> Option<(Launch, bool)> {
        let launch = self.pending_by_command.remove(command)?;
        self.launching.remove(&launch.app_id);
        let kept = self.launch_of(&launch.app_id) || self.windows.contains_key(&launch.app_id);
        Some((launch, kept))
    }
}

/// Whether any of `commands` is Deckard's launcher.
fn android_launcher_runs<'a>(mut commands: impl Iterator<Item = &'a String>) -> bool {
    commands.any(|command| command.starts_with(app_ids::LAUNCHER))
}

/// An OS app's manifest `dbus` names.
fn manifest_names(app_id: &str) -> Option<marathon_apps::apps::BusNames> {
    marathon_apps::apps::find(app_id)
        .filter(|a| a.is_system)
        .map(|a| a.dbus)
}

/// The names `app_id`'s runner may own on the session bus.
fn app_bus_names(app_id: &str) -> Vec<String> {
    let names = manifest_names(app_id);
    bus_proxy::Policy {
        app_id,
        names: names.as_ref(),
        ..bus_proxy::Policy::default()
    }
    .owned()
}

/// An entry kept off the grid (Waydroid's stock Android apps) still
/// launches by its id.
fn desktop_entry(app_id: &str) -> Option<App> {
    let found = desktop::find(app_id)?;
    let map = desktop::parse(&QString::from(&*found.to_string_lossy()));
    let text = |k: &str| {
        map.get(&q(k))
            .and_then(|v| v.value::<QString>())
            .map_or_default(|s| s.to_string())
    };
    Some(App {
        id: text("id"),
        name: text("name"),
        icon: text("icon"),
        kind: text("type"),
        exec: text("exec"),
        ..App::default()
    })
}

/// The app's Keel Actions manifest, so its runner owns
/// `org.marathonos.<appId>`.
pub(super) fn serves_keel_actions(app_id: &str) -> bool {
    if app_id.is_empty() {
        return false;
    }
    let dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    let file = format!("keel/actions/org.marathonos.{app_id}.json");
    std::iter::once(marathon_rt::dirs::data())
        .chain(dirs.split(':').map(std::path::PathBuf::from))
        .any(|d| d.join(&file).is_file())
}

impl Tasks {
    /// Makes this app the only in-flight launch allowed to claim foreground.
    fn claim_foreground(mut self: Pin<&mut Self>, app_id: &str) -> u64 {
        let mut rust = self.as_mut().rust_mut();
        let generation = rust.foreground_launches.begin();
        for launch in rust.pending_by_command.values_mut() {
            if launch.app_id == app_id {
                launch.foreground_generation = generation;
            }
        }
        for launch in rust.active_by_pid.values_mut() {
            if launch.app_id == app_id {
                launch.foreground_generation = generation;
            }
        }
        for launch in rust.exited_launches.values_mut() {
            if launch.app_id == app_id {
                launch.foreground_generation = generation;
            }
        }
        generation
    }

    /// What it knows of the app: the grid's entry, its card, its desktop entry.
    fn resolve(&self, app_id: &str) -> Option<App> {
        if app_id.is_empty() {
            return None;
        }
        if let Some(app) = apps::get(app_id) {
            return Some(app);
        }
        if let Some(task) = self.task(app_id) {
            let name = if task.title.is_empty() {
                app_id.to_owned()
            } else {
                task.title.clone()
            };
            let kind = if task.kind.is_empty() {
                "native".to_owned()
            } else {
                task.kind.clone()
            };
            return Some(App {
                id: app_id.to_owned(),
                name,
                icon: task.icon.clone(),
                kind,
                ..App::default()
            });
        }
        desktop_entry(app_id)
    }

    pub(crate) fn can_launch(&self, app_id: &QString) -> bool {
        self.resolve(&app_id.to_string()).is_some()
    }

    pub(super) fn launch_abandoned(mut self: Pin<&mut Self>, app_id: &QString) {
        let id = app_id.to_string();
        if self.as_mut().rust_mut().launching.remove(&id) {
            log::warn(
                "tasks",
                format_args!("{id}: launch abandoned, no window came"),
            );
        }
    }

    pub(super) fn is_app_launching(&self, app_id: &QString) -> bool {
        let id = app_id.to_string();
        self.launching.contains(&id)
            || self
                .android_handoffs
                .get(&id)
                .is_some_and(|handoff| handoff.active(Instant::now(), &self.foreground_launches))
    }

    pub(super) fn pid_for(&self, app_id: &str) -> i64 {
        self.app_to_pid.get(app_id).copied().unwrap_or(-1)
    }

    pub(super) fn pid_for_app_id(&self, app_id: &QString) -> i64 {
        self.pid_for(&app_id.to_string())
    }

    /// The app behind a runner's pid, or its bus proxy's.
    pub(super) fn app_for_pid(&self, pid: i64) -> String {
        self.pid_to_app
            .get(&pid)
            .or_else(|| {
                self.bus_proxies
                    .values()
                    .flatten()
                    .find(|p| p.pid == pid)
                    .map(|p| &p.app_id)
            })
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn app_id_for_pid(&self, pid: i64) -> QString {
        q(&self.app_for_pid(pid))
    }

    fn host_pid(&self, app_id: &str) -> i64 {
        self.active_by_pid
            .iter()
            .find(|(_, l)| l.app_id == app_id && desktop::is_keel_hosted(&q(&l.command)))
            .map_or(-1, |(pid, _)| *pid)
    }

    pub(super) fn is_keel_host(&self, app_id: &str) -> bool {
        self.host_pid(app_id) > 0
    }

    pub(super) fn is_keel_host_app(&self, app_id: &QString) -> bool {
        self.is_keel_host(&app_id.to_string())
    }

    /// The process to SIGTERM to stop the app: a hosted app's host, which
    /// turns SIGTERM into `CloseRequested`.
    pub(super) fn termination_pid(&self, app_id: &str) -> i64 {
        let host = self.host_pid(app_id);
        if host > 0 {
            host
        } else {
            self.pid_for(app_id)
        }
    }

    pub(super) fn is_marathon_app(app_id: &str) -> bool {
        apps::get(app_id).is_some_and(|a| a.kind == "marathon")
    }

    #[allow(clippy::unused_self, reason = "a QML invokable")]
    pub(super) fn set_cover_visible(&self, app_id: &QString, visible: bool) {
        if app_id.is_empty() {
            return;
        }
        let id = app_id.to_string();
        dbus::cover_visible(&id, visible);
        if visible {
            dbus::cover_action_strip(self.qt_thread(), id);
        }
    }

    pub(super) fn cover_action_strip(&self, app_id: &QString) -> i32 {
        self.cover_strips
            .get(&app_id.to_string())
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn set_cover_action_strip(mut self: Pin<&mut Self>, app_id: &str, height: i32) {
        let old = self
            .as_mut()
            .rust_mut()
            .cover_strips
            .insert(app_id.to_owned(), height);
        if old != Some(height) {
            self.cover_action_strip_changed(&q(app_id));
        }
    }

    /// A hosted Keel app learns from this whether it is in front; a
    /// runner takes it from its window.
    pub(super) fn set_app_active(&self, app_id: &str, active: bool) {
        let hosted = self.is_keel_host(app_id);
        if hosted {
            dbus::runner(app_id, "SetActive", (active,));
        }
        // Its cover's actions, read while it still runs: frozen, it cannot answer.
        if !active && (hosted || Self::is_marathon_app(app_id)) {
            dbus::cover_action_strip(self.qt_thread(), app_id.to_owned());
        }
    }

    pub(super) fn register_pid(mut self: Pin<&mut Self>, pid: i64, app_id: &str) {
        if pid <= 0 || app_id.is_empty() {
            return;
        }
        let mut rust = self.as_mut().rust_mut();
        rust.pid_to_app.insert(pid, app_id.to_owned());
        rust.app_to_pid.insert(app_id.to_owned(), pid);
        crate::gate::remember_pid(pid, app_id);
        self.as_mut().pid_registered(pid, &q(app_id));
        self.pid_seen(pid, app_id);
    }

    pub(crate) fn launch_app(self: Pin<&mut Self>, app_id: &QString) -> bool {
        let id = app_id.to_string();
        if !is_android_app_id(&id) {
            return self.launch(&id);
        }
        if !self.can_launch(app_id) {
            return false;
        }
        let qt = self.qt_thread();
        io::spawn(async move {
            let session_gone = dbus::android_session_owned().await == Some(false);
            qt.queue(move |mut obj| {
                if session_gone {
                    obj.as_mut().invalidate_android_session(&id);
                }
                obj.launch(&id);
            })
            .ok();
        });
        true
    }

    pub(crate) fn launch_app_with_route(
        mut self: Pin<&mut Self>,
        app_id: &QString,
        route: &QString,
        params_json: &QString,
    ) -> bool {
        let caller = self.foreground_app_id.to_string();
        if !caller.is_empty() && caller != app_id.to_string() {
            self.as_mut()
                .rust_mut()
                .callers
                .insert(app_id.to_string(), caller);
        }
        self.as_mut().rust_mut().pending_route = Some((route.to_string(), params_json.to_string()));
        let ok = self.as_mut().launch(&app_id.to_string());
        if !ok {
            self.as_mut().rust_mut().pending_route = None;
        }
        ok
    }

    fn take_route(mut self: Pin<&mut Self>) -> Option<(String, String)> {
        self.as_mut()
            .rust_mut()
            .pending_route
            .take()
            .filter(|(r, _)| !r.is_empty())
    }

    pub(super) fn start_app_in_background(mut self: Pin<&mut Self>, app_id: &QString) -> bool {
        let id = app_id.to_string();
        if id.is_empty() {
            return false;
        }
        let pid = self.pid_for(&id);
        if pid > 0 && !process_is_live(pid) {
            self.as_mut().forget_registered_pid(&id, pid);
        }
        if self.pid_for(&id) > 0 || self.launching.contains(&id) || self.task(&id).is_some() {
            self.wake(&id);
            return true;
        }
        let mut rust = self.as_mut().rust_mut();
        rust.background_launches.insert(id.clone());
        rust.starting_in_background = true;
        let ok = self.as_mut().launch(&id);
        let mut rust = self.as_mut().rust_mut();
        rust.starting_in_background = false;
        if !ok {
            rust.background_launches.remove(&id);
        }
        ok
    }

    fn show(self: Pin<&mut Self>, app: &App, kind: &str, surface_id: i32) {
        self.show_requested(
            &q(&app.id),
            &q(&app.name),
            &q(&app.icon),
            &q(kind),
            surface_id,
        );
    }

    fn open(self: Pin<&mut Self>, app: &App, restore: bool) {
        self.open_app_requested(&q(&app.id), &q(&app.name), &q(&app.icon), restore);
    }

    fn launched(mut self: Pin<&mut Self>, app: &App) {
        let id = q(&app.id);
        crate::permissions::with(move |p| p.request_declared_permissions(&id));
        if let Some((route, params)) = self.as_mut().take_route() {
            self.as_mut()
                .route_for_running_app(&q(&app.id), &q(&route), &q(&params));
            dbus::deep_link(&app.id, &route, &params);
        }
        self.app_launch_completed(&q(&app.id), &q(&app.name));
    }

    /// The session bus name is gone, but its Wayland disconnect can still be
    /// queued behind a new launch request. Do not restore that session's card.
    pub(super) fn invalidate_android_session(mut self: Pin<&mut Self>, app_id: &str) {
        {
            let mut rust = self.as_mut().rust_mut();
            let state = &mut *rust;
            discard_app_windows(&mut state.windows, &mut state.window_clients, app_id);
        }
        if self.task(app_id).is_some_and(|task| task.surface_id >= 0) {
            self.as_mut().update_task_window(app_id, -1);
        }
        let mut rust = self.as_mut().rust_mut();
        rust.android_handoffs.remove(app_id);
        rust.launching.remove(app_id);
        rust.expected_windows.remove(app_id);
        rust.pending_by_command
            .retain(|_, launch| launch.app_id != app_id);
        rust.exited_launches.remove(app_id);
        rust.active_by_pid
            .retain(|_, launch| launch.app_id != app_id);
        let pid = self.pid_for(app_id);
        if pid > 0 {
            self.as_mut().forget_registered_pid(app_id, pid);
        }
    }

    pub(crate) fn launch(mut self: Pin<&mut Self>, app_id: &str) -> bool {
        let Some(mut app) = self.resolve(app_id) else {
            log::warn("tasks", format_args!("no app {app_id} to launch"));
            self.as_mut()
                .app_launch_failed(&q(app_id), &q(app_id), &q("Invalid app object"));
            return false;
        };
        if app.kind.is_empty() {
            "marathon".clone_into(&mut app.kind);
        }
        let held = self.task(&app.id).filter(|t| t.surface_id >= 0).cloned();
        // Still starting in the background: show it as it maps. One whose
        // runner is gone would leave the splash waiting for nothing.
        let in_flight = self.background_start_live(&app.id);
        if !self.starting_in_background
            && held.is_none()
            && self.as_mut().rust_mut().background_launches.remove(&app.id)
            && in_flight
        {
            self.as_mut().claim_foreground(&app.id);
            self.as_mut().open(&app, false);
            let kind = app.kind.clone();
            self.as_mut().show(&app, &kind, -1);
            self.launched(&app);
            return true;
        }
        if self.launching.contains(&app.id) && held.is_none() {
            log::warn("tasks", format_args!("{} is already launching", app.id));
            return false;
        }
        let foreground_generation = if self.starting_in_background {
            0
        } else {
            self.as_mut().claim_foreground(&app.id)
        };
        // Running with a window: forward, not a second copy.
        if let Some(task) = held {
            self.as_mut().open(&app, true);
            self.as_mut().show(&app, &task.kind, task.surface_id);
            self.as_mut().rust_mut().launching.remove(&app.id);
            // An Android card can outlive its app (force-stopped under
            // another app's prompt); only Android knows whether to front
            // the task or start the app, and its window takes the card.
            if is_android_app_id(&app.id) {
                let exec = android_exec(&app);
                if !exec.is_empty() {
                    self.as_mut().spawn_requested(&q(&exec), &Map::default());
                }
            }
            self.launched(&app);
            return true;
        }
        self.as_mut().rust_mut().launching.insert(app.id.clone());
        self.as_mut().app_launch_started(&q(&app.id), &q(&app.name));
        let native = app.kind == "native" || app.kind == "flatpak";
        // Running without a window: a second instance would only hand off
        // to it, so the running one is asked for a window.
        if native && app.id.contains('.') {
            let registered_pid = self.pid_for(&app.id);
            if process_is_live(registered_pid) {
                self.activate_running(app, foreground_generation);
                return true;
            }
            if registered_pid > 0 {
                self.as_mut().forget_registered_pid(&app.id, registered_pid);
            }
        }
        if native {
            return self.launch_native(&app, foreground_generation);
        }
        // A runner that never showed its window keeps the app's bus names,
        // which the next one could not take until they are let go.
        if let Ok(stuck) = i32::try_from(self.pid_for(&app.id)) {
            if stuck > 0 {
                log::warn(
                    "tasks",
                    format_args!("{} runner {stuck} never showed a window: replaced", app.id),
                );
                // SAFETY: `stuck` is a validated positive process ID, so this
                // targets that process rather than a process group.
                if unsafe { libc::kill(stuck, libc::SIGKILL) } != 0 {
                    log::warn(
                        "tasks",
                        format_args!(
                            "cannot kill stale {} runner {stuck}: {}",
                            app.id,
                            std::io::Error::last_os_error()
                        ),
                    );
                }
                self.launch_after_release(app, foreground_generation);
                return true;
            }
        }
        self.launch_marathon(&app, foreground_generation)
    }

    /// The replacement starts once the killed runner's names are free.
    fn launch_after_release(self: Pin<&mut Self>, app: App, foreground_generation: u64) {
        let names = app_bus_names(&app.id);
        let qt = self.qt_thread();
        io::spawn(async move {
            let released = match io::session_bus().await {
                Ok(bus) => dbus::names_released(&bus, &names, NAMES_RELEASE_LIMIT).await,
                Err(e) => Err(e),
            };
            if !matches!(released, Ok(true)) {
                log::warn(
                    "tasks",
                    format_args!("{}: old runner's names still held: {released:?}", app.id),
                );
            }
            qt.queue(move |mut obj| {
                if obj.launching.contains(&app.id) {
                    obj.as_mut().launch_marathon(&app, foreground_generation);
                }
            })
            .ok();
        });
    }

    fn launch_native(mut self: Pin<&mut Self>, app: &App, foreground_generation: u64) -> bool {
        if !self.background_launches.contains(&app.id) {
            self.as_mut().open(app, false);
            self.as_mut().show(app, "native", -1);
        }
        let exec = if is_android_app_id(&app.id) {
            android_exec(app)
        } else if app.kind == "flatpak" {
            flatpak_exec(
                &app.exec,
                crate::settings::themed(&app.id),
                is_electron_flatpak(&app.id),
            )
        } else {
            app.exec.clone()
        };
        if !exec.is_empty() {
            let launch = Launch {
                app_id: app.id.clone(),
                name: app.name.clone(),
                icon: app.icon.clone(),
                kind: "native".to_owned(),
                command: exec.clone(),
                foreground_generation,
                ..Launch::default()
            };
            self.as_mut()
                .rust_mut()
                .pending_by_command
                .insert(exec.clone(), launch);
            if exec.starts_with(app_ids::LAUNCHER) {
                self.as_mut().wake(&app.id);
                self.as_mut().refresh_android_starting();
                // A launcher that never started has no exit to wait for.
                let command = exec.clone();
                later(self.qt_thread(), LAUNCHER_START_LIMIT, move |mut obj| {
                    if obj
                        .as_mut()
                        .rust_mut()
                        .pending_by_command
                        .remove(&command)
                        .is_some()
                    {
                        obj.refresh_android_starting();
                    }
                });
            }
            self.as_mut().spawn_requested(&q(&exec), &Map::default());
        }
        let id = app.id.clone();
        later(self.qt_thread(), LAUNCH_HOLD, move |mut obj| {
            obj.as_mut().rust_mut().launching.remove(&id);
        });
        self.launched(app);
        true
    }

    /// Android is starting while a `deckard-launch` the shell ran still
    /// runs: it starts the session, waits for Android to boot (and boots it
    /// again if the boot hangs) and only then hands the app over. The
    /// launch watchdog waits on that, not on a fixed guess.
    pub(super) fn refresh_android_starting(mut self: Pin<&mut Self>) {
        let starting = android_launcher_runs(
            self.pending_by_command
                .keys()
                .chain(self.active_by_pid.values().map(|launch| &launch.command)),
        );
        if starting != self.android_starting {
            self.as_mut().rust_mut().android_starting = starting;
            self.as_mut().android_starting_changed();
        }
    }

    /// `org.freedesktop.Application.Activate` on the desktop id; anything
    /// that does not answer it starts as before.
    fn activate_running(mut self: Pin<&mut Self>, app: App, foreground_generation: u64) {
        self.as_mut().wake(&app.id);
        // The window it maps in answer comes in front, as a launch's would:
        // without an activation token it would map in the background (a
        // GTK app playing on with its window closed never showed again).
        self.as_mut()
            .rust_mut()
            .expected_windows
            .insert(app.id.clone(), Instant::now() + EXPECT_WINDOW);
        log::warn(
            "tasks",
            format_args!("{}: running, asked for a window", app.id),
        );
        let qt = self.qt_thread();
        io::spawn(async move {
            let activated = dbus::activate(&app.id).await;
            qt.queue(move |mut obj| {
                if !obj
                    .foreground_launches
                    .owns_foreground(foreground_generation)
                {
                    obj.as_mut().rust_mut().launching.remove(&app.id);
                    return;
                }
                if !activated {
                    obj.launch_native(&app, foreground_generation);
                    return;
                }
                obj.as_mut().open(&app, false);
                // GTK answers Activate after its window has mapped; the
                // splash shown then took that window off the screen.
                match obj.task(&app.id).filter(|t| t.surface_id >= 0).cloned() {
                    Some(task) => obj.as_mut().show(&app, &task.kind, task.surface_id),
                    None => obj.as_mut().show(&app, "native", -1),
                }
                obj.as_mut().rust_mut().launching.remove(&app.id);
                obj.launched(&app);
            })
            .ok();
        });
    }

    pub(super) fn runner(
        &self,
        app_id: &str,
        permissions: &[String],
        storage_spare: bool,
    ) -> sandbox::Runner {
        let d = &self.device;
        let (app_width, app_height) = if d.viewport_width > 0 && d.viewport_height > 0 {
            (d.viewport_width, d.viewport_height)
        } else {
            (d.runner_width, d.runner_height)
        };
        sandbox::Runner {
            app_id: app_id.to_owned(),
            permissions: permissions.to_vec(),
            storage_spare,
            wayland_socket: String::new(),
            bus_dir: String::new(),
            render_node: d.render_node.clone(),
            thumbnails: d.thumbnails.clone(),
            dpi: if d.dpi > 0.0 { d.dpi } else { 160.0 },
            user_scale: d.user_scale,
            screen_width: d.screen_width,
            screen_height: d.screen_height,
            app_width,
            app_height,
        }
    }

    /// The sandbox's own Wayland socket, from the compositor.
    pub(super) fn open_sandbox_socket(
        mut self: Pin<&mut Self>,
        app_id: &str,
        instance: &str,
    ) -> Option<String> {
        self.as_mut()
            .sandbox_socket_requested(&q(app_id), &q(instance));
        let path = Path::new(&std::env::var("XDG_RUNTIME_DIR").unwrap_or_default())
            .join("marathon-sandbox")
            .join(instance);
        path.exists().then(|| path.to_string_lossy().into_owned())
    }

    /// The bus proxy for `app_id` in sandbox `instance`, listening.
    pub(super) fn start_bus_proxy(
        mut self: Pin<&mut Self>,
        app_id: &str,
        permissions: &[String],
        instance: &str,
    ) -> std::io::Result<()> {
        let names = manifest_names(app_id);
        let policy = bus_proxy::Policy {
            app_id,
            permissions,
            names: names.as_ref(),
        };
        let proxy = bus_proxy::start(&policy, instance)?;
        let mut rust = self.as_mut().rust_mut();
        let proxies = rust.bus_proxies.entry(instance.to_owned()).or_default();
        for spare in proxies.iter_mut() {
            spare.adopt(app_id);
        }
        proxies.push(proxy);
        Ok(())
    }

    /// A sandbox ended, or never started: its Wayland socket and its bus
    /// proxy go.
    pub(super) fn close_sandbox(mut self: Pin<&mut Self>, instance: &str) {
        self.as_mut().sandbox_socket_closed(&q(instance));
        self.as_mut().rust_mut().bus_proxies.remove(instance);
        bus_proxy::remove(instance);
    }

    /// How `app` starts; none, and the launch fails, without its sandbox.
    fn sandbox_policy(mut self: Pin<&mut Self>, app: &App) -> Option<sandbox::Policy> {
        match sandbox::Policy::current() {
            Ok(policy) => {
                if !policy.sandboxed() {
                    log::warn("tasks", format_args!("{} runs unsandboxed", app.id));
                }
                Some(policy)
            }
            Err(e) => {
                log::warn("tasks", format_args!("not launching {}: {e}", app.id));
                self.as_mut().rust_mut().launching.remove(&app.id);
                self.app_launch_failed(&q(&app.id), &q(&app.name), &q("No sandbox"));
                None
            }
        }
    }

    fn launch_marathon(mut self: Pin<&mut Self>, app: &App, foreground_generation: u64) -> bool {
        let Some(policy) = self.as_mut().sandbox_policy(app) else {
            return false;
        };
        if !self.background_launches.contains(&app.id) {
            self.as_mut().open(app, false);
            self.as_mut().show(app, &app.kind, -1);
        }
        let mut runner = self.runner(&app.id, &app.permissions, false);
        let webkit = sandbox::uses_webkit(&runner);
        let camera = sandbox::uses_camera(&runner);
        let mut env = sandbox::environment(&runner, &policy);
        // A spare can write every app's data: it takes only Marathon's own,
        // and not a web engine app's, the camera's or a terminal's, whose
        // confinement, environment or home is per app.
        let terminal = app.permissions.iter().any(|p| p == "terminal");
        if !sandbox::is_user_installed(&app.id) && !webkit && !camera && !terminal {
            let storage = app.permissions.iter().any(|p| p == "storage");
            let launch = Launch {
                app_id: app.id.clone(),
                name: app.name.clone(),
                icon: app.icon.clone(),
                kind: app.kind.clone(),
                command: format!("pool-adopt {}", app.id),
                foreground_generation,
                ..Launch::default()
            };
            if self
                .as_mut()
                .adopt_spare(storage, launch, &app.permissions, &env, &policy)
            {
                let qt = self.qt_thread();
                let id = app.id.clone();
                later(qt, LAUNCH_HOLD, move |mut obj| {
                    obj.as_mut().rust_mut().launching.remove(&id);
                });
                self.launched(app);
                return true;
            }
        }
        let mut instance = String::new();
        if policy.sandboxed() {
            instance = super::launch_uuid();
            if let Some(socket) = self.as_mut().open_sandbox_socket(&app.id, &instance) {
                runner.wayland_socket = socket;
            } else {
                log::warn(
                    "tasks",
                    format_args!("no sandbox Wayland socket for {}", app.id),
                );
                self.as_mut().rust_mut().launching.remove(&app.id);
                self.app_launch_failed(&q(&app.id), &q(&app.name), &q("No sandbox Wayland socket"));
                return false;
            }
            // No proxy, no launch: the app never gets the unfiltered bus.
            if let Err(e) = self
                .as_mut()
                .start_bus_proxy(&app.id, &app.permissions, &instance)
            {
                log::warn("tasks", format_args!("no bus proxy for {}: {e}", app.id));
                self.as_mut().close_sandbox(&instance);
                self.as_mut().rust_mut().launching.remove(&app.id);
                self.app_launch_failed(&q(&app.id), &q(&app.name), &q("No bus proxy"));
                return false;
            }
            runner.bus_dir = bus_proxy::dir(&instance).to_string_lossy().into_owned();
        }
        let mut argv = sandbox::argv(&runner, &pool::runner_path(), &policy);
        if let Some((route, params)) = self.as_mut().take_route() {
            argv.extend(["--route".to_owned(), route.clone()]);
            env.insert(q("MARATHON_APP_ROUTE"), QVariant::from(&q(&route)));
            if !params.is_empty() {
                env.insert(q("MARATHON_APP_ROUTE_PARAMS"), QVariant::from(&q(&params)));
            }
        }
        let command = argv.join(" ");
        let launch = Launch {
            app_id: app.id.clone(),
            name: app.name.clone(),
            icon: app.icon.clone(),
            kind: app.kind.clone(),
            command: command.clone(),
            sandbox_instance: instance,
            pid: -1,
            foreground_generation,
        };
        self.as_mut()
            .rust_mut()
            .pending_by_command
            .insert(command.clone(), launch);
        let arguments: QStringList = argv[1..].iter().map(|a| q(a)).collect();
        self.as_mut()
            .spawn_runner_requested(&q(&command), &q(&argv[0]), &arguments, &env);
        let id = app.id.clone();
        later(self.qt_thread(), LAUNCH_HOLD, move |mut obj| {
            obj.as_mut().rust_mut().launching.remove(&id);
        });
        let id = q(&app.id);
        crate::permissions::with(move |p| p.request_declared_permissions(&id));
        self.as_mut()
            .app_launch_completed(&q(&app.id), &q(&app.name));
        true
    }

    pub(super) fn app_launched(mut self: Pin<&mut Self>, command: &QString, pid: i64) {
        let Some(mut launch) = self
            .as_mut()
            .rust_mut()
            .pending_by_command
            .remove(&command.to_string())
        else {
            return;
        };
        launch.pid = pid;
        let app_id = launch.app_id.clone();
        {
            let mut rust = self.as_mut().rust_mut();
            rust.pid_to_app.insert(pid, app_id.clone());
            rust.app_to_pid.insert(app_id.clone(), pid);
            rust.active_by_pid.insert(pid, launch);
        }
        crate::gate::remember_pid(pid, &app_id);
        self.as_mut().pid_registered(pid, &q(&app_id));
    }

    pub(super) fn forget_registered_pid(mut self: Pin<&mut Self>, app_id: &str, pid: i64) -> bool {
        let (current, reverse) = {
            let mut rust = self.as_mut().rust_mut();
            let current = rust.app_to_pid.get(app_id) == Some(&pid);
            let reverse = rust.pid_to_app.get(&pid).is_some_and(|id| id == app_id);
            if current {
                rust.app_to_pid.remove(app_id);
            }
            if reverse {
                rust.pid_to_app.remove(&pid);
            }
            (current, reverse)
        };
        if reverse {
            crate::gate::forget_pid(pid);
            self.as_mut().pid_unregistered(pid, &q(app_id));
        }
        if current {
            self.as_mut().pid_gone(app_id);
        }
        current || reverse
    }

    pub(super) fn app_closed(mut self: Pin<&mut Self>, pid: i64) {
        self.as_mut().release_adopted(pid);
        let Some((launch, kept)) = self.as_mut().rust_mut().end_launch(pid) else {
            return;
        };
        if launch.command.starts_with(app_ids::LAUNCHER) {
            self.as_mut().refresh_android_starting();
        }
        if !launch.sandbox_instance.is_empty() {
            self.as_mut().close_sandbox(&launch.sandbox_instance);
        }
        // The app's pid may be the sandbox's inner runner (matched by its
        // window), which died with the sandbox.
        let own_pid = self.pid_for(&launch.app_id);
        let replacement_active = self
            .active_by_pid
            .values()
            .any(|active| active.app_id == launch.app_id);
        self.as_mut().forget_registered_pid(&launch.app_id, pid);
        if !replacement_active && own_pid != pid && !process_is_live(own_pid) {
            self.as_mut().forget_registered_pid(&launch.app_id, own_pid);
        } else if !replacement_active
            && own_pid != pid
            && is_foreground_flatpak_run(&launch.command)
        {
            // The inner process can outlive `flatpak run` briefly during
            // teardown. Recheck after the window grace, but only remove the
            // exact mapping observed now: a replacement launch may already
            // have registered a different PID.
            let app_id = launch.app_id.clone();
            later(self.qt_thread(), WINDOW_GRACE, move |mut obj| {
                if !process_is_live(own_pid) || !obj.windows.contains_key(&app_id) {
                    obj.as_mut().forget_registered_pid(&app_id, own_pid);
                }
            });
        }
        // The app runs on in a newer launch, started or not, whose card
        // this exit is not.
        if kept {
            return;
        }
        // Exited before any window: a launcher, unless no window comes.
        if !self.windows.contains_key(&launch.app_id) && self.task(&launch.app_id).is_none() {
            let app_id = launch.app_id.clone();
            self.as_mut()
                .rust_mut()
                .exited_launches
                .insert(app_id.clone(), launch);
            later(self.qt_thread(), EXITED_LAUNCH_GRACE, move |mut obj| {
                if obj
                    .exited_launches
                    .get(&app_id)
                    .is_some_and(|l| l.pid == pid)
                {
                    obj.as_mut().rust_mut().exited_launches.remove(&app_id);
                    // Closed from the switcher and opened again meanwhile.
                    if !obj.launch_of(&app_id) {
                        obj.finish_exit(&app_id);
                    }
                }
            });
            return;
        }
        self.finish_exit(&launch.app_id);
    }

    /// The process never started: what its launch held goes, and the app
    /// with it unless another launch or a window keeps it.
    pub(super) fn app_start_failed(mut self: Pin<&mut Self>, command: &QString) {
        let Some((launch, kept)) = self.as_mut().rust_mut().fail_launch(&command.to_string())
        else {
            return;
        };
        if launch.command.starts_with(app_ids::LAUNCHER) {
            self.as_mut().refresh_android_starting();
        }
        if !launch.sandbox_instance.is_empty() {
            self.as_mut().close_sandbox(&launch.sandbox_instance);
        }
        self.as_mut().app_launch_failed(
            &q(&launch.app_id),
            &q(&launch.name),
            &q("Failed to start"),
        );
        if !kept {
            self.finish_exit(&launch.app_id);
        }
    }

    fn finish_exit(mut self: Pin<&mut Self>, app_id: &str) {
        self.as_mut().rust_mut().background_launches.remove(app_id);
        self.as_mut().close_task_of(app_id);
        self.as_mut().unregister(app_id);
        let gone = q(app_id);
        crate::permissions::with(move |p| p.dismiss_for_app(&gone));
        self.app_exited(&q(app_id));
    }

    pub(crate) fn expect_window(mut self: Pin<&mut Self>, app_id: &QString) -> bool {
        let id = app_id.to_string();
        self.as_mut()
            .rust_mut()
            .expected_windows
            .insert(id.clone(), Instant::now() + EXPECT_WINDOW);
        if self.task(&id).is_none_or(|t| t.surface_id < 0) {
            return false;
        }
        // Android opened the window itself: a launch would put the app's
        // first screen over it.
        if is_android_app_id(&id) {
            return self.show_android_app(&id);
        }
        self.launch(&id);
        true
    }

    /// Claim the front before Android's first toplevel without asking the
    /// Shell to send a second launcher intent.
    pub(crate) fn show_android_app(mut self: Pin<&mut Self>, app_id: &str) -> bool {
        let Some(app) = self.resolve(app_id) else {
            return false;
        };
        // Refused, Android gives up on the launch: it shows once the phone
        // is unlocked instead.
        if self.locked {
            self.as_mut().rust_mut().locked_handoff = Some(app_id.to_owned());
            return true;
        }
        let generation = self.as_mut().claim_foreground(app_id);
        let handoff = AndroidHandoff {
            deadline: Instant::now() + ANDROID_HANDOFF_GRACE,
            foreground_generation: generation,
        };
        self.as_mut()
            .rust_mut()
            .android_handoffs
            .insert(app_id.to_owned(), handoff);

        let surface = self
            .task(app_id)
            .map(|task| task.surface_id)
            .filter(|surface| {
                self.windows
                    .get(app_id)
                    .is_some_and(|windows| windows.contains(surface))
            })
            .unwrap_or(-1);
        if self.task(app_id).is_none() {
            self.as_mut()
                .add_task(app_id, &app.name, &app.icon, "native", surface);
        } else if surface < 0 {
            self.as_mut().update_task_window(app_id, -1);
        }
        self.as_mut().open(&app, surface >= 0);
        self.as_mut().show(&app, "native", surface);

        let id = app_id.to_owned();
        later(self.qt_thread(), ANDROID_HANDOFF_GRACE, move |mut obj| {
            if obj
                .android_handoffs
                .get(&id)
                .is_none_or(|current| current.foreground_generation != generation)
            {
                return;
            }
            obj.as_mut().rust_mut().android_handoffs.remove(&id);
            if !obj.windows.contains_key(&id) {
                let was_front = obj.app_window_open && obj.current_app_id == id;
                obj.as_mut().unregister(&id);
                if was_front {
                    obj.home_requested(false);
                }
            }
        });
        true
    }

    pub(super) fn close_app_windows(mut self: Pin<&mut Self>, app_id: &QString) -> i32 {
        let windows = self
            .windows
            .get(&app_id.to_string())
            .cloned()
            .unwrap_or_default();
        for surface in &windows {
            self.as_mut().close_window_requested(*surface);
        }
        i32::try_from(windows.len()).unwrap_or(i32::MAX)
    }

    fn file_window(mut self: Pin<&mut Self>, app_id: &str, surface_id: i32) {
        let mut rust = self.as_mut().rust_mut();
        for windows in rust.windows.values_mut() {
            windows.retain(|s| *s != surface_id);
        }
        rust.windows
            .entry(app_id.to_owned())
            .or_default()
            .push(surface_id);
        // Its window came, by whichever path: the launch is over.
        rust.launching.remove(app_id);
    }

    /// Files the window under its launch and shows it only while that launch
    /// still owns foreground.
    fn show_launch(mut self: Pin<&mut Self>, launch: &Launch, surface_id: i32) -> bool {
        self.as_mut().rust_mut().launching.remove(&launch.app_id);
        let kind = if launch.kind.is_empty() {
            "native".to_owned()
        } else {
            launch.kind.clone()
        };
        if self.task(&launch.app_id).is_some() {
            self.as_mut().update_task_window(&launch.app_id, surface_id);
        } else {
            self.as_mut().add_task(
                &launch.app_id,
                &launch.name,
                &launch.icon,
                &kind,
                surface_id,
            );
        }
        self.as_mut().file_window(&launch.app_id, surface_id);
        if self
            .as_mut()
            .rust_mut()
            .background_launches
            .remove(&launch.app_id)
        {
            return false;
        }
        let handoff_active = self
            .android_handoffs
            .get(&launch.app_id)
            .is_some_and(|handoff| handoff.active(Instant::now(), &self.foreground_launches));
        if !handoff_active
            && !self
                .foreground_launches
                .owns_foreground(launch.foreground_generation)
            && !self.waits_in_front(&launch.app_id)
        {
            return false;
        }
        self.show_requested(
            &q(&launch.app_id),
            &q(&launch.name),
            &q(&launch.icon),
            &q(&kind),
            surface_id,
        );
        true
    }

    /// The app's window is open in front, waiting for this window: its
    /// splash, or its error after a slow start (Android's window 1 s after
    /// "didn't respond" was mapped with no view, and never showed).
    fn waits_in_front(&self, app_id: &str) -> bool {
        !app_id.is_empty() && self.app_window_open && !self.locked && self.current_app_id == app_id
    }

    /// Android's own rule for an activity in front: in answer to the
    /// user's input on the app in front.
    /// An Android window that replaces the Android app in front was opened
    /// by it (a picker, a settings panel, another app): as in Android's task
    /// stack, it returns there when it closes.
    fn note_android_caller(mut self: Pin<&mut Self>, app_id: &str) {
        let front = self.current_app_id.clone();
        if self.app_window_open
            && front != app_id
            && front.starts_with(app_ids::ANDROID)
            && app_id.starts_with(app_ids::ANDROID)
        {
            self.as_mut()
                .rust_mut()
                .callers
                .insert(app_id.to_owned(), front);
        }
    }

    fn take_front(
        mut self: Pin<&mut Self>,
        app_id: &str,
        name: &str,
        icon: &str,
        surface_id: i32,
    ) -> bool {
        self.as_mut().note_android_caller(app_id);
        let handoff_active = self
            .android_handoffs
            .get(app_id)
            .is_some_and(|handoff| handoff.active(Instant::now(), &self.foreground_launches));
        if !handoff_active {
            self.as_mut().claim_foreground(app_id);
        }
        self.as_mut()
            .open_app_requested(&q(app_id), &q(name), &q(icon), false);
        self.show_requested(&q(app_id), &q(name), &q(icon), &q("native"), surface_id);
        true
    }

    #[allow(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "the compositor's view of the window"
    )]
    pub(super) fn window_mapped(
        mut self: Pin<&mut Self>,
        pid: i64,
        client_pid: i64,
        xdg_app_id: &QString,
        title: &QString,
        sandbox_app_id: &QString,
        surface_id: i32,
        recent_input: bool,
    ) -> bool {
        self.as_mut().refill_after_map();
        let (sandboxed, title) = (sandbox_app_id.to_string(), title.to_string());
        let xdg = if sandboxed.is_empty() {
            let id = xdg_app_id.to_string();
            if apps::get(&id).is_none() {
                crate::desktop::by_wm_class(&id).unwrap_or(id)
            } else {
                id
            }
        } else {
            sandboxed.clone()
        };
        self.as_mut()
            .rust_mut()
            .window_clients
            .insert(surface_id, client_pid);
        // In answer to the user's touch on the app in front, from the same client.
        let front_surface = if self.app_window_open {
            self.task(&self.current_app_id).map_or(-1, |t| t.surface_id)
        } else {
            -1
        };
        let mut front_input = recent_input
            && front_surface >= 0
            && self.window_clients.get(&front_surface) == Some(&client_pid);
        if let Some(deadline) = self.expected_windows.get(&xdg).copied() {
            front_input |= Instant::now() < deadline;
            if Instant::now() >= deadline {
                self.as_mut().rust_mut().expected_windows.remove(&xdg);
            }
        }
        front_input |= self
            .android_handoffs
            .get(&xdg)
            .is_some_and(|handoff| handoff.active(Instant::now(), &self.foreground_launches));
        front_input |= self.waits_in_front(&xdg);
        if pid > 0 {
            if let Some(launch) = self.active_by_pid.get(&pid).cloned() {
                if self.background_launches.contains(&launch.app_id) || launch.kind == "native" {
                    self.as_mut().register_pid(pid, &launch.app_id);
                }
                return self.show_launch(&launch, surface_id);
            }
            let parent = self
                .active_by_pid
                .iter()
                .find(|(p, l)| {
                    **p > 0
                        && ((!sandboxed.is_empty() && l.app_id == sandboxed)
                            || descends_from(pid, **p))
                })
                .map(|(_, l)| l.clone());
            if let Some(launch) = parent {
                self.as_mut().register_pid(pid, &launch.app_id);
                return self.show_launch(&launch, surface_id);
            }
        }
        // Launched by another process (`deckard-launch app launch`), not the app.
        if !xdg.is_empty() {
            let mut launch = self.as_mut().rust_mut().exited_launches.remove(&xdg);
            let pending: Vec<String> = self
                .pending_by_command
                .iter()
                .filter(|(_, l)| l.app_id == xdg)
                .map(|(c, _)| c.clone())
                .collect();
            for command in pending {
                launch = self.as_mut().rust_mut().pending_by_command.remove(&command);
            }
            let active: Vec<i64> = self
                .active_by_pid
                .iter()
                .filter(|(_, l)| l.app_id == xdg)
                .map(|(p, _)| *p)
                .collect();
            for p in active {
                let mut rust = self.as_mut().rust_mut();
                launch = rust.active_by_pid.remove(&p);
                rust.pid_to_app.remove(&p);
                if rust.app_to_pid.get(&xdg) == Some(&p) {
                    rust.app_to_pid.remove(&xdg);
                }
            }
            if let Some(launch) = launch {
                return self.show_launch(&launch, surface_id);
            }
            if let Some(task) = self.task(&xdg).cloned() {
                self.as_mut().update_task_window(&xdg, surface_id);
                self.as_mut().file_window(&xdg, surface_id);
                return front_input && self.take_front(&xdg, &task.title, &task.icon, surface_id);
            }
        }
        let app_id = if !xdg.is_empty() {
            xdg.clone()
        } else if !title.is_empty() {
            let slug: String = title
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            format!(
                "native-app-{}",
                slug.split('-')
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("-")
            )
        } else {
            format!("native-surface-{surface_id}")
        };
        let name = if !title.is_empty() {
            title
        } else if !xdg.is_empty() {
            xdg.clone()
        } else {
            app_id.clone()
        };
        let icon = apps::get(&xdg)
            .map(|a| a.icon)
            .filter(|i| !i.is_empty())
            .unwrap_or_else(|| {
                if xdg.is_empty() {
                    "application-x-executable".to_owned()
                } else {
                    xdg.clone()
                }
            });
        if self.task(&app_id).is_some() {
            self.as_mut().update_task_window(&app_id, surface_id);
        } else {
            self.as_mut()
                .add_task(&app_id, &name, &icon, "native", surface_id);
        }
        self.as_mut().file_window(&app_id, surface_id);
        // Nobody launched it: a card. Waydroid re-creates a task's window
        // as Android redraws it, which must not take the front.
        front_input && self.take_front(&app_id, &name, &icon, surface_id)
    }

    pub(super) fn is_foreign_window(&self, surface_id: i32) -> bool {
        self.tasks
            .iter()
            .find(|t| t.surface_id == surface_id)
            .is_some_and(|t| self.termination_pid(&t.app_id) <= 0)
    }

    /// The card shows the newest window left; with none, an app with no
    /// process of its own is gone after a grace, as Waydroid re-creates a
    /// task's window as Android redraws it.
    pub(super) fn window_destroyed(mut self: Pin<&mut Self>, surface_id: i32) {
        self.as_mut().rust_mut().window_clients.remove(&surface_id);
        let Some(app_id) = self
            .windows
            .iter()
            .find(|(_, w)| w.contains(&surface_id))
            .map(|(a, _)| a.clone())
        else {
            return;
        };
        let left: Vec<i32> = self
            .windows
            .get(&app_id)
            .map_or_default(|w| w.iter().copied().filter(|s| *s != surface_id).collect());
        let task_surface = self.task(&app_id).map(|t| t.surface_id);
        if let Some(&newest) = left.last() {
            self.as_mut()
                .rust_mut()
                .windows
                .insert(app_id.clone(), left);
            if task_surface == Some(surface_id) {
                self.as_mut().update_task_window(&app_id, newest);
            }
            return;
        }
        self.as_mut().rust_mut().windows.remove(&app_id);
        if task_surface.is_none_or(|s| s == surface_id) {
            // Back on an Android app's first screen finishes its task, and
            // Android takes its window: the app closed, even within a launch's
            // handoff, which otherwise waits for Android to re-create it.
            let backed_out = self
                .backed_out
                .get(&app_id)
                .is_some_and(|at| at.elapsed() < BACK_CLOSES);
            let grace = self
                .android_handoffs
                .get(&app_id)
                .filter(|handoff| {
                    !backed_out && handoff.active(Instant::now(), &self.foreground_launches)
                })
                .map_or(WINDOW_GRACE, |handoff| {
                    handoff.deadline.saturating_duration_since(Instant::now())
                });
            later(self.qt_thread(), grace, move |mut obj| {
                if !backed_out
                    && obj.android_handoffs.get(&app_id).is_some_and(|handoff| {
                        handoff.active(Instant::now(), &obj.foreground_launches)
                    })
                {
                    return;
                }
                // A live process may still show another window; a dead one,
                // or a zombie its frozen parent cannot reap, will not.
                let pid = obj.termination_pid(&app_id);
                if obj.windows.contains_key(&app_id)
                    || obj
                        .task(&app_id)
                        .is_some_and(|t| t.surface_id != surface_id)
                    || (pid > 0 && process_is_live(pid))
                {
                    return;
                }
                obj.as_mut().close_task_of(&app_id);
                obj.unregister(&app_id);
            });
        }
    }

    /// Activated with its launch's token, a window is that launch's;
    /// any other honoured activation brings its task forward.
    pub(super) fn window_activated(mut self: Pin<&mut Self>, surface_id: i32, launch_pid: i64) {
        let task = self
            .tasks
            .iter()
            .find(|t| t.surface_id == surface_id)
            .cloned();
        if let Some(launch) = self.active_by_pid.get(&launch_pid).cloned() {
            if task.as_ref().is_some_and(|t| t.app_id == launch.app_id) {
                return;
            }
            if let Some(task) = task {
                self.as_mut().close_task_of(&task.app_id);
            }
            self.show_launch(&launch, surface_id);
            return;
        }
        let Some(task) = task else { return };
        self.as_mut().note_android_caller(&task.app_id);
        self.as_mut()
            .open_app_requested(&q(&task.app_id), &q(&task.title), &q(&task.icon), false);
        self.show_requested(
            &q(&task.app_id),
            &q(&task.title),
            &q(&task.icon),
            &q(&task.kind),
            surface_id,
        );
    }

    /// Only an app the shell runs may put a window over others.
    pub(super) fn dialog_mapped(
        mut self: Pin<&mut Self>,
        pid: i64,
        sandbox_app_id: &QString,
        surface_id: i32,
    ) {
        let mut app_id = sandbox_app_id.to_string();
        if app_id.is_empty() {
            app_id = self.app_for_pid(pid);
        }
        if app_id.is_empty() {
            app_id = self
                .pid_to_app
                .iter()
                .find(|(p, _)| descends_from(pid, **p))
                .map_or_default(|(_, a)| a.clone());
        }
        if app_id.is_empty() {
            log::warn(
                "tasks",
                format_args!("dialog {surface_id} from pid {pid} of no app: not shown"),
            );
            return;
        }
        self.as_mut()
            .dialog_surface_created(&q(&app_id), surface_id);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use super::{
        android_launcher_runs, discard_app_windows, electron_base, flatpak_exec, has_launch,
        is_android_app_id, is_foreground_flatpak_run, AndroidHandoff, ForegroundLaunches, Launch,
        TasksRust,
    };

    const NOTES: &str = "/usr/bin/marathon-notes";

    fn notes() -> Launch {
        Launch {
            app_id: "notes".to_owned(),
            command: NOTES.to_owned(),
            ..Launch::default()
        }
    }

    /// Notes runs as pid 42 and is opened again before 42 has exited.
    fn relaunching() -> TasksRust {
        let mut tasks = TasksRust::default();
        tasks
            .active_by_pid
            .insert(42, Launch { pid: 42, ..notes() });
        tasks.pending_by_command.insert(NOTES.to_owned(), notes());
        tasks.launching.insert("notes".to_owned());
        tasks
    }

    /// The exited pid, and whether its app stays.
    fn end(tasks: &mut TasksRust, pid: i64) -> Option<(i64, bool)> {
        tasks
            .end_launch(pid)
            .map(|(launch, kept)| (launch.pid, kept))
    }

    /// The failed launch's app, and whether it stays.
    fn fail(tasks: &mut TasksRust) -> Option<(String, bool)> {
        tasks
            .fail_launch(NOTES)
            .map(|(launch, kept)| (launch.app_id, kept))
    }

    #[test]
    fn an_old_exit_leaves_a_pending_relaunch_its_app() {
        let mut tasks = relaunching();
        assert_eq!(end(&mut tasks, 42), Some((42, true)));
        assert!(tasks.pending_by_command.contains_key(NOTES));
        assert_eq!(end(&mut tasks, 42), None);
    }

    #[test]
    fn a_failed_relaunch_lets_the_app_go() {
        let mut tasks = relaunching();
        assert_eq!(end(&mut tasks, 42), Some((42, true)));
        assert_eq!(fail(&mut tasks), Some(("notes".to_owned(), false)));
        assert!(tasks.pending_by_command.is_empty());
        assert!(!tasks.launching.contains("notes"));
        assert_eq!(fail(&mut tasks), None);
    }

    #[test]
    fn a_failed_relaunch_leaves_the_running_process_its_app() {
        let mut tasks = relaunching();
        assert_eq!(fail(&mut tasks), Some(("notes".to_owned(), true)));
        assert_eq!(end(&mut tasks, 42), Some((42, false)));
    }

    #[test]
    fn a_window_keeps_an_app_whose_relaunch_failed() {
        let mut tasks = relaunching();
        end(&mut tasks, 42);
        tasks.windows.insert("notes".to_owned(), vec![7]);
        assert_eq!(fail(&mut tasks), Some(("notes".to_owned(), true)));
    }

    #[test]
    fn a_pending_replacement_owns_the_app() {
        let launch = |app: &str| Launch {
            app_id: app.to_owned(),
            ..Launch::default()
        };
        let pending: HashMap<String, Launch> =
            HashMap::from([("/usr/bin/notes".to_owned(), launch("notes"))]);
        let active: HashMap<i64, Launch> = HashMap::from([(42, launch("clock"))]);
        let all = || pending.values().chain(active.values());
        assert!(has_launch(all(), "notes"));
        assert!(has_launch(all(), "clock"));
        assert!(!has_launch(all(), "mail"));
    }

    #[test]
    fn android_starts_while_its_launcher_runs() {
        let launcher = "/usr/libexec/deckard-launch app launch org.fdroid.fdroid".to_owned();
        let native = "/usr/bin/marathon-calculator".to_owned();
        assert!(android_launcher_runs([&native, &launcher].into_iter()));
        assert!(!android_launcher_runs([&native].into_iter()));
        assert!(!android_launcher_runs(std::iter::empty()));
    }

    #[test]
    fn a_flatpak_runs_without_the_accessibility_bus() {
        let exec =
            "flatpak run --branch=stable --arch=aarch64 --command=Telegram org.telegram.desktop";
        let themed = flatpak_exec(exec, true, false);
        assert!(themed.starts_with(
            "flatpak run --no-a11y-bus --unset-env=GBM_BACKENDS_PATH --branch=stable"
        ));
        let unthemed = flatpak_exec(exec, false, false);
        assert!(unthemed
            .starts_with("flatpak run --no-a11y-bus --unset-env=GBM_BACKENDS_PATH --nofilesystem"));
        assert!(unthemed.ends_with("--command=Telegram org.telegram.desktop"));
        assert!(is_foreground_flatpak_run(&themed) && is_foreground_flatpak_run(&unthemed));
    }

    #[test]
    fn an_electron_flatpak_is_told_a_desktop_chromium_keeps_keys_on() {
        let signal = "[Application]\nname=org.signal.Signal\nruntime=org.freedesktop.Platform/aarch64/26.08\nbase=app/org.electronjs.Electron2.BaseApp/aarch64/26.08\ncommand=signal-desktop\n";
        let shortwave = "[Application]\nname=de.haeckerfelix.Shortwave\nruntime=org.gnome.Platform/aarch64/51\n";
        assert!(electron_base(signal) && !electron_base(shortwave));
        let exec = "flatpak run --command=signal-desktop org.signal.Signal";
        let run = flatpak_exec(exec, true, true);
        assert!(run.starts_with(
            "flatpak run --no-a11y-bus --unset-env=GBM_BACKENDS_PATH \
             --env=XDG_CURRENT_DESKTOP=marathon:GNOME \
             --env=SIGNAL_PASSWORD_STORE=gnome-libsecret --command"
        ));
        assert!(is_foreground_flatpak_run(&run));
    }

    #[test]
    fn stopped_android_session_discards_only_its_old_surfaces() {
        let mut windows = HashMap::from([
            ("deckard.example.feeder".to_owned(), vec![3, 4]),
            ("org.example.Native".to_owned(), vec![5]),
        ]);
        let mut clients = HashMap::from([(3, 10), (4, 10), (5, 20)]);

        discard_app_windows(&mut windows, &mut clients, "deckard.example.feeder");

        assert!(!windows.contains_key("deckard.example.feeder"));
        assert_eq!(windows["org.example.Native"], vec![5]);
        assert_eq!(clients, HashMap::from([(5, 20)]));
    }

    #[test]
    fn external_window_handoff_accepts_only_android_ids() {
        assert!(is_android_app_id("deckard.com.nononsenseapps.feeder"));
        assert!(!is_android_app_id("waydroid.com.nononsenseapps.feeder"));
        assert!(!is_android_app_id("de.haeckerfelix.Shortwave"));
        assert!(!is_android_app_id("deckard."));
        assert!(!is_android_app_id("deckard.invalid"));
    }

    #[test]
    fn android_handoff_survives_remap_but_not_a_new_foreground_claim() {
        let now = Instant::now();
        let mut launches = ForegroundLaunches::default();
        let generation = launches.begin();
        let handoff = AndroidHandoff {
            deadline: now + Duration::from_secs(45),
            foreground_generation: generation,
        };
        assert!(handoff.active(now + Duration::from_secs(20), &launches));
        assert!(!handoff.active(now + Duration::from_secs(45), &launches));
        launches.begin();
        assert!(!handoff.active(now + Duration::from_secs(21), &launches));
    }

    #[test]
    fn only_latest_launch_generation_owns_foreground() {
        let mut launches = ForegroundLaunches::default();
        assert!(!launches.owns_foreground(0));

        let stale = launches.begin();
        assert!(launches.owns_foreground(stale));

        let latest = launches.begin();
        assert!(!launches.owns_foreground(stale));
        assert!(launches.owns_foreground(latest));
    }

    #[test]
    fn identifies_flatpak_supervisors() {
        assert!(is_foreground_flatpak_run("flatpak run org.example.App"));
        assert!(is_foreground_flatpak_run(
            "/usr/bin/flatpak run org.example.App"
        ));
        assert!(is_foreground_flatpak_run(
            "env FOO=bar flatpak run org.example.App"
        ));
        assert!(!is_foreground_flatpak_run(
            "flatpak run --background org.example.App"
        ));
        assert!(!is_foreground_flatpak_run("flatpak update org.example.App"));
        assert!(!is_foreground_flatpak_run(
            "/usr/libexec/deckard-launch app launch org.example.App"
        ));
    }

    #[test]
    #[allow(clippy::unwrap_used, reason = "tests")]
    fn a_background_start_whose_runner_is_gone_is_not_waited_for() {
        let mut tasks = TasksRust::default();
        tasks.background_launches.insert("notes".to_owned());
        assert!(!tasks.background_start_live("notes"), "nothing runs");

        let mut gone = std::process::Command::new("true").spawn().unwrap();
        let pid = i64::from(gone.id());
        gone.wait().unwrap();
        tasks.app_to_pid.insert("notes".to_owned(), pid);
        assert!(!tasks.background_start_live("notes"), "its runner exited");

        tasks
            .app_to_pid
            .insert("notes".to_owned(), i64::from(std::process::id()));
        assert!(tasks.background_start_live("notes"), "its runner lives");

        tasks.app_to_pid.clear();
        tasks
            .active_by_pid
            .insert(42, Launch { pid: 42, ..notes() });
        assert!(
            tasks.background_start_live("notes"),
            "its launch is in flight"
        );

        tasks.background_launches.clear();
        assert!(
            !tasks.background_start_live("notes"),
            "not a background start"
        );
    }
}
