//! `Flashlight`: the torch LED under `/sys/class/leds`, written on the I/O
//! thread: a flash driver can sit behind I2C. Camera apps light it over D-Bus
//! (`Flashlight1`) for a photo's flash and a video's light.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use cxx_qt::{CxxQtType, Threading};
use zbus::message::Header;
use zbus::{fdo, interface};

use crate::{io, ipc, log};

#[cxx_qt::bridge]
pub mod qobject {
    extern "RustQt" {
        #[qobject]
        #[qproperty(bool, available, READ, CONSTANT)]
        #[qproperty(bool, enabled, READ, NOTIFY)]
        type Flashlight = super::FlashlightRust;

        /// Whether the torch is on now.
        #[qinvokable]
        fn toggle(self: Pin<&mut Flashlight>) -> bool;
    }

    impl cxx_qt::Threading for Flashlight {}
    impl cxx_qt::Initialize for Flashlight {}
}

use qobject::Flashlight;

static AVAILABLE: AtomicBool = AtomicBool::new(false);

/// Whether there is a torch, from any thread.
pub(crate) fn available() -> bool {
    AVAILABLE.load(Ordering::Relaxed)
}

#[derive(Default)]
pub struct FlashlightRust {
    available: bool,
    enabled: bool,
    led: Option<(PathBuf, i32)>,
}

impl cxx_qt::Initialize for Flashlight {
    fn initialize(mut self: Pin<&mut Self>) {
        let led = find_led(Path::new("/sys/class/leds"));
        let mut rust = self.as_mut().rust_mut();
        rust.available = led.is_some();
        AVAILABLE.store(rust.available, Ordering::Relaxed);
        rust.led = led;
        // Android's torch follows the shell's (Deckard's camera HAL).
        self.as_mut()
            .on_enabled_changed(|obj| ipc::signal("Flashlight", "TorchChanged", (obj.enabled,)))
            .release();
        ipc::export(
            "Flashlight",
            Flashlight1 {
                qt: self.qt_thread(),
            },
        );
    }
}

impl Flashlight {
    fn toggle(self: Pin<&mut Self>) -> bool {
        let on = !self.enabled;
        self.light(on)
    }

    /// Whether the torch is on now.
    fn light(mut self: Pin<&mut Self>, on: bool) -> bool {
        let Some((dir, max)) = self.led.clone() else {
            return false;
        };
        if on == self.enabled {
            return on;
        }
        let qt = self.qt_thread();
        io::spawn(async move {
            let level = if on { max.min(255) } else { 0 };
            if let Err(e) =
                blocking::unblock(move || std::fs::write(dir.join("brightness"), level.to_string()))
                    .await
            {
                log::warn("flashlight", e);
                qt.queue(move |mut obj| set!(obj, enabled, enabled_changed, !on))
                    .ok();
            }
        });
        set!(self, enabled, enabled_changed, on);
        on
    }
}

#[derive(Clone)]
struct Flashlight1 {
    qt: cxx_qt::CxxQtThread<Flashlight>,
}

/// The torch for camera apps: a photo's flash and a video's light.
#[interface(name = "org.marathonos.Shell.Flashlight1")]
impl Flashlight1 {
    async fn is_available(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        ipc::admit(&h, "Flashlight", &["camera"]).await?;
        Ok(available())
    }

    /// Whether the torch is on now; `TorchChanged` follows it.
    async fn is_on(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        ipc::admit(&h, "Flashlight", &["camera"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.enabled).await
    }

    /// Whether the torch is on after the call.
    async fn set_torch(&self, #[zbus(header)] h: Header<'_>, on: bool) -> fdo::Result<bool> {
        ipc::admit(&h, "Flashlight", &["camera"]).await?;
        ipc::on_gui(&self.qt, move |obj| obj.light(on)).await
    }
}

/// The torch's directory and `max_brightness`.
fn find_led(root: &Path) -> Option<(PathBuf, i32)> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let name = names.into_iter().find(|n| {
        let n = n.to_lowercase();
        n.contains("torch") || n.contains("flash") || (n.contains("camera") && n.contains("led"))
    })?;
    let dir = root.join(name);
    if !dir.join("brightness").exists() {
        return None;
    }
    let max = io::read(dir.join("max_brightness"))
        .filter(|m| *m > 0)
        .unwrap_or(255);
    Some((dir, max))
}

#[cfg(test)]
mod tests {
    #[allow(clippy::unwrap_used, reason = "tests")]
    #[test]
    fn the_torch_is_the_flash_led_not_the_first() {
        let root = tempfile::tempdir().unwrap();
        for (name, max) in [("green:status", "1"), ("white:flash", "15")] {
            let dir = root.path().join(name);
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("brightness"), "0").unwrap();
            std::fs::write(dir.join("max_brightness"), max).unwrap();
        }
        assert_eq!(
            super::find_led(root.path()),
            Some((root.path().join("white:flash"), 15))
        );
        std::fs::remove_dir_all(root.path().join("white:flash")).unwrap();
        assert_eq!(super::find_led(root.path()), None);
    }
}
