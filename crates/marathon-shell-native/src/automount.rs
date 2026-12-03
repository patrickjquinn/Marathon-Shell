//! Memory cards and USB drives mount as they arrive, as on any phone: udisks
//! mounts each filesystem it hints should be (`HintAuto`, removable media)
//! under /run/media/<user>, where Files and the apps with "storage" see it.
//! `Storage1.Eject` unmounts a drive again so it is safe to remove.

use std::collections::HashMap;

use futures_lite::StreamExt as _;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::message::Header;
use zbus::names::InterfaceName;
use zbus::{fdo, interface, OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value};

use crate::{io, ipc, log};

const UDISKS: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
/// Where udisks mounts removable storage; nothing else is ejected.
const MEDIA: &str = "/run/media/";

type Interfaces = HashMap<zbus::names::OwnedInterfaceName, HashMap<String, OwnedValue>>;

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Filesystem",
    default_service = "org.freedesktop.UDisks2"
)]
trait Filesystem {
    fn mount(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<String>;
    fn unmount(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Drive",
    default_service = "org.freedesktop.UDisks2"
)]
trait Drive {
    fn power_off(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

#[derive(Clone)]
struct Storage1;

/// Removable storage for Files and the apps with "storage".
#[interface(name = "org.marathonos.Shell.Storage1")]
impl Storage1 {
    /// Unmounts every filesystem on the drive mounted at `mount_point` and
    /// powers the drive off where it can, so it is safe to remove.
    async fn eject(&self, #[zbus(header)] h: Header<'_>, mount_point: String) -> fdo::Result<()> {
        ipc::admit(&h, "Storage", &["storage"]).await?;
        eject(&mount_point)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }
}

pub(crate) fn start() {
    ipc::export("Storage", Storage1);
    io::spawn(async {
        if let Err(e) = run().await {
            log::warn("automount", e);
        }
    });
}

async fn run() -> zbus::Result<()> {
    let bus = io::system_bus().await?;
    let manager = ObjectManagerProxy::builder(&bus)
        .destination(UDISKS)
        .path("/org/freedesktop/UDisks2")
        .build()
        .await?;
    let mut added = manager.receive_interfaces_added().await?;
    for (path, interfaces) in manager.get_managed_objects().await? {
        mount(&bus, path, &interfaces).await;
    }
    while let Some(signal) = added.next().await {
        let Ok(args) = signal.args() else { continue };
        let path = OwnedObjectPath::from(args.object_path().to_owned());
        // A filesystem's Block interface may come before its Filesystem one.
        let Ok(all) = PropertiesProxy::builder(&bus)
            .destination(UDISKS)
            .path(path.clone())
            .build()
            .await
        else {
            continue;
        };
        let mut interfaces = Interfaces::new();
        for name in [BLOCK, FILESYSTEM] {
            let interface = InterfaceName::from_static_str_unchecked(name);
            if let Ok(props) = all.get_all(interface.clone()).await {
                interfaces.insert(interface.into(), props);
            }
        }
        mount(&bus, path, &interfaces).await;
    }
    Ok(())
}

/// Mounts the filesystem at `path` if udisks hints it should be and it is
/// not mounted yet.
async fn mount(bus: &zbus::Connection, path: OwnedObjectPath, interfaces: &Interfaces) {
    let get = |interface: &str, key: &str| {
        interfaces
            .iter()
            .find(|(name, _)| name.as_str() == interface)
            .and_then(|(_, props)| props.get(key))
    };
    let flag = |key: &str| get(BLOCK, key).and_then(|v| bool::try_from(v).ok()) == Some(true);
    let mounted = get(FILESYSTEM, "MountPoints")
        .and_then(|v| Vec::<Vec<u8>>::try_from(v.try_clone().ok()?).ok())
        .map(|points| !points.is_empty());
    if mounted != Some(false) || !flag("HintAuto") || flag("HintIgnore") || flag("HintSystem") {
        return;
    }
    let mounted = async {
        FilesystemProxy::builder(bus)
            .path(path.clone())
            .build()
            .await?
            .mount(HashMap::new())
            .await
    };
    if let Err(e) = mounted.await {
        log::warn("automount", format_args!("{}: {e}", path.as_str()));
    }
}

fn property<'a>(interfaces: &'a Interfaces, interface: &str, key: &str) -> Option<&'a OwnedValue> {
    interfaces
        .iter()
        .find(|(name, _)| name.as_str() == interface)
        .and_then(|(_, props)| props.get(key))
}

/// A filesystem's mount points, without udisks' trailing NULs.
fn mount_points(interfaces: &Interfaces) -> Vec<String> {
    property(interfaces, FILESYSTEM, "MountPoints")
        .and_then(|v| Vec::<Vec<u8>>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|p| String::from_utf8_lossy(p.strip_suffix(&[0]).unwrap_or(&p)).into_owned())
        .collect()
}

fn drive_of(interfaces: &Interfaces) -> Option<OwnedObjectPath> {
    property(interfaces, BLOCK, "Drive")
        .and_then(|v| OwnedObjectPath::try_from(v.try_clone().ok()?).ok())
        .filter(|d| d.as_str() != "/")
}

async fn eject(mount_point: &str) -> zbus::Result<()> {
    if !mount_point.starts_with(MEDIA) {
        return Err(zbus::Error::Failure("not removable storage".to_owned()));
    }
    let bus = io::system_bus().await?;
    let objects = ObjectManagerProxy::builder(&bus)
        .destination(UDISKS)
        .path("/org/freedesktop/UDisks2")
        .build()
        .await?
        .get_managed_objects()
        .await?;
    let drive = objects
        .values()
        .find(|i| mount_points(i).iter().any(|p| p == mount_point))
        .and_then(drive_of)
        .ok_or_else(|| zbus::Error::Failure("not mounted".to_owned()))?;
    for (path, interfaces) in &objects {
        if drive_of(interfaces).as_ref() == Some(&drive) && !mount_points(interfaces).is_empty() {
            FilesystemProxy::builder(&bus)
                .path(path.clone())
                .build()
                .await?
                .unmount(HashMap::new())
                .await?;
        }
    }
    let can_power_off = objects
        .get(&drive)
        .and_then(|i| property(i, DRIVE, "CanPowerOff"))
        .and_then(|v| bool::try_from(v).ok())
        == Some(true);
    if can_power_off {
        DriveProxy::builder(&bus)
            .path(drive)
            .build()
            .await?
            .power_off(HashMap::new())
            .await?;
    }
    Ok(())
}
