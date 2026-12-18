//! How a marathon-app-runner starts: its environment and the bubblewrap
//! sandbox around it, for an app or for a warm spare that becomes one.
//!
//! The sandbox sees `/usr`, `/etc` and the system apps read-only, the
//! app's own data, cache and config read-write, a runtime dir with only its
//! bus proxy's sockets (see [`crate::bus_proxy`]), PipeWire, PulseAudio,
//! dconf and the app's own Wayland security-context socket, only the GPU's
//! render node, and a tmpfs home.
//! The network goes only to apps with "network", the media folders only to
//! apps with "storage". The runner then confines itself to writing where it
//! was given something writable (`MARATHON_SANDBOX_WRITABLE`).

use std::collections::HashMap;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use cxx_qt_lib::{QMap, QMapPair_QString_QVariant, QString, QStringList, QVariant};

use crate::bus_proxy;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    #[namespace = "marathon::sandbox"]
    extern "Rust" {
        /// The media folders an app with "storage" sees.
        fn shared_folders() -> QStringList;
    }
}

/// One runner to start. A spare has no app id yet.
#[derive(Clone, Debug, Default)]
pub(crate) struct Runner {
    pub app_id: String,
    pub permissions: Vec<String>,
    /// A spare that will become an app with "storage".
    pub storage_spare: bool,
    pub wayland_socket: String,
    /// Where its bus proxy listens, or will once a spare is adopted.
    pub bus_dir: String,
    pub render_node: String,
    pub thumbnails: String,
    pub dpi: f64,
    pub user_scale: f64,
    pub screen_width: i32,
    pub screen_height: i32,
    pub app_width: i32,
    pub app_height: i32,
}

struct App {
    id: String,
    permissions: Vec<String>,
}

impl App {
    fn has(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p == permission)
    }
}

fn app(runner: &Runner) -> Option<App> {
    (!runner.app_id.is_empty()).then(|| App {
        id: runner.app_id.clone(),
        permissions: runner.permissions.clone(),
    })
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

// An empty value would vanish in the command-line round trip and shift
// every later argument, so empty counts as unset.
fn var_or(name: &str, fallback: &str) -> String {
    var(name).unwrap_or_else(|| fallback.to_owned())
}

use marathon_rt::dirs::home;

use marathon_apps::paths::{system_apps, user_installs};

/// The user installed it; it is not one of Marathon's own apps.
pub(crate) fn is_user_installed(app_id: &str) -> bool {
    !marathon_apps::paths::system_app(app_id)
        .join("manifest.json")
        .exists()
        && marathon_apps::paths::receipt(app_id).exists()
}

/// How apps start: inside bubblewrap at this absolute path, or unconfined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Policy {
    Bubblewrap(String),
    Unconfined,
}

impl Policy {
    /// Only `MARATHON_DISABLE_SANDBOX=1` runs apps unconfined. Otherwise
    /// bubblewrap must be found, or no app starts.
    pub(crate) fn current() -> Result<Self, String> {
        Self::resolve(
            env::var_os("MARATHON_DISABLE_SANDBOX").as_deref(),
            env::var_os("PATH").as_deref(),
        )
    }

    fn resolve(disable: Option<&OsStr>, path: Option<&OsStr>) -> Result<Self, String> {
        if disable == Some(OsStr::new("1")) {
            return Ok(Self::Unconfined);
        }
        path.into_iter()
            .flat_map(env::split_paths)
            .filter(|dir| dir.is_absolute())
            .find_map(|dir| executable(&dir.join("bwrap")))
            .map(Self::Bubblewrap)
            .ok_or_else(|| "no bubblewrap on PATH: the sandbox is required".to_owned())
    }

    pub(crate) fn sandboxed(&self) -> bool {
        matches!(self, Self::Bubblewrap(_))
    }
}

/// `path` resolved, when it is an executable file.
fn executable(path: &Path) -> Option<String> {
    let path = fs::canonicalize(path).ok()?;
    let meta = fs::metadata(&path).ok()?;
    (meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .then(|| path.into_os_string().into_string().ok())
        .flatten()
}

#[derive(Default, Clone)]
struct Manifest {
    webkit: bool,
    environment: Vec<(String, String)>,
}

// Manifests don't change while the shell runs.
fn manifest(app_id: &str) -> Manifest {
    static CACHE: LazyLock<Mutex<HashMap<String, Manifest>>> = LazyLock::new(Mutex::default);
    let mut cache = CACHE.lock().unwrap_or_else(|_| std::process::abort());
    cache
        .entry(app_id.to_owned())
        .or_insert_with(|| {
            let json: serde_json::Value =
                fs::read(system_apps().join(app_id).join("manifest.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default();
            Manifest {
                webkit: json["webEngine"] == "webkit",
                environment: serde_json::from_value::<marathon_apps::apps::App>(json)
                    .unwrap_or_default()
                    .allowed_environment()
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .collect(),
            }
        })
        .clone()
}

/// The app embeds the WPE web engine, which sandboxes its web processes with
/// bubblewrap inside the runner's.
pub(crate) fn uses_webkit(runner: &Runner) -> bool {
    app(runner).is_some_and(|a| manifest(&a.id).webkit)
}

/// The app records through libcamera.
pub(crate) fn uses_camera(runner: &Runner) -> bool {
    app(runner).is_some_and(|a| a.has("camera"))
}

/// The card nodes of the device that owns `render`.
fn primary_nodes(render: &str) -> Vec<String> {
    let Some(name) = Path::new(render).file_name() else {
        return Vec::new();
    };
    let dir = Path::new("/sys/class/drm").join(name).join("device/drm");
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("card"))
        .map(|n| format!("/dev/dri/{n}"))
        .collect()
}

/// What libcamera opens: the media graph's nodes, and udmabuf or the system
/// dma-buf heap for the software ISP's output.
fn camera_nodes() -> Vec<String> {
    let Ok(entries) = fs::read_dir("/dev") else {
        return Vec::new();
    };
    let mut nodes: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            ["media", "video", "v4l-subdev"]
                .iter()
                .any(|p| n.starts_with(p))
                || n == "udmabuf"
        })
        .map(|n| format!("/dev/{n}"))
        .collect();
    if Path::new("/dev/dma_heap/system").exists() {
        nodes.push("/dev/dma_heap/system".to_owned());
    }
    nodes.sort();
    nodes
}

/// The keyboard has a trackpad (the Q25's "BBQX0 trackpad"), as
/// `TrackpadInput` finds it: an app's runner then knows its wheel scrolling
/// comes from it.
fn keyboard_trackpad() -> bool {
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        fs::read_dir("/sys/class/input").is_ok_and(|entries| {
            entries.flatten().any(|e| {
                fs::read_to_string(e.path().join("device/name"))
                    .is_ok_and(|name| name.to_lowercase().contains("trackpad"))
            })
        })
    })
}

fn variables(runner: &Runner) -> Vec<(&'static str, String)> {
    let mut vars = vec![
        ("QT_NO_XDG_DESKTOP_PORTAL", "1".to_owned()),
        ("MARATHON_SHELL_PID", std::process::id().to_string()),
        ("MARATHON_DPI", format!("{:.1}", runner.dpi)),
        ("MARATHON_APP_WIDTH", runner.app_width.to_string()),
        ("MARATHON_APP_HEIGHT", runner.app_height.to_string()),
        ("QT_QPA_PLATFORM", "wayland".to_owned()),
        (
            "WAYLAND_DISPLAY",
            var_or("MARATHON_WL_SOCKET_NAME", "marathon-wayland-0"),
        ),
        ("QT_IM_MODULE", "wayland".to_owned()),
        // The compositor holds a hidden window's frame callbacks until it is
        // shown; Qt's 100 ms timeout would unexpose it and redraw it then.
        ("QT_WAYLAND_FRAME_CALLBACK_TIMEOUT", "0".to_owned()),
        ("QT_QPA_GENERIC_PLUGINS", "marathontouch".to_owned()),
        (
            "QSG_ANTIALIASING_METHOD",
            var_or("QSG_ANTIALIASING_METHOD", "vertex"),
        ),
        (
            "MARATHON_LAYER_SAMPLES",
            var_or("MARATHON_LAYER_SAMPLES", "0"),
        ),
        ("MARATHON_GPU_HDR", var_or("MARATHON_GPU_HDR", "0")),
        ("LANG", var_or("LANG", "en_US.UTF-8")),
    ];
    if let Some(language) = var("LANGUAGE") {
        vars.push(("LANGUAGE", language));
    }
    if runner.screen_width > 0 {
        vars.push(("MARATHON_SCREEN_WIDTH", runner.screen_width.to_string()));
        vars.push(("MARATHON_SCREEN_HEIGHT", runner.screen_height.to_string()));
    }
    for flag in ["MARATHON_STARTUP_TIMING", "QSG_RENDER_TIMING"] {
        if var(flag).is_some_and(|v| v.parse::<i32>().is_ok_and(|n| n != 0)) {
            vars.push((flag, "1".to_owned()));
        }
    }
    if let Some(driver) = var("MARATHON_APP_MESA_DRIVER") {
        vars.push(("MESA_LOADER_DRIVER_OVERRIDE", driver));
    }
    if keyboard_trackpad() {
        vars.push(("MARATHON_TRACKPAD", "1".to_owned()));
    }
    let Some(app) = app(runner) else { return vars };
    // A spare learns the scale when it is adopted.
    vars.push(("MARATHON_USER_SCALE", format!("{:.3}", runner.user_scale)));
    for (permission, name) in [
        ("network", "MARATHON_PERM_NETWORK"),
        ("storage", "MARATHON_PERM_STORAGE"),
        ("secret-service", "MARATHON_PERM_SECRET_SERVICE"),
    ] {
        if app.has(permission) {
            vars.push((name, "1".to_owned()));
        }
    }
    if app.has("camera") {
        // FFmpeg's camera is plain V4L2; libcamera's comes through GStreamer.
        vars.push(("QT_MEDIA_BACKEND", "gstreamer".to_owned()));
    }
    vars
}

pub(crate) fn environment(runner: &Runner, policy: &Policy) -> QMap<QMapPair_QString_QVariant> {
    let mut map = QMap::<QMapPair_QString_QVariant>::default();
    let sandboxed = policy.sandboxed();
    for (name, value) in variables(runner)
        .into_iter()
        .chain(sandboxed.then(|| ("MARATHON_SANDBOXED", "1".to_owned())))
    {
        map.insert(QString::from(name), QVariant::from(&QString::from(&value)));
    }
    for (name, value) in app_environment(runner) {
        map.insert(QString::from(&name), QVariant::from(&QString::from(&value)));
    }
    map
}

/// The manifest's `environment`, the allowed names only.
fn app_environment(runner: &Runner) -> Vec<(String, String)> {
    app(runner).map_or_default(|a| manifest(&a.id).environment)
}

fn shared_folders() -> QStringList {
    media_folders()
        .iter()
        .map(|p| QString::from(p.to_string_lossy().as_ref()))
        .collect()
}

/// A sandbox's xdg-open: the shell's Navigation1.OpenUri.
const XDG_OPEN: &str = "/usr/libexec/marathon-xdg-open";

/// The media folders an app with "storage" sees, at the same paths.
pub(crate) fn shared_paths() -> Vec<PathBuf> {
    media_folders()
}

/// Where memory cards and USB drives mount (automount.rs).
fn removable_media() -> PathBuf {
    PathBuf::from(format!("/run/media/{}", var_or("USER", "user")))
}

/// Everything an app with "storage" may hand to another app: the media
/// folders and removable media.
pub(crate) fn storage_paths() -> Vec<PathBuf> {
    let mut paths = media_folders();
    paths.push(removable_media());
    paths
}

/// `path` resolved, when it is a regular file under one of `roots` (links
/// followed): what an app may ask the shell to open (Navigation1.OpenFile).
pub(crate) fn storage_file(path: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let path = fs::canonicalize(path).ok()?;
    let inside = roots
        .iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .any(|root| path.starts_with(root));
    (inside && path.is_file()).then_some(path)
}

fn media_folders() -> Vec<PathBuf> {
    let home = home();
    let user = [
        (dirs::picture_dir(), "Pictures"),
        (dirs::audio_dir(), "Music"),
        (dirs::video_dir(), "Videos"),
        (dirs::document_dir(), "Documents"),
        (dirs::download_dir(), "Downloads"),
    ];
    user.into_iter()
        .map(|(dir, fallback)| dir.unwrap_or_else(|| home.join(fallback)))
        .filter(|d| *d != home)
        .chain([home.join("DCIM")])
        .collect()
}

/// The session bus as an app sees it: its proxy's socket.
pub(crate) fn session_bus_address() -> String {
    format!(
        "unix:path={}/{}/{}",
        var_or("XDG_RUNTIME_DIR", "/run/user/1000"),
        bus_proxy::SANDBOX_DIR,
        bus_proxy::SESSION_SOCKET
    )
}

/// The program and its arguments.
pub(crate) fn argv(runner: &Runner, runner_path: &str, policy: &Policy) -> Vec<String> {
    let app = app(runner);
    let tail = match &app {
        Some(app) => vec![
            runner_path.to_owned(),
            "--app-id".to_owned(),
            app.id.clone(),
        ],
        None => vec![runner_path.to_owned(), "--pool".to_owned()],
    };
    match policy {
        Policy::Bubblewrap(bwrap) => {
            [vec![bwrap.clone()], sandbox(runner, app.as_ref()), tail].concat()
        }
        Policy::Unconfined => tail,
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "the ordered bubblewrap argument list is easier to audit as one policy definition"
)]
fn sandbox(runner: &Runner, app: Option<&App>) -> Vec<String> {
    let home = home();
    let runtime = var_or("XDG_RUNTIME_DIR", "/run/user/1000");
    let (data_home, cache_home, config_home) = (
        marathon_rt::dirs::data(),
        marathon_rt::dirs::cache(),
        marathon_rt::dirs::config(),
    );
    let own = |base: &Path| {
        app.map_or_else(
            || base.join("marathon-apps"),
            |a| base.join("marathon-apps").join(&a.id),
        )
    };
    let (data, cache, config) = (own(&data_home), own(&cache_home), own(&config_home));
    // Spares only ever become Marathon's own apps, so they share one cache.
    let cache_env = if app.is_some() {
        cache.clone()
    } else {
        cache.join(".spare")
    };
    if let Some(a) = app {
        let homes = [data_home.as_path(), cache_home.as_path()];
        if let Err(e) = marathon_apps::paths::adopt_legacy_dirs(&a.id, &homes) {
            crate::log::warn(
                "sandbox",
                format_args!("{}'s old data stays put: {e}", a.id),
            );
        }
    }
    for dir in [&data, &cache_env, &config] {
        fs::create_dir_all(dir).ok();
    }
    let render = runner.render_node.clone();
    let mut args = Args::default();
    args.flags(&["--die-with-parent", "--new-session"]);
    // The shell's own driver pin sends Mesa to software rendering on a render node.
    args.flags(&[
        "--unsetenv",
        "MESA_LOADER_DRIVER_OVERRIDE",
        "--unsetenv",
        "ETNA_MESA_DEBUG",
    ]);
    // WebKit's own bubblewrap sandbox nests inside these.
    args.flags(&[
        "--unshare-pid",
        "--unshare-uts",
        "--unshare-ipc",
        "--unshare-cgroup-try",
        "--unshare-user-try",
    ]);
    if app.is_some_and(|a| !a.has("network")) {
        args.flags(&["--unshare-net"]);
    }
    for dir in ["/usr", "/etc"] {
        args.bind("--ro-bind", dir);
    }
    for dir in ["/lib", "/lib64", "/bin", "/sbin", "/var/empty"] {
        args.bind("--ro-bind-try", dir);
    }
    args.flags(&["--proc", "/proc", "--dev", "/dev"]);
    // The render node only: card nodes belong to the shell, which is DRM master.
    args.bind("--dev-bind-try", &render);
    // WebKit finds its GPU by the device's card node; nodev, so it cannot be opened.
    if uses_webkit(runner) {
        for card in primary_nodes(&render) {
            args.bind("--ro-bind-try", &card);
        }
    }
    if uses_camera(runner) {
        for node in camera_nodes() {
            args.bind("--dev-bind-try", &node);
        }
        // libudev's view of those nodes.
        args.bind("--ro-bind-try", "/run/udev");
        // Qt lists GStreamer's hidden V4L2 devices too, which offers a
        // media-controller capture node as a second, unusable camera.
        let v4l2 = "/usr/lib/gstreamer-1.0/libgstvideo4linux2.so";
        if Path::new(v4l2).exists() {
            args.flags(&["--ro-bind", "/dev/null", v4l2]);
        }
    }
    // Mesa finds its driver through these sysfs links; resolv.conf links into
    // systemd-resolved's state.
    for dir in [
        "/sys",
        "/sys/dev/char",
        "/sys/class/drm",
        "/sys/devices",
        "/run/systemd/resolve",
    ] {
        args.bind("--ro-bind-try", dir);
    }
    for dir in ["/tmp", "/dev/shm"] {
        args.flags(&["--tmpfs", dir]);
    }
    // A terminal keeps its home between launches, in its own data.
    if app.is_some_and(|a| a.has("terminal")) {
        let kept = data.join("home");
        fs::create_dir_all(&kept).ok();
        args.flags(&["--bind", &kept.to_string_lossy(), &home.to_string_lossy()]);
    } else {
        args.flags(&["--tmpfs", &home.to_string_lossy()]);
    }
    args.bind("--ro-bind", "/usr/share/marathon-apps");
    args.bind("--ro-bind-try", &config.to_string_lossy());
    args.bind("--bind", &data.to_string_lossy());
    args.bind("--bind", &cache.to_string_lossy());
    args.flags(&["--perms", "0700", "--tmpfs", &runtime]);
    for socket in ["pipewire-0", "pulse/native"] {
        args.bind("--ro-bind-try", &format!("{runtime}/{socket}"));
    }
    // The buses only through the proxy, at the paths clients look in.
    let proxy = format!("{runtime}/{}", bus_proxy::SANDBOX_DIR);
    let system_bus = "/run/dbus/system_bus_socket";
    if !runner.bus_dir.is_empty() {
        args.flags(&["--ro-bind", &runner.bus_dir, &proxy]);
        args.flags(&[
            "--symlink",
            &format!("{proxy}/{}", bus_proxy::SESSION_SOCKET),
            &format!("{runtime}/bus"),
            "--symlink",
            &format!("{proxy}/{}", bus_proxy::SYSTEM_SOCKET),
            system_bus,
        ]);
    }
    // WebKit's own bubblewrap binds the accessibility bus's directory for its
    // D-Bus proxy and gives up without it; an empty one lets it start without
    // handing the app the real bus.
    if uses_webkit(runner) {
        args.flags(&["--dir", &format!("{runtime}/at-spi")]);
    }
    if var("MARATHON_STARTUP_TIMING").is_some_and(|v| v.parse::<i32>().is_ok_and(|n| n != 0)) {
        let log = format!("{runtime}/marathon-startup.log");
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .ok();
        args.bind("--bind-try", &log);
    }
    // Nemo.Configuration reads dconf's database and change flag; writes go
    // over D-Bus. Both are shared only if they exist before the launch.
    let dconf = [config_home.join("dconf"), Path::new(&runtime).join("dconf")];
    for dir in &dconf {
        fs::create_dir_all(dir).ok();
    }
    args.bind("--ro-bind-try", &dconf[0].to_string_lossy());
    args.bind("--bind-try", &dconf[1].to_string_lossy());
    // Qt and GTK open links and files with xdg-open; the shell does it.
    args.flags(&["--ro-bind-try", XDG_OPEN, "/usr/bin/xdg-open"]);
    // The app's own security-context socket where WAYLAND_DISPLAY points.
    let socket = runner.wayland_socket.clone();
    let display = var_or("MARATHON_WL_SOCKET_NAME", "marathon-wayland-0");
    args.flags(&["--ro-bind", &socket, &format!("{runtime}/{display}")]);
    match app {
        Some(app) if is_user_installed(&app.id) => {
            args.bind(
                "--ro-bind",
                &user_installs().join(&app.id).to_string_lossy(),
            );
        }
        Some(app) if !app.has("system") => {}
        _ => {
            args.bind("--ro-bind-try", &user_installs().to_string_lossy());
            let store = format!("{runtime}/marathon-store-state");
            fs::create_dir_all(&store).ok();
            args.bind("--ro-bind-try", &store);
        }
    }
    // The home is the sandbox's own (a tmpfs, or a terminal's kept one).
    let mut writable = vec![home.clone(), data, cache, PathBuf::from(&runtime)];
    writable.extend(["/tmp", "/dev/shm"].map(PathBuf::from));
    if app.map_or(runner.storage_spare, |a| a.has("storage")) {
        for dir in media_folders() {
            if dir == home.join("DCIM") {
                args.bind("--bind-try", &dir.to_string_lossy());
            } else {
                fs::create_dir_all(&dir).ok();
                args.bind("--bind", &dir.to_string_lossy());
            }
            writable.push(dir);
        }
        let thumbnails = runner.thumbnails.clone();
        fs::create_dir_all(&thumbnails).ok();
        args.bind("--ro-bind", &thumbnails);
        // Memory cards and USB drives, as they mount (automount.rs).
        let media = removable_media();
        args.bind("--bind-try", &media.to_string_lossy());
        writable.push(media);
    }
    // A path with a colon cannot be listed; it stays read-only.
    writable.retain(|p| !p.to_string_lossy().contains(':'));
    let sandbox_vars = [
        ("HOME", home.to_string_lossy().into_owned()),
        ("XDG_DATA_HOME", data_home.to_string_lossy().into_owned()),
        ("XDG_CACHE_HOME", cache_env.to_string_lossy().into_owned()),
        (
            "QML_DISK_CACHE_PATH",
            cache_env.join("qmlcache").to_string_lossy().into_owned(),
        ),
        (
            "XDG_CONFIG_HOME",
            config_home.to_string_lossy().into_owned(),
        ),
        ("MARATHON_SANDBOXED", "1".to_owned()),
        (
            "DBUS_SESSION_BUS_ADDRESS",
            if app.is_some() {
                session_bus_address()
            } else {
                format!("unix:path={proxy}/{}", bus_proxy::SPARE_SOCKET)
            },
        ),
        ("DBUS_SYSTEM_BUS_ADDRESS", format!("unix:path={system_bus}")),
        (
            "MARATHON_SANDBOX_WRITABLE",
            env::join_paths(writable)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ),
    ];
    for (name, value) in variables(runner).into_iter().chain(sandbox_vars) {
        args.flags(&["--setenv", name, &value]);
    }
    // Qt's accessibility bridge asks the session bus where the
    // accessibility bus is, which in a spare would make Qt's connection the
    // spare proxy's for good. Named here, it asks nothing; nothing listens,
    // so the bridge stays off, as it does with no accessibility bus in sight.
    if app.is_none() {
        args.flags(&[
            "--setenv",
            "AT_SPI_BUS_ADDRESS",
            &format!("unix:path={runtime}/at-spi/bus"),
        ]);
    }
    for (name, value) in app_environment(runner) {
        args.flags(&["--setenv", &name, &value]);
    }
    args.0
}

#[derive(Default)]
struct Args(Vec<String>);

impl Args {
    fn flags(&mut self, flags: &[&str]) {
        self.0.extend(flags.iter().map(|f| (*f).to_owned()));
    }

    fn bind(&mut self, kind: &str, dir: &str) {
        self.flags(&[kind, dir, dir]);
    }
}

// splitCommand honours double quotes only, and drops an empty argument.
/// `argv` as one line that `QProcess::splitCommand` gives back whole.
pub(crate) fn command_line(argv: &[String]) -> String {
    let quoted: Vec<String> = argv
        .iter()
        .cloned()
        .map(|a| {
            if a.is_empty() {
                "\"\"".to_owned()
            } else if a.contains([' ', '"']) {
                format!("\"{}\"", a.replace('"', "\\\""))
            } else {
                a
            }
        })
        .collect();
    quoted.join(" ")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use std::ffi::OsStr;
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    use super::{storage_file, Policy};

    fn bwrap_in(dir: &std::path::Path, mode: u32) -> String {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join("bwrap");
        fs::write(&path, "").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        fs::canonicalize(path)
            .unwrap()
            .into_os_string()
            .into_string()
            .unwrap()
    }

    #[test]
    fn only_one_disables_the_sandbox() {
        let dir = tempfile::tempdir().unwrap();
        let bwrap = bwrap_in(dir.path(), 0o755);
        let path = Some(dir.path().as_os_str());
        assert_eq!(
            Policy::resolve(Some(OsStr::new("1")), None),
            Ok(Policy::Unconfined)
        );
        for value in ["0", "", "true", "yes", " 1"] {
            assert_eq!(
                Policy::resolve(Some(OsStr::new(value)), path),
                Ok(Policy::Bubblewrap(bwrap.clone())),
                "{value:?}"
            );
            assert!(
                Policy::resolve(Some(OsStr::new(value)), None).is_err(),
                "{value:?}"
            );
        }
    }

    #[test]
    fn a_missing_bubblewrap_refuses_the_launch() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Policy::resolve(None, None).is_err());
        assert!(Policy::resolve(None, Some(dir.path().as_os_str())).is_err());
    }

    #[test]
    fn bubblewrap_is_an_absolute_executable() {
        let dir = tempfile::tempdir().unwrap();
        let (plain, real, link) = (
            dir.path().join("a"),
            dir.path().join("b c"),
            dir.path().join("d"),
        );
        bwrap_in(&plain, 0o644);
        fs::create_dir_all(dir.path().join("e/bwrap")).unwrap();
        let bwrap = bwrap_in(&real, 0o755);
        fs::create_dir_all(&link).unwrap();
        std::os::unix::fs::symlink(real.join("bwrap"), link.join("bwrap")).unwrap();
        let path = std::env::join_paths([plain, dir.path().join("e"), link]).unwrap();
        assert_eq!(
            Policy::resolve(None, Some(&path)),
            Ok(Policy::Bubblewrap(bwrap))
        );

        // The same directory, relative to the working directory.
        let depth = std::env::current_dir().unwrap().components().count() - 1;
        let mut relative: std::path::PathBuf = std::iter::repeat_n("..", depth).collect();
        relative.push(real.strip_prefix("/").unwrap());
        assert!(fs::metadata(relative.join("bwrap")).is_ok());
        assert!(Policy::resolve(None, Some(relative.as_os_str())).is_err());
    }

    #[test]
    fn only_a_file_in_storage_can_be_opened() {
        let dir = tempfile::tempdir().unwrap();
        let (storage, outside) = (dir.path().join("Downloads"), dir.path().join(".config"));
        std::fs::create_dir_all(storage.join("folder")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(storage.join("app.apk"), "").unwrap();
        std::fs::write(outside.join("secrets"), "").unwrap();
        std::os::unix::fs::symlink(outside.join("secrets"), storage.join("link")).unwrap();
        let roots = [storage.clone()];
        let open = |p: &str| storage_file(&storage.join(p), &roots);
        assert_eq!(
            open("app.apk"),
            Some(storage.join("app.apk").canonicalize().unwrap())
        );
        assert_eq!(open("folder"), None);
        assert_eq!(open("link"), None);
        assert_eq!(open("../.config/secrets"), None);
        assert_eq!(open("missing"), None);
    }
}
