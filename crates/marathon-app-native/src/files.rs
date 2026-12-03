//! `MarathonOS.Files`: `FolderModel`, one folder's entries for the Files app,
//! folders first, sorted by name, date or size, followed as they change
//! (inotify); and what Files does to them: rename, delete, new folder, a text
//! preview, ejecting a drive. `FileTransfer` copies and moves, with progress.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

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
        /// The start of the text file at `path`: {text, truncated}, or
        /// {error} when it is not text.
        #[qinvokable]
        #[cxx_name = "readText"]
        fn read_text(self: &FolderModel, path: &QString) -> QMap_QString_QVariant;
        /// Unmounts the drive mounted at `path`; `ejected` follows.
        #[qinvokable]
        fn eject(self: Pin<&mut FolderModel>, path: &QString);
        /// The drive at `path` is safe to remove, or why not ("" when it is).
        #[qsignal]
        fn ejected(self: Pin<&mut FolderModel>, path: QString, error: QString);

        #[qobject]
        #[qproperty(bool, busy, READ, NOTIFY)]
        /// From 0 to 1, by bytes.
        #[qproperty(f64, progress, READ, NOTIFY)]
        /// The file being copied now.
        #[qproperty(QString, current, READ, NOTIFY)]
        type FileTransfer = super::FileTransferRust;

        /// Copies (or moves) `paths` into `folder`; "" or why not.
        #[qinvokable]
        fn start(
            self: Pin<&mut FileTransfer>,
            paths: &QStringList,
            folder: &QString,
            moving: bool,
        ) -> QString;
        /// Stops after the current file, which is removed.
        #[qinvokable]
        fn cancel(self: &FileTransfer);
        /// "" when everything arrived, "cancelled", or why not.
        #[qsignal]
        fn finished(self: Pin<&mut FileTransfer>, error: QString);
    }

    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    impl cxx_qt::Initialize for FolderModel {}
    impl cxx_qt::Threading for FolderModel {}
    impl cxx_qt::Threading for FileTransfer {}
}

use qobject::{FileTransfer, FolderModel};

const STORAGE: crate::shell::Service = crate::shell::Service::shell("Storage");
/// How much of a text file the preview shows.
const PREVIEW_BYTES: usize = 256 * 1024;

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
            .map_or_default(|n| n.to_string_lossy().into_owned()),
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

/// The start of a text file, and whether there is more; not text is an error.
fn preview(path: &Path) -> Result<(String, bool), String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(PREVIEW_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    let truncated = bytes.len() > PREVIEW_BYTES;
    bytes.truncate(PREVIEW_BYTES);
    if bytes.contains(&0) {
        return Err("not text".to_owned());
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        // Cut inside a character at the preview's end.
        Err(e) if truncated && e.error_len().is_none() => {
            std::str::from_utf8(&bytes[..e.valid_up_to()]).map_err(|e| e.to_string())?
        }
        Err(_) => return Err("not text".to_owned()),
    };
    Ok((text.to_owned(), truncated))
}

/// `name`, or "name (2).ext" and on, so nothing in `folder` is replaced.
fn free_name(folder: &Path, name: &std::ffi::OsStr) -> PathBuf {
    let first = folder.join(name);
    if first.symlink_metadata().is_err() {
        return first;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map_or_default(|s| s.to_string_lossy().into_owned());
    let ext = path
        .extension()
        .map_or_default(|e| format!(".{}", e.to_string_lossy()));
    (2..=9999)
        .map(|n| folder.join(format!("{stem} ({n}){ext}")))
        .find(|p| p.symlink_metadata().is_err())
        .unwrap_or(first)
}

fn bytes_in(path: &Path) -> u64 {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() => std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| bytes_in(&e.path()))
            .sum(),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

const CANCELLED: &str = "cancelled";

/// `e`, saying which file it was about: the copy stops at it.
fn named(e: std::io::Error, path: &Path) -> std::io::Error {
    if e.to_string() == CANCELLED {
        return e;
    }
    let name = path
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    std::io::Error::new(e.kind(), format!("{name}: {e}"))
}

/// Tells the GUI how far a job is: the fraction done and the file now.
type Report = Box<dyn FnMut(f64, &str)>;

/// One copy or move, run off the GUI thread.
struct Job {
    cancel: Arc<AtomicBool>,
    total: u64,
    done: u64,
    reported: Instant,
    report: Report,
}

impl Job {
    fn copy_file(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
        let mut src = std::fs::File::open(from)?;
        let mut dst = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(to)?;
        let mut buffer = vec![0; 1 << 20];
        let copied = (|| loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(std::io::Error::other(CANCELLED));
            }
            let n = src.read(&mut buffer)?;
            if n == 0 {
                return dst.sync_all();
            }
            dst.write_all(&buffer[..n])?;
            self.done += n as u64;
            if self.reported.elapsed() > Duration::from_millis(100) {
                self.reported = Instant::now();
                #[allow(clippy::cast_precision_loss, reason = "a progress fraction")]
                let fraction = self.done as f64 / self.total.max(1) as f64;
                (self.report)(
                    fraction,
                    &from.file_name().map_or_default(|n| n.to_string_lossy()),
                );
            }
        })();
        if copied.is_err() {
            drop(dst);
            std::fs::remove_file(to).ok();
        } else if let Ok(m) = from.metadata() {
            std::fs::set_permissions(to, m.permissions()).ok();
        }
        copied
    }

    /// Copies `from` to `to`; an error names the file it stopped at.
    fn copy(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
        let meta = from.symlink_metadata().map_err(|e| named(e, from))?;
        if meta.is_symlink() {
            std::fs::read_link(from)
                .and_then(|target| std::os::unix::fs::symlink(target, to))
                .map_err(|e| named(e, from))
        } else if meta.is_dir() {
            std::fs::create_dir(to).map_err(|e| named(e, from))?;
            for e in std::fs::read_dir(from).map_err(|e| named(e, from))? {
                let e = e.map_err(|e| named(e, from))?;
                self.copy(&e.path(), &to.join(e.file_name()))?;
            }
            Ok(())
        } else {
            self.copy_file(from, to).map_err(|e| named(e, from))
        }
    }

    /// Renames where it can, else copies then removes the original.
    fn transfer(&mut self, from: &Path, to: &Path, moving: bool) -> std::io::Result<()> {
        if moving {
            match std::fs::rename(from, to) {
                Ok(()) => {
                    self.done += bytes_in(to);
                    return Ok(());
                }
                Err(e) if e.kind() != std::io::ErrorKind::CrossesDevices => {
                    return Err(e);
                }
                Err(_) => {}
            }
        }
        self.copy(from, to)?;
        if moving {
            if from.symlink_metadata()?.is_dir() {
                std::fs::remove_dir_all(from)?;
            } else {
                std::fs::remove_file(from)?;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct FileTransferRust {
    busy: bool,
    progress: f64,
    current: QString,
    cancel: Arc<AtomicBool>,
}

impl FileTransfer {
    fn start(
        mut self: Pin<&mut Self>,
        paths: &QStringList,
        folder: &QString,
        moving: bool,
    ) -> QString {
        if self.busy {
            return QString::from("busy");
        }
        let folder = PathBuf::from(folder.to_string());
        if !folder.is_dir() {
            return QString::from("not a folder");
        }
        let mut items = Vec::new();
        for path in &QList::<QString>::from(paths) {
            let from = PathBuf::from(path.to_string());
            let Some(name) = from.file_name() else {
                return QString::from("invalid name");
            };
            if folder.starts_with(&from) {
                return QString::from("a folder cannot go inside itself");
            }
            if moving && from.parent() == Some(folder.as_path()) {
                continue;
            }
            let to = free_name(&folder, name);
            items.push((from, to));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let qt = self.qt_thread();
        let first = items
            .first()
            .and_then(|(from, _)| from.file_name())
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let mut rust = self.as_mut().rust_mut();
        rust.cancel = Arc::clone(&cancel);
        rust.busy = true;
        rust.progress = 0.0;
        rust.current = QString::from(&first);
        self.as_mut().busy_changed();
        self.as_mut().progress_changed();
        self.as_mut().current_changed();
        std::thread::spawn(move || {
            let progress = qt.clone();
            let mut job = Job {
                cancel,
                total: items.iter().map(|(from, _)| bytes_in(from)).sum(),
                done: 0,
                reported: Instant::now(),
                report: Box::new(move |fraction, name| {
                    let name = QString::from(name);
                    progress
                        .queue(move |mut obj| {
                            obj.as_mut().rust_mut().progress = fraction;
                            obj.as_mut().rust_mut().current = name;
                            obj.as_mut().progress_changed();
                            obj.current_changed();
                        })
                        .ok();
                }),
            };
            let error = items
                .iter()
                .try_for_each(|(from, to)| job.transfer(from, to, moving))
                .err()
                .map_or_else(String::new, |e| e.to_string());
            qt.queue(move |mut obj| {
                obj.as_mut().rust_mut().busy = false;
                obj.as_mut().rust_mut().progress = 1.0;
                obj.as_mut().busy_changed();
                obj.as_mut().progress_changed();
                obj.finished(QString::from(&error));
            })
            .ok();
        });
        QString::default()
    }

    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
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
            2 => text(&url::Url::from_file_path(&e.path).map_or_default(String::from)),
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

    fn read_text(&self, path: &QString) -> QMap<QMapPair_QString_QVariant> {
        let mut out = QMap::<QMapPair_QString_QVariant>::default();
        match preview(Path::new(&path.to_string())) {
            Ok((text, truncated)) => {
                out.insert(QString::from("text"), QVariant::from(&QString::from(&text)));
                out.insert(QString::from("truncated"), QVariant::from(&truncated));
            }
            Err(e) => {
                out.insert(QString::from("error"), QVariant::from(&QString::from(&e)));
            }
        }
        out
    }

    fn eject(self: Pin<&mut Self>, path: &QString) {
        let (qt, path) = (self.qt_thread(), path.to_string());
        marathon_rt::io::spawn(async move {
            let error = STORAGE
                .reply("Eject", &(path.as_str(),))
                .await
                .err()
                .map_or_else(String::new, |e| match e {
                    zbus::Error::MethodError(_, Some(why), _) => why,
                    e => e.to_string(),
                });
            qt.queue(move |obj| obj.ejected(QString::from(&path), QString::from(&error)))
                .ok();
        });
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
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use super::{free_name, list, preview, valid_name, Job};

    fn job(cancel: bool) -> Job {
        Job {
            cancel: Arc::new(AtomicBool::new(cancel)),
            total: 1,
            done: 0,
            reported: Instant::now(),
            report: Box::new(|_, _| {}),
        }
    }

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

    #[test]
    fn a_paste_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "").unwrap();
        std::fs::write(dir.path().join("a (2).txt"), "").unwrap();
        assert_eq!(
            free_name(dir.path(), "b.txt".as_ref()),
            dir.path().join("b.txt")
        );
        assert_eq!(
            free_name(dir.path(), "a.txt".as_ref()),
            dir.path().join("a (3).txt")
        );
    }

    #[test]
    fn copies_a_folder_and_moves_it_away() {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let tree = from.path().join("tree");
        std::fs::create_dir_all(tree.join("sub")).unwrap();
        std::fs::write(tree.join("sub/x"), "hello").unwrap();
        job(false)
            .transfer(&tree, &to.path().join("copy"), false)
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(to.path().join("copy/sub/x")).unwrap(),
            "hello"
        );
        assert!(tree.exists());
        job(false)
            .transfer(&tree, &to.path().join("moved"), true)
            .unwrap();
        assert!(!tree.exists());
        assert_eq!(
            std::fs::read_to_string(to.path().join("moved/sub/x")).unwrap(),
            "hello"
        );
    }

    #[test]
    fn a_cancelled_copy_leaves_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("big"), vec![1; 4096]).unwrap();
        let mut job = job(true);
        assert!(job
            .transfer(&dir.path().join("big"), &dir.path().join("copy"), false)
            .is_err());
        assert!(!dir.path().join("copy").exists());
        job.cancel.store(false, Ordering::Relaxed);
        job.transfer(&dir.path().join("big"), &dir.path().join("copy"), false)
            .unwrap();
        assert_eq!(std::fs::read(dir.path().join("copy")).unwrap().len(), 4096);
    }

    #[test]
    fn a_copy_that_stops_says_at_which_file() {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let tree = from.path().join("tree");
        std::fs::create_dir(&tree).unwrap();
        std::os::unix::fs::symlink("x", tree.join("taken")).unwrap();
        std::fs::create_dir(to.path().join("copy")).unwrap();
        std::os::unix::fs::symlink("y", to.path().join("copy/taken")).unwrap();
        let e = job(false)
            .copy(&tree.join("taken"), &to.path().join("copy/taken"))
            .unwrap_err();
        assert!(e.to_string().starts_with("taken: "), "{e}");
    }

    #[test]
    fn previews_text_and_refuses_binary() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("t.conf"), "timeout 0\n").unwrap();
        std::fs::write(dir.path().join("b"), [0x7f, b'E', b'L', b'F', 0, 1]).unwrap();
        assert_eq!(
            preview(&dir.path().join("t.conf")).unwrap(),
            ("timeout 0\n".to_owned(), false)
        );
        assert!(preview(&dir.path().join("b")).is_err());
        let long = "é".repeat(super::PREVIEW_BYTES);
        std::fs::write(dir.path().join("long"), &long).unwrap();
        let (text, truncated) = preview(&dir.path().join("long")).unwrap();
        assert!(truncated);
        assert!(text.len() <= super::PREVIEW_BYTES && text.chars().all(|c| c == 'é'));
    }
}
