// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

//! The store handler (`marathon-store-handler`), which installs, updates and
//! removes apps: Reef asks it through `marathon-store://` links and reads
//! the files it keeps in `$XDG_RUNTIME_DIR/marathon-store-state`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use reef_backend::catalogue::{Install, Origin, Package};
use reef_backend::sources;
use reef_backend::sources::AndroidDevice;
use reef_backend::store::PackageVersion;
use serde_json::Value;

/// One app's running or finished operation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Job {
    /// `pending`, `installing`, `removing`, `cancelling`, `done`,
    /// `removed` or `failed`.
    pub state: String,
    /// -1 while unknown.
    pub percent: i32,
    pub error: String,
    /// When Reef asked for it, until the handler's own progress file
    /// appears (a request the handler never took expires).
    pub requested: Option<std::time::Instant>,
}

/// How long Reef shows a request the handler has not reported on.
const REQUEST_EXPIRES: std::time::Duration = std::time::Duration::from_secs(10);

impl Job {
    pub fn running(&self) -> bool {
        matches!(
            self.state.as_str(),
            "pending" | "installing" | "removing" | "cancelling"
        )
    }
}

/// What is installed and running, from the handler's small files (read on
/// every poll; the catalogues are read by [`sources`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub installed: Vec<PackageVersion>,
    pub updates: Vec<PackageVersion>,
    /// By the handler's app id.
    pub jobs: BTreeMap<String, Job>,
    /// `installed.json` as listed (names and icons of installed apps).
    listing: Value,
    /// This phone's Android, once Deckard has said (`android-device.json`).
    pub device: Option<AndroidDevice>,
    /// The store's settings (`settings.json`).
    pub settings: Settings,
}

/// The store's settings, kept by the handler.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the handler's settings.json, one switch each"
)]
pub struct Settings {
    pub flathub: bool,
    pub fdroid: bool,
    /// Show F-Droid apps that have anti-features.
    pub anti_features: bool,
    pub auto_update: bool,
    pub update_on_metered: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            flathub: true,
            fdroid: true,
            anti_features: true,
            auto_update: true,
            update_on_metered: false,
        }
    }
}

impl Settings {
    /// A setting by the handler's name for it (`autoUpdate`).
    pub fn get(&self, key: &str) -> Option<bool> {
        match key {
            "flathub" => Some(self.flathub),
            "fdroid" => Some(self.fdroid),
            "antiFeatures" => Some(self.anti_features),
            "autoUpdate" => Some(self.auto_update),
            "updateOnMetered" => Some(self.update_on_metered),
            _ => None,
        }
    }

    /// Sets one by the handler's name for it; false for an unknown name.
    pub fn set(&mut self, key: &str, on: bool) -> bool {
        let field = match key {
            "flathub" => &mut self.flathub,
            "fdroid" => &mut self.fdroid,
            "antiFeatures" => &mut self.anti_features,
            "autoUpdate" => &mut self.auto_update,
            "updateOnMetered" => &mut self.update_on_metered,
            _ => return false,
        };
        *field = on;
        true
    }

    /// Whether the store shows a row from the handler's catalogues.
    fn shows(&self, package: &Package) -> bool {
        match package.origin {
            Origin::Flathub => self.flathub,
            Origin::Fdroid => {
                self.fdroid
                    && (self.anti_features
                        || package
                            .android
                            .as_ref()
                            .is_none_or(|a| a.anti_features.is_empty()))
            }
            Origin::Reef => true,
        }
    }
}

impl Status {
    pub fn running(&self) -> bool {
        self.jobs.values().any(Job::running)
    }

    /// The installed apps' ids: what an installed-only row depends on.
    pub fn installed_ids(&self) -> Vec<String> {
        self.installed.iter().map(|p| p.name.clone()).collect()
    }

    /// Keeps Reef's own requests the handler has not reported on yet, so a
    /// row does not flick back to Install before its progress arrives.
    pub fn keep_requests(&mut self, previous: &Status) {
        for (id, job) in &previous.jobs {
            let fresh = job
                .requested
                .is_some_and(|at| at.elapsed() < REQUEST_EXPIRES);
            if fresh && !self.jobs.contains_key(id) {
                self.jobs.insert(id.clone(), job.clone());
            }
        }
    }
}

pub fn state_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("marathon-store-state"))
}

fn json(dir: &Path, name: &str) -> Value {
    fs::read(dir.join(name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Flathub's and F-Droid's apps as the handler keeps them.
pub fn sources(dir: &Path) -> Vec<Package> {
    let mut packages = sources::flathub(&fs::read(dir.join("flathub.json")).unwrap_or_default());
    packages.extend(sources::fdroid(
        &fs::read(dir.join("fdroid.json")).unwrap_or_default(),
    ));
    packages
}

/// When the catalogue files last changed: [`sources`] is read again when
/// this does.
pub fn sources_stamp(dir: &Path) -> u64 {
    ["flathub.json", "fdroid.json"]
        .iter()
        .filter_map(|f| fs::metadata(dir.join(f)).and_then(|m| m.modified()).ok())
        .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .sum()
}

/// The `sources` the settings show, and every installed app, to update or
/// remove whatever the settings hide.
pub fn with_installed(sources: &[Package], status: &Status) -> Vec<Package> {
    let installed = |name: &str| status.installed.iter().any(|p| p.name == name);
    let mut all: Vec<Package> = sources
        .iter()
        .filter(|p| status.settings.shows(p) || installed(&p.name))
        .cloned()
        .collect();
    for a in status.listing["installed"].as_array().into_iter().flatten() {
        let Some(id) = a["app_id"].as_str() else {
            continue;
        };
        match all.iter_mut().find(|p| p.name == id) {
            // The installed size, where the catalogue has none (Flathub's).
            Some(p) => p.size = p.size.or_else(|| a["size"].as_u64()),
            None if !sources.iter().any(|p| p.name == id) => all.push(installed_only(id, a)),
            None => {}
        }
    }
    all
}

/// Reads the handler's status; anything missing reads as empty.
pub fn status(dir: &Path) -> Status {
    let listed = json(dir, "installed.json");
    let installed: Vec<PackageVersion> = listed["installed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(PackageVersion {
                name: a["app_id"].as_str()?.to_owned(),
                version: a["version"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect();
    let updates = json(dir, "updates.json")["updates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|u| {
            Some(PackageVersion {
                name: u["app_id"].as_str()?.to_owned(),
                version: String::new(),
            })
        })
        .collect();
    let jobs = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let id = name
                .strip_prefix("install-progress-")?
                .strip_suffix(".json")?
                .to_owned();
            let record = json(dir, &name);
            let job = Job {
                state: record["state"].as_str()?.to_owned(),
                percent: record["percent"]
                    .as_i64()
                    .and_then(|p| i32::try_from(p).ok())
                    .unwrap_or(-1),
                error: record["error"].as_str().unwrap_or_default().to_owned(),
                requested: None,
            };
            Some((id, job))
        })
        .collect();
    Status {
        installed,
        updates,
        jobs,
        listing: listed,
        device: serde_json::from_value(json(dir, "android-device.json"))
            .ok()
            .filter(|d: &AndroidDevice| d.sdk > 0),
        settings: serde_json::from_value(json(dir, "settings.json")).unwrap_or_default(),
    }
}

fn installed_only(id: &str, listed: &Value) -> Package {
    let (origin, install) = match id.strip_prefix("android:") {
        Some(package) => (
            Origin::Fdroid,
            Install::Android {
                package: package.to_owned(),
                store: "fdroid".into(),
            },
        ),
        None => (
            Origin::Flathub,
            Install::Flatpak {
                remote: "flathub".into(),
                reference: id.to_owned(),
            },
        ),
    };
    let title = listed["name"]
        .as_str()
        .filter(|n| !n.is_empty())
        .unwrap_or(id);
    let mut p = sources::blank(id, title.to_owned(), origin);
    listed["version"]
        .as_str()
        .unwrap_or_default()
        .clone_into(&mut p.version);
    p.icon = listed["icon"]
        .as_str()
        .and_then(|i| i.strip_prefix("file://"))
        .map(str::to_owned);
    p.install = Some(install);
    p.size = listed["size"].as_u64();
    p
}

/// Asks the handler for `verb` on the app it knows as `id`
/// (`marathon-store://<verb>/<id>?name=<title>`).
pub fn request(verb: &str, id: &str, title: &str) -> std::io::Result<()> {
    let mut url = format!("marathon-store://{verb}/{id}");
    if !title.is_empty() && verb != "uninstall" {
        url.push_str("?name=");
        url.push_str(&encode(title));
    }
    spawn(&url)
}

// Run directly, as the shell does: xdg-open has no handler for the scheme on
// Marathon. Reaped off the GUI thread.
fn spawn(url: &str) -> std::io::Result<()> {
    let mut child = Command::new(HANDLER).arg(url).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

const HANDLER: &str = "/usr/bin/marathon-store-handler";

/// How long Android may take to read an APK.
const INSPECT_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// What the APK at `path` is, as Android reads it: the handler's
/// apk-inspect.json, which it writes from its own unit after it returns.
/// Blocks until then; call it off the GUI thread.
pub fn inspect_apk(path: &str) -> std::io::Result<Value> {
    let dir = state_dir().ok_or_else(|| std::io::Error::other("no XDG_RUNTIME_DIR"))?;
    let asked = crate::jobs::unix_now();
    let status = Command::new(HANDLER)
        .arg(format!("marathon-store://apk-inspect/{}", encode(path)))
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other(format!("apk-inspect {status}")));
    }
    let deadline = std::time::Instant::now() + INSPECT_WAIT;
    loop {
        let record = json(&dir, "apk-inspect.json");
        if record["path"].as_str() == Some(path) && record["ts"].as_i64() >= Some(asked) {
            return Ok(record);
        }
        if std::time::Instant::now() >= deadline {
            return Err(std::io::Error::other("Android didn't read the app in time"));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Installs the APK at `path`, which Android read as `package`; its job is
/// `android:<package>`.
pub fn install_apk(path: &str, package: &str, title: &str) -> std::io::Result<()> {
    spawn(&apk_install_url(path, package, title))
}

fn apk_install_url(path: &str, package: &str, title: &str) -> String {
    format!(
        "marathon-store://apk-install/{}?pkg={}&name={}",
        encode(path),
        encode(package),
        encode(title)
    )
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The `open` link's id: Deckard's app id for an Android app.
pub fn open_id(handler_id: &str) -> String {
    handler_id.strip_prefix("android:").map_or_else(
        || handler_id.to_owned(),
        |package| format!("deckard.{package}"),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn reads_installed_updates_and_jobs() {
        let dir =
            std::env::temp_dir().join(format!("shipwright-reef-handler-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let d = dir.as_path();
        fs::write(
            d.join("installed.json"),
            r#"{"installed":[{"app_id":"org.example.Notes","name":"Notes","version":"2",
                "icon":"file:///icons/notes.svg","size":1536000}]}"#,
        )
        .unwrap();
        fs::write(
            d.join("updates.json"),
            r#"{"updates":[{"app_id":"org.example.Notes"}]}"#,
        )
        .unwrap();
        fs::write(
            d.join("install-progress-android:org.example.todo.json"),
            r#"{"state":"installing","percent":40}"#,
        )
        .unwrap();
        let status = status(d);
        assert_eq!(status.installed[0].name, "org.example.Notes");
        assert_eq!(status.updates[0].name, "org.example.Notes");
        let job = &status.jobs["android:org.example.todo"];
        assert!(job.running() && job.percent == 40 && status.running());
        let all = with_installed(&sources(d), &status);
        let notes = &all[0];
        assert_eq!(notes.title, "Notes");
        assert_eq!(notes.icon.as_deref(), Some("/icons/notes.svg"));
        assert_eq!(notes.origin, Origin::Flathub);
        assert_eq!(notes.size, Some(1_536_000));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn an_apk_install_names_its_file_and_package() {
        assert_eq!(
            apk_install_url("/home/user/Downloads/F Droid.apk", "org.fdroid.fdroid", "F-Droid"),
            "marathon-store://apk-install/%2Fhome%2Fuser%2FDownloads%2FF%20Droid.apk?pkg=org.fdroid.fdroid&name=F-Droid"
        );
    }

    #[test]
    fn links_name_the_app() {
        assert_eq!(encode("Notes & more"), "Notes%20%26%20more");
        assert_eq!(
            open_id("android:org.example.todo"),
            "deckard.org.example.todo"
        );
        assert_eq!(open_id("org.example.Notes"), "org.example.Notes");
    }
}
