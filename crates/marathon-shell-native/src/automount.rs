//! Memory cards and USB drives mount as they arrive, as on any phone: udisks
//! mounts each filesystem it hints should be (`HintAuto`, removable media)
//! under /run/media/<user>, where Files and the apps with "storage" see it.

use std::collections::HashMap;

use futures_lite::StreamExt as _;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::names::InterfaceName;
use zbus::{OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value};

use crate::{io, log};

const UDISKS: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";

type Interfaces = HashMap<zbus::names::OwnedInterfaceName, HashMap<String, OwnedValue>>;

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Filesystem",
    default_service = "org.freedesktop.UDisks2"
)]
trait Filesystem {
    fn mount(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<String>;
}

pub(crate) fn start() {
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
