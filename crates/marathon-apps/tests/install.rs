//! Installing over an app, and removing one, never leaves it half there.
#![allow(clippy::unwrap_used, reason = "tests")]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use marathon_apps::{apps, install, paths};

const ID: &str = "org.example.atomic";

fn package(root: &Path, version: &str) -> PathBuf {
    let dir = root.join(format!("src-{version}"));
    fs::create_dir_all(&dir).unwrap();
    let manifest = serde_json::json!({
        "manifestVersion": 1,
        "id": ID,
        "name": "Atomic",
        "version": version,
        "entryPoint": "Main.qml",
        "permissions": [],
        "dataLifecycle": { "appData": "remove", "cache": "remove" }
    });
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("Main.qml"), format!("// {version}\n")).unwrap();
    dir
}

fn installed_version() -> Option<String> {
    let receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(paths::receipt(ID)).ok()?).ok()?;
    let files = fs::read_to_string(paths::files_dir(ID).join("Main.qml")).ok()?;
    let version = receipt["version"].as_str()?.to_owned();
    (files == format!("// {version}\n")).then_some(version)
}

fn leftovers(mark: &str) -> usize {
    fs::read_dir(paths::user_installs())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(mark))
        .count()
}

#[test]
fn installs_and_removals_are_whole() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: the only test in this binary, before any other thread.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", home.path().join("data"));
        std::env::set_var("XDG_CACHE_HOME", home.path().join("cache"));
        std::env::set_var("XDG_CONFIG_HOME", home.path().join("config"));
        std::env::set_var("MARATHON_ALLOW_UNSIGNED", "1");
    }
    let src = home.path().join("src");

    install::install_directory(&package(&src, "1.0.0"), &[]).unwrap();
    assert_eq!(installed_version().as_deref(), Some("1.0.0"));

    // An update that can't be copied leaves the installed version as it was.
    let broken = package(&src, "2.0.0-broken");
    symlink(home.path().join("nowhere"), broken.join("missing.qml")).unwrap();
    assert!(install::install_directory(&broken, &[]).is_err());
    assert_eq!(installed_version().as_deref(), Some("1.0.0"));
    assert_eq!(leftovers(".new-"), 0);

    // An update lands whole; the version it replaced waits for the boot.
    install::install_directory(&package(&src, "2.0.0"), &[]).unwrap();
    assert_eq!(installed_version().as_deref(), Some("2.0.0"));
    assert_eq!(leftovers(".old-"), 1);
    let found: Vec<String> = apps::scan()
        .into_iter()
        .filter(|a| a.id.contains("atomic"))
        .map(|a| a.id)
        .collect();
    assert_eq!(found, [ID]);
    install::finish_interrupted();
    assert_eq!(leftovers(".old-"), 0);
    assert_eq!(installed_version().as_deref(), Some("2.0.0"));

    // An uninstall cut short after recording itself finishes at boot.
    fs::create_dir_all(paths::data_dir(ID)).unwrap();
    fs::write(
        paths::user_installs().join(format!(".{ID}.uninstall")),
        "drop",
    )
    .unwrap();
    install::finish_interrupted();
    assert!(!paths::install_dir(ID).exists());
    assert!(!paths::data_dir(ID).exists());
    assert_eq!(leftovers(".uninstall"), 0);

    // One cut short before a reinstall goes first, not after it.
    fs::write(
        paths::user_installs().join(format!(".{ID}.uninstall")),
        "drop",
    )
    .unwrap();
    install::install_directory(&package(&src, "3.0.0"), &[]).unwrap();
    install::finish_interrupted();
    assert_eq!(installed_version().as_deref(), Some("3.0.0"));

    assert!(install::uninstall(ID).unwrap());
    assert!(!paths::install_dir(ID).exists());
    assert_eq!(leftovers(".uninstall"), 0);
}
