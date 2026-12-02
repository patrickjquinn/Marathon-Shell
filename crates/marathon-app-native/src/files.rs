//! `MarathonOS.Files`: `FolderModel`, one folder's entries for the Files app,
//! folders first, sorted by name, date or size, followed as they change
//! (inotify); and what Files does to them: rename, delete, new folder.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::SystemTime;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QMap, QMapPair_QString_QVariant,
    QModelIndex, QString, QStringList, QVariant,
};
use inotify::{Inotify, WatchDescriptor, WatchMask, Watches};

#[cxx_qt::bridge(namespace = "marathon::files")]
pub mod qobject {
    #[namespace = ""]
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
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qproperty(QString, folder, READ, WRITE, NOTIFY)]
        /// "name", "modified" (newest first) or "size" (largest first).
        #[qproperty(QString, sort, READ, WRITE, NOTIFY)]
        #[qproperty(i32, count, READ, NOTIFY)]
        type FolderModel = super::FolderModelRust;

        #[inherit]
        #[cxx_name = "beginResetModel"]
        fn begin_reset_model(self: Pin<&mut FolderModel>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        fn end_reset_model(self: Pin<&mut FolderModel>);
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &FolderModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &FolderModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &FolderModel) -> QHash_i32_QByteArray;

        /// The media folders, then mounted removable storage:
        /// [{id, path, removable}].
        #[qinvokable]
        fn places(self: &FolderModel) -> QList_QVariant;
        /// Renames `path` to `name` in its folder; "" or why not.
        #[qinvokable]
        fn rename(self: &FolderModel, path: &QString, name: &QString) -> QString;
        /// Deletes the files and folders at `paths`; "" or why not.
        #[qinvokable]
        fn remove(self: &FolderModel, paths: &QStringList) -> QString;
        /// Makes `name` in the folder; "" or why not.
        #[qinvokable]
        #[cxx_name = "createFolder"]
        fn create_folder(self: &FolderModel, name: &QString) -> QString;
    }

    impl cxx_qt::Initialize for FolderModel {}
    impl cxx_qt::Threading for FolderModel {}
}

use qobject::FolderModel;

const ROLES: [&str; 7] = [
    "name", "path", "url", "isDir", "size", "modified", "mimeType",
];
const USER_ROLE: i32 = 0x0100;

struct Entry {
    name: String,
    path: PathBuf,
    dir: bool,
    size: u64,
    modified: SystemTime,
    mime: String,
}

#[derive(Default)]
pub struct FolderModelRust {
    folder: QString,
    sort: QString,
    count: i32,
    entries: Vec<Entry>,
    watches: Option<(Watches, Option<WatchDescriptor>)>,
}

/// The folders Files shows first, as the sandbox's "storage" binds them.
fn media() -> Vec<(&'static str, PathBuf)> {
    let home = marathon_rt::dirs::home();
    let mut out: Vec<(&str, PathBuf)> = [
        ("downloads", dirs::download_dir(), "Downloads"),
        ("documents", dirs::document_dir(), "Documents"),
        ("pictures", dirs::picture_dir(), "Pictures"),
        ("music", dirs::audio_dir(), "Music"),
        ("videos", dirs::video_dir(), "Videos"),
    ]
    .into_iter()
    .map(|(id, dir, name)| (id, dir.unwrap_or_else(|| home.join(name))))
    .filter(|(_, p)| *p != home && p.is_dir())
    .collect();
    let dcim = home.join("DCIM");
    if dcim.is_dir() {
        out.push(("camera", dcim));
    }
    out
}

/// Memory cards and USB drives udisks mounted for this user.
fn removable() -> Vec<PathBuf> {
    let user = std::env::var("USER").unwrap_or_else(|_| "user".to_owned());
    let mut out: Vec<PathBuf> = std::fs::read_dir(Path::new("/run/media").join(user))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

fn entry(path: PathBuf, meta: &std::fs::Metadata) -> Entry {
    let dir = meta.is_dir();
    let mime = if dir {
        "inode/directory".to_owned()
    } else {
        mime_guess::from_path(&path).first().map_or_else(
            || "application/octet-stream".to_owned(),
            |m| m.essence_str().to_owned(),
        )
    };
    Entry {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        dir,
        size: meta.len(),
        modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        mime,
        path,
    }
}

fn list(folder: &Path, sort: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| {
            std::fs::metadata(e.path())
                .ok()
                .map(|m| entry(e.path(), &m))
        })
        .collect();
    sort_entries(&mut entries, sort);
    entries
}

fn sort_entries(entries: &mut [Entry], sort: &str) {
    entries.sort_by(|a, b| {
        let order = match sort {
            "modified" => b.modified.cmp(&a.modified),
            "size" => b.size.cmp(&a.size),
            _ => std::cmp::Ordering::Equal,
        };
        (!a.dir)
            .cmp(&!b.dir)
            .then(order)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// A name for one entry in a folder: no separators, not "." or "..".
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

fn failure(e: &std::io::Error) -> QString {
    QString::from(&e.to_string())
}

impl cxx_qt::Initialize for FolderModel {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut()
            .on_folder_changed(FolderModel::refollow)
            .release();
        self.as_mut().on_sort_changed(FolderModel::reload).release();
        let Ok(inotify) = Inotify::init() else {
            return;
        };
        self.as_mut().rust_mut().watches = Some((inotify.watches(), None));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let mut inotify = inotify;
            let mut buffer = [0; 4096];
            while inotify.read_events_blocking(&mut buffer).is_ok() {
                if qt.queue(FolderModel::reload).is_err() {
                    break;
                }
            }
        });
    }
}

impl FolderModel {
    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.count
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(e) = usize::try_from(index.row())
            .ok()
            .and_then(|r| self.entries.get(r))
        else {
            return QVariant::default();
        };
        let text = |s: &str| QVariant::from(&QString::from(s));
        match role - USER_ROLE - 1 {
            0 => text(&e.name),
            1 => text(&e.path.to_string_lossy()),
            2 => text(
                &url::Url::from_file_path(&e.path)
                    .map(String::from)
                    .unwrap_or_default(),
            ),
            3 => QVariant::from(&e.dir),
            4 => QVariant::from(&i64::try_from(e.size).unwrap_or(i64::MAX)),
            5 => QVariant::from(
                &e.modified
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX)),
            ),
            6 => text(&e.mime),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in (USER_ROLE + 1..).zip(ROLES) {
            roles.insert(role, QByteArray::from(name));
        }
        roles
    }

    fn places(&self) -> QList<QVariant> {
        let place = |id: &str, path: &Path, is_removable: bool| {
            let mut m = QMap::<QMapPair_QString_QVariant>::default();
            m.insert(QString::from("id"), QVariant::from(&QString::from(id)));
            m.insert(
                QString::from("path"),
                QVariant::from(&QString::from(&*path.to_string_lossy())),
            );
            m.insert(QString::from("removable"), QVariant::from(&is_removable));
            QVariant::from(&m)
        };
        let mut out = QList::<QVariant>::default();
        for (id, path) in media() {
            out.append(place(id, &path, false));
        }
        for path in removable() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            out.append(place(&name.unwrap_or_default(), &path, true));
        }
        out
    }

    fn rename(&self, path: &QString, name: &QString) -> QString {
        let (path, name) = (PathBuf::from(path.to_string()), name.to_string());
        let name = name.trim();
        if !valid_name(name) {
            return QString::from("invalid name");
        }
        let Some(target) = path.parent().map(|p| p.join(name)) else {
            return QString::from("invalid name");
        };
        if target == path {
            return QString::default();
        }
        if target.symlink_metadata().is_ok() {
            return QString::from("exists");
        }
        std::fs::rename(&path, &target).map_or_else(|e| failure(&e), |()| QString::default())
    }

    fn remove(&self, paths: &QStringList) -> QString {
        for path in &QList::<QString>::from(paths) {
            let path = PathBuf::from(path.to_string());
            let removed = match path.symlink_metadata() {
                Ok(m) if m.is_dir() => std::fs::remove_dir_all(&path),
                Ok(_) => std::fs::remove_file(&path),
                Err(e) => Err(e),
            };
            if let Err(e) = removed {
                return failure(&e);
            }
        }
        QString::default()
    }

    fn create_folder(&self, name: &QString) -> QString {
        let name = name.to_string();
        let name = name.trim();
        if !valid_name(name) {
            return QString::from("invalid name");
        }
        let target = PathBuf::from(self.folder.to_string()).join(name);
        if target.symlink_metadata().is_ok() {
            return QString::from("exists");
        }
        std::fs::create_dir(&target).map_or_else(|e| failure(&e), |()| QString::default())
    }

    /// Follows the new folder's changes instead of the old one's.
    fn refollow(mut self: Pin<&mut Self>) {
        let folder = PathBuf::from(self.folder.to_string());
        if let Some((watches, current)) = self.as_mut().rust_mut().watches.as_mut() {
            if let Some(old) = current.take() {
                watches.remove(old).ok();
            }
            let mask = WatchMask::CREATE
                | WatchMask::DELETE
                | WatchMask::MOVED_FROM
                | WatchMask::MOVED_TO
                | WatchMask::CLOSE_WRITE
                | WatchMask::ATTRIB;
            *current = watches.add(&folder, mask).ok();
        }
        self.reload();
    }

    fn reload(mut self: Pin<&mut Self>) {
        let folder = PathBuf::from(self.folder.to_string());
        let entries = if folder.as_os_str().is_empty() {
            Vec::new()
        } else {
            list(&folder, &self.sort.to_string())
        };
        let count = i32::try_from(entries.len()).unwrap_or(i32::MAX);
        let changed = count != self.count;
        self.as_mut().begin_reset_model();
        let mut rust = self.as_mut().rust_mut();
        rust.entries = entries;
        rust.count = count;
        self.as_mut().end_reset_model();
        if changed {
            self.count_changed();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{list, valid_name};

    #[test]
    fn folders_come_first_then_the_chosen_order() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.txt"), "12345").unwrap();
        std::fs::write(dir.path().join("A.txt"), "1").unwrap();
        std::fs::create_dir(dir.path().join("z")).unwrap();
        std::fs::write(dir.path().join(".hidden"), "").unwrap();
        let names =
            |sort| -> Vec<String> { list(dir.path(), sort).into_iter().map(|e| e.name).collect() };
        assert_eq!(names("name"), ["z", "A.txt", "b.txt"]);
        assert_eq!(names("size"), ["z", "b.txt", "A.txt"]);
    }

    #[test]
    fn names_stay_in_their_folder() {
        assert!(valid_name("Report 2026.pdf"));
        assert!(!valid_name(""));
        assert!(!valid_name(".."));
        assert!(!valid_name("../etc/passwd"));
        assert!(!valid_name("a/b"));
    }
}
