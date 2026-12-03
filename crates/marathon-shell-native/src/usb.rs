//! `Usb`: whether a computer is on the USB port, and what the port offers
//! it: charging only, file transfer (MTP) or the developer network. A
//! computer is one that enumerated the phone or that BC1.2 names (SDP,
//! CDP), and stays until the cable is out. A computer gets charging
//! only, or the developer network while
//! remote connection is on; file transfer is picked per connection, ends
//! with it, and hides the files while the phone is locked. The root helper
//! switches the gadget.

use std::fs;
use std::path::Path;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use crate::{io, log, security};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        /// A computer, not a charger, is on the port.
        #[qproperty(bool, host, READ, NOTIFY)]
        /// "charging", "files" or "developer".
        #[qproperty(QString, mode, READ, NOTIFY)]
        #[qproperty(bool, files_available, cxx_name = "filesAvailable", READ, NOTIFY)]
        /// Remote connection is on.
        #[qproperty(
            bool,
            developer_available,
            cxx_name = "developerAvailable",
            READ,
            NOTIFY
        )]
        type Usb = super::UsbRust;

        /// Looks again at what is plugged in, after the power supply changes.
        #[qinvokable]
        fn refresh(self: Pin<&mut Usb>);
        #[qinvokable]
        #[cxx_name = "setMode"]
        fn set_mode(self: Pin<&mut Usb>, mode: &QString);
        #[qinvokable]
        #[cxx_name = "setLocked"]
        fn set_locked(self: Pin<&mut Usb>, locked: bool);
    }

    impl cxx_qt::Threading for Usb {}
    impl cxx_qt::Initialize for Usb {}
}

use qobject::Usb;

const HELPER: &str = "/usr/libexec/marathon-usb-mode";
const GADGET: &str = "/sys/kernel/config/usb_gadget/g1";

#[derive(Default)]
pub struct UsbRust {
    host: bool,
    mode: QString,
    files_available: bool,
    developer_available: bool,
    /// The connection the default mode was last set for; none before start.
    applied: Option<bool>,
}

/// What the port shows now.
struct Port {
    /// A USB supply is online.
    online: bool,
    /// Its type ("SDP", "DCP", "C", ...), once detected.
    kind: Option<String>,
    /// The device controller's bus state ("configured", "not attached", ...).
    bus: Option<String>,
}

impl Port {
    fn now() -> Self {
        Self {
            online: usb_online(),
            kind: port_type(),
            bus: fs::read_dir("/sys/class/udc")
                .ok()
                .and_then(|mut udcs| udcs.next()?.ok())
                .and_then(|udc| fs::read_to_string(udc.path().join("state")).ok())
                .map(|state| state.trim().to_owned()),
        }
    }

    fn enumerated(&self) -> bool {
        matches!(
            self.bus.as_deref(),
            Some("default" | "addressed" | "configured" | "suspended")
        )
    }

    /// Nothing more to wait for: unplugged, enumerated, or a BC1.2 type.
    fn settled(&self) -> bool {
        !self.online
            || self.enumerated()
            || matches!(self.kind.as_deref(), Some("SDP" | "CDP" | "DCP"))
    }

    /// A computer is on the port; one seen before stays until the cable is
    /// out, through a later detection that can't tell.
    fn computer(&self, before: bool) -> bool {
        self.online
            && (before || self.enumerated() || matches!(self.kind.as_deref(), Some("SDP" | "CDP")))
    }
}

fn usb_online() -> bool {
    fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .any(|s| {
            fs::read_to_string(s.path().join("type")).is_ok_and(|t| t.trim() == "USB")
                && fs::read_to_string(s.path().join("online")).is_ok_and(|o| o.trim() == "1")
        })
}

/// The connected port's type ("SDP", "DCP", "C", ...), once detected.
fn port_type() -> Option<String> {
    let supplies = fs::read_dir("/sys/class/power_supply").ok()?;
    supplies.flatten().find_map(|s| {
        let online = fs::read_to_string(s.path().join("online")).ok()?;
        let types = fs::read_to_string(s.path().join("usb_type")).ok()?;
        if online.trim() != "1" {
            return None;
        }
        let chosen = types.split_whitespace().find(|t| t.starts_with('['))?;
        let chosen = chosen.trim_matches(['[', ']']);
        (chosen != "Unknown").then(|| chosen.to_owned())
    })
}

/// The gadget's mode now: unbound, MTP or the network.
fn gadget_mode() -> &'static str {
    let bound =
        fs::read_to_string(Path::new(GADGET).join("UDC")).is_ok_and(|udc| !udc.trim().is_empty());
    let mtp = fs::read_dir(Path::new(GADGET).join("configs/c.1"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("ffs."));
    match (bound, mtp) {
        (false, _) => "charging",
        (true, true) => "files",
        (true, false) => "developer",
    }
}

static USB: OnceLock<cxx_qt::CxxQtThread<Usb>> = OnceLock::new();

/// A mode picked from the USB notification.
pub fn choose(mode: &str) {
    let mode = QString::from(mode);
    if let Some(qt) = USB.get() {
        qt.queue(move |obj| obj.set_mode(&mode)).ok();
    }
}

fn helper(qt: cxx_qt::CxxQtThread<Usb>, command: &'static str) {
    io::spawn(async move {
        if security::run_helper(HELPER, command, "").await != Some(0) {
            log::warn("usb", format_args!("{command} failed"));
        }
        if matches!(command, "charging" | "files" | "developer") {
            let mode = QString::from(gadget_mode());
            // A computer enumerates the phone once the gadget is bound.
            qt.queue(move |mut obj| {
                set!(obj, mode, mode_changed, mode);
                obj.refresh();
            })
            .ok();
        }
    });
}

impl Usb {
    fn refresh(self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        io::spawn(async move {
            // Detection and enumeration end a moment after the supply comes online.
            let mut port = Port::now();
            for wait in [300, 700, 1500] {
                if port.settled() {
                    break;
                }
                async_io::Timer::after(Duration::from_millis(wait)).await;
                port = Port::now();
            }
            let developer = security::remote_connection_state().await == "on";
            qt.queue(move |obj| {
                let host = port.computer(obj.host);
                obj.apply(host, developer);
            })
            .ok();
        });
    }

    /// The default mode at start and at each connection or disconnection;
    /// file transfer lasts only while the computer stays connected.
    fn apply(mut self: Pin<&mut Self>, host: bool, developer: bool) {
        set!(
            self,
            developer_available,
            developer_available_changed,
            developer
        );
        let changed = self.applied != Some(host);
        self.as_mut().rust_mut().applied = Some(host);
        set!(self, host, host_changed, host);
        let wanted = if developer { "developer" } else { "charging" };
        if changed && self.mode.to_string() != wanted && Path::new(GADGET).exists() {
            helper(self.qt_thread(), wanted);
        }
    }

    fn set_mode(self: Pin<&mut Self>, mode: &QString) {
        let command = match mode.to_string().as_str() {
            "charging" => "charging",
            "files" if self.files_available => "files",
            "developer" => "developer",
            _ => return,
        };
        helper(self.qt_thread(), command);
    }

    fn set_locked(self: Pin<&mut Self>, locked: bool) {
        if self.mode.to_string() == "files" {
            helper(self.qt_thread(), if locked { "lock" } else { "unlock" });
        }
    }
}

impl cxx_qt::Initialize for Usb {
    fn initialize(mut self: Pin<&mut Self>) {
        let files = Path::new(HELPER).exists() && Path::new("/usr/bin/umtprd").exists();
        let mut rust = self.as_mut().rust_mut();
        rust.files_available = files;
        rust.mode = QString::from(gadget_mode());
        USB.set(self.qt_thread()).ok();
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::Port;

    fn port(online: bool, kind: Option<&str>, bus: Option<&str>) -> Port {
        Port {
            online,
            kind: kind.map(str::to_owned),
            bus: bus.map(str::to_owned),
        }
    }

    #[test]
    fn a_computer_is_one_that_enumerated_the_phone_or_bc12_says_so() {
        assert!(port(true, Some("C"), Some("configured")).computer(false));
        assert!(port(true, Some("SDP"), Some("not attached")).computer(false));
        assert!(port(true, Some("CDP"), None).computer(false));
        assert!(!port(true, Some("DCP"), Some("not attached")).computer(false));
        assert!(!port(true, Some("C"), Some("not attached")).computer(false));
    }

    #[test]
    fn a_computer_stays_until_the_cable_is_out() {
        assert!(port(true, Some("C"), Some("not attached")).computer(true));
        assert!(port(true, None, None).computer(true));
        assert!(!port(false, None, Some("not attached")).computer(true));
    }

    #[test]
    fn a_type_c_current_waits_for_enumeration() {
        assert!(!port(true, Some("C"), Some("not attached")).settled());
        assert!(port(true, Some("C"), Some("configured")).settled());
        assert!(port(true, Some("DCP"), None).settled());
        assert!(port(false, None, None).settled());
    }
}
