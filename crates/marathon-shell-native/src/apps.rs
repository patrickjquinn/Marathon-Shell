//! `Apps`: the apps the shell can start, Marathon's own (their manifests and
//! install receipts, `marathon_apps`) and the desktop's, as the home grid's
//! list model (QML `AppModel`) and as a catalogue the shell's other Rust
//! objects read. It also removes the user's installs.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{LazyLock, OnceLock, RwLock};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QMap, QMapPair_QString_QVariant,
    QModelIndex, QString, QStringList, QVariant,
};

// In the global namespace: cxx-qt 0.10 would put the base class in a
// bridge's namespace too.
#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qproperty(i32, count, READ, NOTIFY)]
        type Apps = super::AppsRust;

        /// A Marathon app's manifest, as the registry gave it: id, name,
        /// icon, absolutePath, toolkit, entryPoint, version, isProtected,
        /// isSystem, permissions, searchKeywords, deepLinks, categories,
        /// handlesUriSchemes, defaultFor, backgroundCapabilities and
        /// requiresQtModules; empty for none.
        #[qinvokable]
        #[cxx_name = "getApp"]
        fn get_app(self: &Apps, app_id: &QString) -> QMap_QString_QVariant;
        /// Marathon's own apps' ids.
        #[qinvokable]
        #[cxx_name = "getAllAppIds"]
        fn get_all_app_ids(self: &Apps) -> QStringList;
        #[qinvokable]
        #[cxx_name = "hasApp"]
        fn has_app(self: &Apps, app_id: &QString) -> bool;
        /// A user install, not protected.
        #[qinvokable]
        #[cxx_name = "canUninstall"]
        fn can_uninstall(self: Pin<&mut Apps>, app_id: &QString) -> bool;
        #[qinvokable]
        fn uninstall(self: Pin<&mut Apps>, app_id: &QString) -> bool;
        /// Marathon's own apps were read again.
        #[qsignal]
        #[cxx_name = "registryChanged"]
        fn registry_changed(self: Pin<&mut Apps>);

        #[inherit]
        #[cxx_name = "beginInsertRows"]
        fn begin_insert_rows(self: Pin<&mut Apps>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        fn end_insert_rows(self: Pin<&mut Apps>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        fn begin_remove_rows(self: Pin<&mut Apps>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        fn end_remove_rows(self: Pin<&mut Apps>);
        #[inherit]
        #[cxx_name = "dataChanged"]
        fn data_changed(
            self: Pin<&mut Apps>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
        #[inherit]
        fn index(self: &Apps, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &Apps, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &Apps, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &Apps) -> QHash_i32_QByteArray;

        /// An app's id, name, icon, type, exec, permissions, flatpakRef and
        /// searchTerms; empty for no such app.
        #[qinvokable]
        #[cxx_name = "findById"]
        fn find_by_id(self: &Apps, app_id: &QString) -> QMap_QString_QVariant;
        /// As `findById`, or from its desktop file for an app kept off the
        /// grid (a desktop app launched from the Store).
        #[qinvokable]
        #[cxx_name = "findEntry"]
        fn find_entry(self: &Apps, app_id: &QString) -> QMap_QString_QVariant;
        #[qinvokable]
        #[cxx_name = "getAppAtIndex"]
        fn get_app_at_index(self: &Apps, index: i32) -> QMap_QString_QVariant;
        /// The desktop's entries, as `desktop::scan` gives them; an id already
        /// listed is updated when it is of the same type, kept otherwise.
        #[qinvokable]
        #[cxx_name = "addApps"]
        fn add_apps(self: Pin<&mut Apps>, apps: &QList_QVariant);
        /// As `addApps`, dropping the listed apps of these types that
        /// `apps` no longer has.
        #[qinvokable]
        #[cxx_name = "replaceApps"]
        fn replace_apps(self: Pin<&mut Apps>, apps: &QList_QVariant, kinds: &QStringList);
    }

    impl cxx_qt::Threading for Apps {}
    impl cxx_qt::Initialize for Apps {}
}

use qobject::Apps;

/// What the launcher and the shell's services need of an app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub kind: String,
    pub exec: String,
    pub permissions: Vec<String>,
    pub flatpak_ref: String,
    pub search_terms: Vec<String>,
    /// What the manifest lets it claim to keep running in the background.
    pub background_capabilities: Vec<String>,
}

const ROLES: [&str; 6] = ["id", "name", "icon", "type", "exec", "flatpakRef"];
const USER_ROLE: i32 = 0x0100;

#[derive(Default)]
pub struct AppsRust {
    count: i32,
    apps: Vec<App>,
}

static CATALOGUE: LazyLock<RwLock<HashMap<String, App>>> = LazyLock::new(RwLock::default);

/// Marathon's own apps, as their manifests and receipts describe them.
static REGISTRY: LazyLock<RwLock<Vec<marathon_apps::apps::App>>> = LazyLock::new(RwLock::default);

static QT: OnceLock<cxx_qt::CxxQtThread<Apps>> = OnceLock::new();

/// Marathon's app of `id`, as its manifest describes it.
pub fn manifest(id: &str) -> Option<marathon_apps::apps::App> {
    REGISTRY
        .read()
        .unwrap_or_else(|_| std::process::abort())
        .iter()
        .find(|a| a.id == id)
        .cloned()
}

/// Runs `f` on the apps, on the GUI thread.
pub(crate) fn with(f: impl FnOnce(Pin<&mut Apps>) + Send + 'static) {
    if let Some(qt) = QT.get() {
        qt.queue(f).ok();
    }
}

impl cxx_qt::Initialize for Apps {
    fn initialize(self: Pin<&mut Self>) {
        QT.set(self.qt_thread()).ok();
        let qt = self.qt_thread();
        crate::io::spawn(async move {
            let found = blocking::unblock(|| {
                marathon_apps::install::finish_interrupted();
                // Grants a legacy install's manifest claimed as "protected"
                // came from that claim, which a user install never has.
                for id in marathon_apps::install::migrate_legacy_installs() {
                    crate::permissions::with(move |p| p.forget_app(&QString::from(&id)));
                }
                marathon_apps::apps::scan()
            })
            .await;
            qt.queue(move |obj| obj.set_registry(found)).ok();
        });
        let qt = self.qt_thread();
        std::thread::Builder::new()
            .name("apps-watch".into())
            .spawn(move || {
                if let Err(e) = watch_user_installs(&qt) {
                    crate::log::warn("apps", format_args!("not watching user installs: {e}"));
                }
            })
            .ok();
    }
}

/// Reads the apps again when one is installed, updated or removed beside
/// the OS's: Reef's store handler and marathon-dev do it from their own
/// processes, and an update Reef installed ran only after a restart.
fn watch_user_installs(qt: &cxx_qt::CxxQtThread<Apps>) -> std::io::Result<()> {
    use inotify::{Inotify, WatchMask};
    let root = marathon_apps::paths::user_installs();
    std::fs::create_dir_all(&root)?;
    let mut inotify = Inotify::init()?;
    let mask = WatchMask::CREATE
        | WatchMask::DELETE
        | WatchMask::MOVED_FROM
        | WatchMask::MOVED_TO
        | WatchMask::CLOSE_WRITE;
    // Each app's directory too: an update rewrites its files and receipt.
    let watch = |inotify: &mut Inotify| -> std::io::Result<()> {
        inotify.watches().add(&root, mask)?;
        for app in std::fs::read_dir(&root)?.flatten() {
            inotify.watches().add(app.path(), mask).ok();
        }
        Ok(())
    };
    watch(&mut inotify)?;
    let mut buffer = [0_u8; 4096];
    loop {
        inotify.read_events_blocking(&mut buffer)?;
        // An install writes its files, then its receipt: one scan for it.
        loop {
            std::thread::sleep(std::time::Duration::from_millis(300));
            if !inotify
                .read_events(&mut buffer)
                .is_ok_and(|mut more| more.next().is_some())
            {
                break;
            }
        }
        watch(&mut inotify)?;
        let found = marathon_apps::apps::scan();
        qt.queue(move |obj| obj.set_registry(found)).ok();
    }
}

/// The app of `id`, as the home grid lists it.
pub fn get(id: &str) -> Option<App> {
    CATALOGUE
        .read()
        .unwrap_or_else(|_| std::process::abort())
        .get(id)
        .cloned()
}

/// Every app, in the grid's order.
pub fn all() -> Vec<App> {
    APPS_ORDER
        .read()
        .unwrap_or_else(|_| std::process::abort())
        .clone()
}

static APPS_ORDER: LazyLock<RwLock<Vec<App>>> = LazyLock::new(RwLock::default);

fn text(map: &QMap<QMapPair_QString_QVariant>, key: &str) -> String {
    map.get(&QString::from(key))
        .and_then(|v| v.value::<QString>())
        .map_or_default(|s| s.to_string())
}

fn list(map: &QMap<QMapPair_QString_QVariant>, key: &str) -> Vec<String> {
    let Some(value) = map.get(&QString::from(key)) else {
        return Vec::new();
    };
    if let Some(strings) = value.value::<QStringList>() {
        return QList::<QString>::from(&strings)
            .iter()
            .map(ToString::to_string)
            .collect();
    }
    value.value::<QList<QVariant>>().map_or_default(|l| {
        l.iter()
            .filter_map(QVariant::value::<QString>)
            .map(|s| s.to_string())
            .collect()
    })
}

fn map_of(value: &QVariant) -> Option<QMap<QMapPair_QString_QVariant>> {
    value.value::<QMap<QMapPair_QString_QVariant>>()
}

/// A desktop entry, if it is one the grid can show.
fn from_desktop(map: &QMap<QMapPair_QString_QVariant>) -> Option<App> {
    let app = App {
        id: text(map, "id"),
        name: text(map, "name"),
        icon: text(map, "icon"),
        kind: text(map, "type"),
        exec: text(map, "exec"),
        permissions: list(map, "permissions"),
        flatpak_ref: text(map, "flatpakRef"),
        search_terms: [list(map, "keywords"), list(map, "categories")]
            .concat()
            .iter()
            .map(|t| t.to_lowercase())
            .collect(),
        background_capabilities: Vec::new(),
    };
    let valid = !app.id.is_empty() && !app.name.is_empty() && !app.icon.is_empty();
    (valid && ["native", "marathon", "system", "flatpak"].contains(&app.kind.as_str()))
        .then_some(app)
}

fn from_manifest(m: &marathon_apps::apps::App) -> Option<App> {
    let name = m.localized_name(marathon_i18n::current()).to_owned();
    // The manifest's own name still finds the app in another language.
    let mut search_terms = Vec::new();
    if name != m.name {
        search_terms.push(m.name.to_lowercase());
    }
    let app = App {
        id: m.id.clone(),
        name,
        name: m.name.clone(),
        icon: m.icon.clone(),
        kind: "marathon".to_owned(),
        permissions: m.permissions.clone(),
        background_capabilities: m.background_capabilities.clone(),
        search_terms,
        ..App::default()
    };
    (!app.icon.is_empty()).then_some(app)
}

fn strings(items: &[String]) -> QStringList {
    let mut l = QList::<QString>::default();
    for s in items {
        l.append(QString::from(s));
    }
    QStringList::from(&l)
}

fn manifest_map(m: &marathon_apps::apps::App) -> QMap<QMapPair_QString_QVariant> {
    let mut map = QMap::<QMapPair_QString_QVariant>::default();
    let text = |s: &str| QVariant::from(&QString::from(s));
    let name = m.localized_name(marathon_i18n::current()).to_owned();
    for (key, value) in [
        ("id", &m.id),
        ("name", &name),
        ("name", &m.name),
        ("icon", &m.icon),
        ("toolkit", &m.toolkit),
        ("entryPoint", &m.entry_point),
        ("version", &m.version),
    ] {
        map.insert(QString::from(key), text(value));
    }
    map.insert(QString::from("type"), QVariant::from(&1_i32));
    map.insert(
        QString::from("absolutePath"),
        text(&m.path.to_string_lossy()),
    );
    map.insert(QString::from("deepLinks"), text(&m.deep_links_json()));
    map.insert(
        QString::from("isProtected"),
        QVariant::from(&m.is_protected),
    );
    map.insert(QString::from("isSystem"), QVariant::from(&m.is_system));
    map.insert(QString::from("rotates"), QVariant::from(&m.rotates));
    for (key, value) in [
        ("permissions", &m.permissions),
        ("searchKeywords", &m.search_keywords),
        ("categories", &m.categories),
        ("handlesUriSchemes", &m.handles_uri_schemes),
        ("defaultFor", &m.default_for),
        ("backgroundCapabilities", &m.background_capabilities),
        ("requiresQtModules", &m.requires_qt_modules),
    ] {
        map.insert(QString::from(key), QVariant::from(&strings(value)));
    }
    map
}

fn to_map(app: &App) -> QMap<QMapPair_QString_QVariant> {
    let mut map = QMap::<QMapPair_QString_QVariant>::default();
    let strings = |items: &[String]| {
        let mut l = QList::<QString>::default();
        for s in items {
            l.append(QString::from(s));
        }
        QVariant::from(&QStringList::from(&l))
    };
    for (key, value) in [
        ("id", &app.id),
        ("name", &app.name),
        ("icon", &app.icon),
        ("type", &app.kind),
        ("exec", &app.exec),
        ("flatpakRef", &app.flatpak_ref),
    ] {
        map.insert(QString::from(key), QVariant::from(&QString::from(value)));
    }
    map.insert(QString::from("permissions"), strings(&app.permissions));
    map.insert(QString::from("searchTerms"), strings(&app.search_terms));
    map
}

impl Apps {
    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            i32::try_from(self.apps.len()).unwrap_or(i32::MAX)
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(app) = usize::try_from(index.row())
            .ok()
            .and_then(|row| self.apps.get(row))
        else {
            return QVariant::default();
        };
        let value = match role - USER_ROLE - 1 {
            0 => &app.id,
            1 => &app.name,
            2 => &app.icon,
            3 => &app.kind,
            4 => &app.exec,
            5 => &app.flatpak_ref,
            _ => return QVariant::default(),
        };
        QVariant::from(&QString::from(value))
    }

    #[allow(clippy::unused_self, reason = "a QAbstractListModel override")]
    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in (USER_ROLE + 1..).zip(ROLES) {
            roles.insert(role, QByteArray::from(name));
        }
        roles
    }

    fn find_by_id(&self, app_id: &QString) -> QMap<QMapPair_QString_QVariant> {
        let id = app_id.to_string();
        self.apps.iter().find(|a| a.id == id).map_or_default(to_map)
    }

    fn find_entry(&self, app_id: &QString) -> QMap<QMapPair_QString_QVariant> {
        let id = app_id.to_string();
        if let Some(app) = self.apps.iter().find(|a| a.id == id) {
            return to_map(app);
        }
        crate::desktop::find(&id)
            .and_then(|path| {
                from_desktop(&crate::desktop::parse(&QString::from(
                    &*path.to_string_lossy(),
                )))
            })
            .map_or_default(|app| to_map(&app))
    }

    fn get_app_at_index(&self, index: i32) -> QMap<QMapPair_QString_QVariant> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.apps.get(i))
            .map_or_default(to_map)
    }

    fn add_apps(self: Pin<&mut Self>, apps: &QList<QVariant>) {
        self.replace_apps(apps, &QStringList::default());
    }

    fn replace_apps(self: Pin<&mut Self>, apps: &QList<QVariant>, kinds: &QStringList) {
        let apps: Vec<App> = apps
            .iter()
            .filter_map(map_of)
            .filter_map(|m| from_desktop(&m))
            .collect();
        let kinds: Vec<String> = QList::<QString>::from(kinds)
            .iter()
            .map(QString::to_string)
            .collect();
        let mut next: Vec<App> = self
            .apps
            .iter()
            .filter(|a| !kinds.contains(&a.kind) || apps.iter().any(|n| n.id == a.id))
            .cloned()
            .collect();
        for app in apps {
            match next.iter_mut().find(|a| a.id == app.id) {
                Some(old) if old.kind == app.kind => *old = app,
                Some(_) => {}
                None => next.push(app),
            }
        }
        self.replace(&next);
    }

    #[allow(clippy::unused_self, reason = "a QML invokable")]
    fn get_app(&self, app_id: &QString) -> QMap<QMapPair_QString_QVariant> {
        manifest(&app_id.to_string())
            .as_ref()
            .map_or_default(manifest_map)
    }

    #[allow(clippy::unused_self, reason = "a QML invokable")]
    fn get_all_app_ids(&self) -> QStringList {
        let ids: Vec<String> = REGISTRY
            .read()
            .unwrap_or_else(|_| std::process::abort())
            .iter()
            .map(|a| a.id.clone())
            .collect();
        strings(&ids)
    }

    #[allow(clippy::unused_self, reason = "a QML invokable")]
    fn has_app(&self, app_id: &QString) -> bool {
        manifest(&app_id.to_string()).is_some()
    }

    /// Marathon's own apps, read again: the grid, the permissions' record of
    /// what each declared, and the shell's other readers.
    fn set_registry(mut self: Pin<&mut Self>, found: Vec<marathon_apps::apps::App>) {
        let gone: Vec<String> = {
            let old = REGISTRY.read().unwrap_or_else(|_| std::process::abort());
            old.iter()
                .filter(|o| !found.iter().any(|f| f.id == o.id))
                .map(|o| o.id.clone())
                .collect()
        };
        for app in &found {
            crate::permissions::declare(&app.id, app.permissions.clone(), app.is_protected);
        }
        for id in &gone {
            crate::permissions::undeclare(id);
        }
        let mut grid: Vec<App> = found.iter().filter_map(from_manifest).collect();
        grid.sort_by(|a, b| a.id.cmp(&b.id));
        *REGISTRY.write().unwrap_or_else(|_| std::process::abort()) = found;
        let mut next: Vec<App> = self
            .apps
            .iter()
            .filter(|a| a.kind != "marathon" && !grid.iter().any(|r| r.id == a.id))
            .cloned()
            .collect();
        next.extend(grid);
        self.as_mut().replace(&next);
        self.registry_changed();
    }

    fn rescan(self: Pin<&mut Self>) {
        self.set_registry(marathon_apps::apps::scan());
    }

    /// marathon-dev installs from its own process: an install the shell has
    /// not read yet is read first.
    fn can_uninstall(mut self: Pin<&mut Self>, app_id: &QString) -> bool {
        let id = app_id.to_string();
        if manifest(&id).is_none() && marathon_apps::paths::receipt(&id).exists() {
            self.as_mut().rescan();
        }
        marathon_apps::install::can_uninstall(&id) || self.store_target(&id).is_some()
    }

    /// What Marathon's store handler removes: an Android app the person
    /// installed, or a Flatpak in their own installation.
    fn store_target(&self, id: &str) -> Option<String> {
        if let Some(package) = id.strip_prefix("deckard.") {
            const BUILT_IN: [&str; 4] = [
                "com.android.",
                "com.google.android.",
                "org.lineageos.",
                "org.marathonos.",
            ];
            return (!BUILT_IN.iter().any(|p| package.starts_with(p)))
                .then(|| format!("android:{package}"));
        }
        let app = self
            .apps
            .iter()
            .find(|a| a.id == id && a.kind == "flatpak")?;
        let installed = marathon_rt::dirs::home()
            .join(".local/share/flatpak/app")
            .join(&app.id);
        installed.is_dir().then(|| app.id.clone())
    }

    pub(crate) fn uninstall(mut self: Pin<&mut Self>, app_id: &QString) -> bool {
        let id = app_id.to_string();
        // Removed in the background; its launcher going takes it off the grid.
        let target = (!marathon_apps::install::can_uninstall(&id))
            .then(|| self.store_target(&id))
            .flatten();
        if let Some(target) = target {
            return std::process::Command::new("/usr/bin/marathon-store-handler")
                .arg(format!("marathon-store://uninstall/{target}"))
                .spawn()
                .map(|mut child| {
                    std::thread::spawn(move || child.wait());
                })
                .is_ok();
        }
        let done = if self.as_mut().can_uninstall(app_id) {
            marathon_apps::install::uninstall(&id)
        } else {
            Err("Cannot uninstall a protected or system app".to_owned())
        };
        let error = match done {
            Ok(data_removed) => {
                self.as_mut().rescan();
                crate::permissions::with({
                    let id = id.clone();
                    move |p| p.forget_app(&QString::from(&id))
                });
                if data_removed {
                    let key = id.clone();
                    crate::settings::with(move |s| s.remove_app_keys(&QString::from(&key)));
                    if let Ok(mut reset) = std::process::Command::new("dconf")
                        .args(["reset", "-f", &format!("/apps/{id}/")])
                        .spawn()
                    {
                        std::thread::spawn(move || reset.wait());
                    }
                }
                String::new()
            }
            Err(e) => e,
        };
        crate::tasks::uninstalled(&id, &error);
        error.is_empty()
    }

    /// Row edits, so the grid keeps the delegates of apps that stayed.
    fn replace(mut self: Pin<&mut Self>, apps: &[App]) {
        if apps == self.apps.as_slice() {
            return;
        }
        *CATALOGUE.write().unwrap_or_else(|_| std::process::abort()) =
            apps.iter().map(|a| (a.id.clone(), a.clone())).collect();
        *APPS_ORDER.write().unwrap_or_else(|_| std::process::abort()) = apps.to_vec();
        let root = QModelIndex::default();
        let row = |r: usize| i32::try_from(r).unwrap_or(i32::MAX);
        for edit in edits(&self.apps, apps) {
            match edit {
                Edit::Remove(at, n) => {
                    self.as_mut()
                        .begin_remove_rows(&root, row(at), row(at + n - 1));
                    self.as_mut().rust_mut().apps.drain(at..at + n);
                    self.as_mut().end_remove_rows();
                }
                Edit::Insert(at, new) => {
                    self.as_mut()
                        .begin_insert_rows(&root, row(at), row(at + new.len() - 1));
                    self.as_mut().rust_mut().apps.splice(at..at, new);
                    self.as_mut().end_insert_rows();
                }
                Edit::Change(at, app) => {
                    self.as_mut().rust_mut().apps[at] = app;
                    let index = self.index(row(at), 0, &root);
                    self.as_mut()
                        .data_changed(&index, &index, &QList::default());
                }
            }
        }
        let count = row(apps.len());
        if self.count != count {
            self.as_mut().rust_mut().count = count;
            self.count_changed();
        }
    }
}

#[derive(Debug, PartialEq)]
enum Edit {
    Remove(usize, usize),
    Insert(usize, Vec<App>),
    Change(usize, App),
}

/// The row edits that turn `old` into `new`, applied in order. A moved app
/// is removed and inserted again.
fn edits(old: &[App], new: &[App]) -> Vec<Edit> {
    let mut rows: Vec<&str> = old.iter().map(|a| a.id.as_str()).collect();
    let mut edits = Vec::new();
    let mut at = 0;
    while at < rows.len() || at < new.len() {
        let wanted = new.get(at);
        if let Some(app) = wanted.filter(|a| rows.get(at) == Some(&a.id.as_str())) {
            if old.iter().find(|o| o.id == app.id) != Some(app) {
                edits.push(Edit::Change(at, app.clone()));
            }
            at += 1;
        } else if wanted.is_none_or(|a| rows[at..].contains(&a.id.as_str())) {
            rows.remove(at);
            match edits.last_mut() {
                Some(Edit::Remove(r, n)) if *r == at => *n += 1,
                _ => edits.push(Edit::Remove(at, 1)),
            }
        } else if let Some(app) = wanted {
            rows.insert(at, app.id.as_str());
            match edits.last_mut() {
                Some(Edit::Insert(r, v)) if *r + v.len() == at => v.push(app.clone()),
                _ => edits.push(Edit::Insert(at, vec![app.clone()])),
            }
            at += 1;
        }
    }
    edits
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use cxx_qt_lib::{QMap, QMapPair_QString_QVariant, QString, QVariant};

    use super::{edits, from_desktop, App, Edit};

    fn app(id: &str, name: &str) -> App {
        App {
            id: id.to_owned(),
            name: name.to_owned(),
            ..App::default()
        }
    }

    #[test]
    fn the_edits_reach_the_new_list() {
        let lists: Vec<Vec<App>> = ["", "a", "ab", "ba", "abc", "cab", "bxc", "xyz", "cba"]
            .iter()
            .map(|ids| ids.chars().map(|c| app(&c.to_string(), "")).collect())
            .collect();
        for old in &lists {
            for new in &lists {
                let mut rows = old.clone();
                for edit in edits(old, new) {
                    match edit {
                        Edit::Remove(at, n) => drop(rows.drain(at..at + n)),
                        Edit::Insert(at, apps) => drop(rows.splice(at..at, apps)),
                        Edit::Change(at, app) => rows[at] = app,
                    }
                }
                assert_eq!(&rows, new);
            }
        }
    }

    #[test]
    fn rows_change_only_where_the_apps_did() {
        let old = [app("a", "A"), app("b", "B"), app("c", "C")];
        assert_eq!(edits(&old, &old), []);
        let renamed = [app("a", "A"), app("b", "Bee"), app("c", "C")];
        assert_eq!(edits(&old, &renamed), [Edit::Change(1, app("b", "Bee"))]);
        assert_eq!(
            edits(&old, &[app("a", "A"), app("c", "C")]),
            [Edit::Remove(1, 1)]
        );
        assert_eq!(
            edits(
                &old,
                &[app("a", "A"), app("b", "B"), app("x", "X"), app("c", "C")]
            ),
            [Edit::Insert(2, vec![app("x", "X")])]
        );
        assert_eq!(edits(&[], &old), [Edit::Insert(0, old.to_vec())]);
        assert_eq!(edits(&old, &[]), [Edit::Remove(0, 3)]);
        assert_eq!(
            edits(&old, &[app("b", "B"), app("c", "C"), app("a", "A")]),
            [Edit::Remove(0, 1), Edit::Insert(2, vec![app("a", "A")])]
        );
    }

    fn entry(pairs: &[(&str, QVariant)]) -> QMap<QMapPair_QString_QVariant> {
        let mut map = QMap::<QMapPair_QString_QVariant>::default();
        for (k, v) in pairs {
            map.insert(QString::from(*k), v.clone());
        }
        map
    }

    fn s(v: &str) -> QVariant {
        QVariant::from(&QString::from(v))
    }

    #[test]
    fn desktop_entries_need_a_name_an_icon_and_a_known_type() {
        let base = [
            ("id", s("org.example.App")),
            ("name", s("App")),
            ("icon", s("app")),
            ("type", s("native")),
        ];
        assert!(from_desktop(&entry(&base)).is_some());
        assert!(
            from_desktop(&entry(&[base[0].clone(), base[1].clone(), base[3].clone()])).is_none()
        );
        assert!(from_desktop(&entry(&[
            base[0].clone(),
            base[1].clone(),
            base[2].clone(),
            ("type", s("applet"))
        ]))
        .is_none());
    }
}
