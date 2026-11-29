//! `PortalPermissions`: what Flatpak apps were allowed through
//! xdg-desktop-portal (the camera, location), as Settings lists and changes
//! them, read from and written to the portal's permission store, as GNOME
//! Settings does.

use std::collections::HashMap;

use cxx_qt::Threading;
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QVariant};

use marathon_rt::{io, log};

#[cxx_qt::bridge(namespace = "marathon::platform")]
pub mod qobject {
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        type PortalPermissions = super::PortalPermissionsRust;

        /// apps: [{appId, granted}]
        #[qsignal]
        fn loaded(self: Pin<&mut Self>, permission: &QString, apps: &QList_QVariant);

        /// `permission`: a Marathon permission name; only "camera" and
        /// "location" have a portal behind them.
        #[qinvokable]
        fn load(self: &PortalPermissions, permission: &QString);
        #[qinvokable]
        #[cxx_name = "setPermission"]
        fn set_permission(
            self: &PortalPermissions,
            app_id: &QString,
            permission: &QString,
            granted: bool,
        );
    }

    impl cxx_qt::Threading for PortalPermissions {}
}

use qobject::PortalPermissions;

#[derive(Default)]
pub struct PortalPermissionsRust;

/// The permission store's table and id for a permission, and the entries
/// the portal reads as allowed and refused.
struct Entry {
    table: &'static str,
    id: &'static str,
    allowed: &'static [&'static str],
    refused: &'static [&'static str],
}

fn entry(permission: &str) -> Option<Entry> {
    match permission {
        "camera" => Some(Entry {
            table: "devices",
            id: "camera",
            allowed: &["yes"],
            refused: &["no"],
        }),
        // An accuracy, and when it was last used.
        "location" => Some(Entry {
            table: "location",
            id: "location",
            allowed: &["EXACT", "0"],
            refused: &["NONE", "0"],
        }),
        _ => None,
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.impl.portal.PermissionStore",
    default_service = "org.freedesktop.impl.portal.PermissionStore",
    default_path = "/org/freedesktop/impl/portal/PermissionStore"
)]
trait PermissionStore {
    fn lookup(
        &self,
        table: &str,
        id: &str,
    ) -> zbus::Result<(HashMap<String, Vec<String>>, zbus::OwnedVariant)>;
    fn set_permission(
        &self,
        table: &str,
        create: bool,
        id: &str,
        app: &str,
        permissions: &[&str],
    ) -> zbus::Result<()>;
}

async fn store() -> zbus::Result<PermissionStoreProxy<'static>> {
    PermissionStoreProxy::new(&io::session_bus().await?).await
}

/// Every app with an answer stored, and whether it is allowed. The portal
/// asks for the camera with "yes"/"no" and keeps location as an accuracy.
async fn stored(e: &Entry) -> Vec<(String, bool)> {
    // No table until the portal first asked.
    let Ok((apps, _)) = async { store().await?.lookup(e.table, e.id).await }.await else {
        return Vec::new();
    };
    let mut apps: Vec<(String, bool)> = apps
        .into_iter()
        .filter(|(app, _)| !app.is_empty())
        .map(|(app, values)| {
            let first = values.first().map_or_default(String::as_str);
            (app, first != e.refused[0] && first != "ask")
        })
        .collect();
    apps.sort();
    apps
}

impl PortalPermissions {
    fn load(&self, permission: &QString) {
        let (qt, permission) = (self.qt_thread(), permission.to_string());
        let Some(e) = entry(&permission) else {
            qt.queue(move |obj| obj.loaded(&QString::from(&permission), &QList::default()))
                .ok();
            return;
        };
        io::spawn(async move {
            let apps = stored(&e).await;
            qt.queue(move |obj| {
                let mut list = QList::<QVariant>::default();
                for (app, granted) in &apps {
                    let mut map = QMap::<QMapPair_QString_QVariant>::default();
                    map.insert(QString::from("appId"), QVariant::from(&QString::from(app)));
                    map.insert(QString::from("granted"), QVariant::from(granted));
                    list.append(QVariant::from(&map));
                }
                obj.loaded(&QString::from(&permission), &list);
            })
            .ok();
        });
    }

    fn set_permission(&self, app_id: &QString, permission: &QString, granted: bool) {
        let (qt, app, permission) = (self.qt_thread(), app_id.to_string(), permission.to_string());
        let Some(e) = entry(&permission) else { return };
        io::spawn(async move {
            let values = if granted { e.allowed } else { e.refused };
            let set = async {
                store()
                    .await?
                    .set_permission(e.table, true, e.id, &app, values)
                    .await
            };
            if let Err(err) = set.await {
                log::warn(
                    "portal-permissions",
                    format_args!("{app} {permission}: {err}"),
                );
            }
            qt.queue(move |obj| obj.load(&QString::from(&permission)))
                .ok();
        });
    }
}
