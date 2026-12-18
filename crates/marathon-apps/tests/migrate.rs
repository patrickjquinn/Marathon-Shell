//! A legacy install migration cut short is redone, not skipped.
#![allow(clippy::unwrap_used, reason = "tests")]

use std::fs;

use marathon_apps::{install, paths};

const ID: &str = "org.example.legacy";

#[test]
fn interrupted_migration_is_redone() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: the only test in this binary, before any other thread.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", home.path().join("data"));
        std::env::set_var("MARATHON_APPS_DIR", home.path().join("system"));
    }
    let legacy = paths::legacy_installs().join(ID);
    fs::create_dir_all(&legacy).unwrap();
    let manifest = serde_json::json!({"id": ID, "version": "1.0.0", "protected": true});
    fs::write(legacy.join("manifest.json"), manifest.to_string()).unwrap();
    fs::write(legacy.join("Main.qml"), "// legacy\n").unwrap();

    // A power cut mid-copy left a partial staging dir and no install.
    let staged = paths::user_installs().join(format!(".{ID}.new-migration"));
    fs::create_dir_all(staged.join("files")).unwrap();
    fs::write(staged.join("files/manifest.json"), "{").unwrap();

    assert_eq!(install::migrate_legacy_installs(), [ID]);
    assert!(!staged.exists());
    assert_eq!(
        fs::read_to_string(paths::files_dir(ID).join("Main.qml")).unwrap(),
        "// legacy\n"
    );
    let receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(paths::receipt(ID)).unwrap()).unwrap();
    assert_eq!(receipt["version"], "1.0.0");
    assert_eq!(receipt["migrated"], true);

    // A complete install is left alone.
    fs::write(legacy.join("Main.qml"), "// changed\n").unwrap();
    assert_eq!(install::migrate_legacy_installs(), Vec::<String>::new());
    assert_eq!(
        fs::read_to_string(paths::files_dir(ID).join("Main.qml")).unwrap(),
        "// legacy\n"
    );
}
