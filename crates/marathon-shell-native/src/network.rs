//! `Network`: Wi-Fi, Ethernet, saved networks, the hotspot and
//! airplane mode. QML and the shell's C++ see the `QObject`; `NetworkManager`
//! is only ever read and driven from one actor on the I/O thread.

use crate::i18n::fl;
use std::collections::HashMap;
use std::pin::Pin;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use async_io::Timer;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QVariant};
use futures_lite::{stream, StreamExt};
use zbus::fdo::PropertiesProxy;
use zbus::message::Header;
use zbus::message::Type as MessageType;
use zbus::names::InterfaceName;
use zbus::{fdo, MatchRule, MessageStream};
use zbus::{ObjectPath, OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value};

use crate::ipc::{self, value, State};
use crate::notifications::NotificationsProxy;
use crate::{io, log};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(bool, wifi_enabled, cxx_name = "wifiEnabled", READ, NOTIFY)]
        #[qproperty(bool, wifi_connected, cxx_name = "wifiConnected", READ, NOTIFY)]
        #[qproperty(QString, wifi_ssid, cxx_name = "wifiSsid", READ, NOTIFY)]
        #[qproperty(
            i32,
            wifi_signal_strength,
            cxx_name = "wifiSignalStrength",
            READ,
            NOTIFY
        )]
        #[qproperty(bool, ethernet_connected, cxx_name = "ethernetConnected", READ, NOTIFY)]
        #[qproperty(
            QString,
            ethernet_connection_name,
            cxx_name = "ethernetConnectionName",
            READ,
            NOTIFY
        )]
        #[qproperty(bool, wifi_available, cxx_name = "wifiAvailable", READ, NOTIFY)]
        #[qproperty(
            bool,
            bluetooth_available,
            cxx_name = "bluetoothAvailable",
            READ,
            NOTIFY
        )]
        #[qproperty(bool, wifi_available, cxx_name = "hotspotSupported", READ = hotspot_supported, NOTIFY = hotspot_supported_changed)]
        #[qproperty(
            bool,
            airplane_mode_enabled,
            cxx_name = "airplaneModeEnabled",
            READ,
            NOTIFY
        )]
        #[qproperty(bool, hotspot_active, cxx_name = "hotspotActive", READ = is_hotspot_active, NOTIFY = hotspot_active_changed)]
        #[qproperty(
            QList_QVariant,
            available_networks,
            cxx_name = "availableNetworks",
            READ,
            NOTIFY
        )]
        /// NetworkManager's connectivity check: "" (unknown), "none", "portal",
        /// "limited" or "full".
        #[qproperty(QString, connectivity, READ, NOTIFY)]
        /// The page a captive portal intercepts to show its sign-in.
        #[qproperty(QString, portal_url, cxx_name = "portalUrl", READ, NOTIFY)]
        #[qproperty(QString, hotspot_ssid, cxx_name = "hotspotSsid", READ, NOTIFY = hotspot_credentials_changed)]
        #[qproperty(QString, hotspot_password, cxx_name = "hotspotPassword", READ, NOTIFY = hotspot_credentials_changed)]
        type Network = super::NetworkRust;

        #[cxx_name = "hotspotSupported"]
        fn hotspot_supported(self: &Network) -> bool;
        #[qinvokable]
        #[cxx_name = "isHotspotActive"]
        fn is_hotspot_active(self: &Network) -> bool;

        #[qsignal]
        #[cxx_name = "hotspotSupportedChanged"]
        fn hotspot_supported_changed(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "hotspotActiveChanged"]
        fn hotspot_active_changed(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "networkError"]
        fn network_error(self: Pin<&mut Self>, message: &QString);
        /// A requested connection reached ACTIVATED.
        #[qsignal]
        #[cxx_name = "connectionSuccess"]
        fn connection_success(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "connectionFailed"]
        fn connection_failed(self: Pin<&mut Self>, message: &QString);
        #[qsignal]
        #[cxx_name = "hotspotFailed"]
        fn hotspot_failed(self: Pin<&mut Self>, message: &QString);

        /// The chip's power save: idles between beacons while the
        /// association, and push sockets, stay up.
        #[qinvokable]
        #[cxx_name = "setWifiIdle"]
        fn set_wifi_idle(self: &Network, idle: bool);
        #[qinvokable]
        #[cxx_name = "enableWifi"]
        fn enable_wifi(self: &Network);
        #[qinvokable]
        #[cxx_name = "disableWifi"]
        fn disable_wifi(self: &Network);
        #[qinvokable]
        #[cxx_name = "toggleWifi"]
        fn toggle_wifi(self: &Network);
        #[qinvokable]
        #[cxx_name = "scanWifi"]
        fn scan_wifi(self: &Network);
        #[qinvokable]
        #[cxx_name = "connectToNetwork"]
        fn connect_to_network(self: &Network, ssid: &QString, password: &QString);
        /// `security`: "none", "wpa-psk" or "sae".
        #[qinvokable]
        #[cxx_name = "connectToHiddenNetwork"]
        fn connect_to_hidden_network(
            self: &Network,
            ssid: &QString,
            security: &QString,
            password: &QString,
        );
        #[qinvokable]
        #[cxx_name = "disconnectWifi"]
        fn disconnect_wifi(self: &Network);
        /// Abandons a connection that has not reached ACTIVATED yet.
        #[qinvokable]
        #[cxx_name = "cancelPendingConnection"]
        fn cancel_pending_connection(self: &Network);
        /// Drops every saved profile for `ssid`.
        #[qinvokable]
        #[cxx_name = "forgetNetwork"]
        fn forget_network(self: &Network, ssid: &QString);
        /// Asks NetworkManager to check the internet now.
        #[qinvokable]
        #[cxx_name = "checkConnectivity"]
        fn check_connectivity(self: &Network);
        /// Opens the captive portal's sign-in in the browser.
        #[qinvokable]
        #[cxx_name = "openPortal"]
        fn open_portal(self: &Network);
        #[qinvokable]
        #[cxx_name = "setAirplaneMode"]
        fn set_airplane_mode(self: Pin<&mut Network>, enabled: bool);
        #[qinvokable]
        #[cxx_name = "createHotspot"]
        fn create_hotspot(self: &Network, ssid: &QString, password: &QString);
        #[qinvokable]
        #[cxx_name = "stopHotspot"]
        fn stop_hotspot(self: &Network);
        /// Made once per device and kept, so clients that joined stay joined.
        #[qinvokable]
        #[cxx_name = "ensureHotspotCredentials"]
        fn ensure_hotspot_credentials(self: Pin<&mut Network>);
        /// Starts it with the device's credentials, or stops it.
        #[qinvokable]
        #[cxx_name = "toggleHotspot"]
        fn toggle_hotspot(self: Pin<&mut Network>);
        #[qsignal]
        #[cxx_name = "hotspotCredentialsChanged"]
        fn hotspot_credentials_changed(self: Pin<&mut Network>);
    }

    impl cxx_qt::Threading for Network {}
    impl cxx_qt::Initialize for Network {}
}

use qobject::Network;

/// How long active connections' changes settle before they are read.
const LINKS_SETTLE: Duration = Duration::from_millis(300);
const BLUEZ_ADAPTER: &str = "org.bluez.Adapter1";

/// `Marathon-XXXX` and `xxxx-xxxx-xxxx`, read off the screen and typed.
fn hotspot_credentials() -> (String, String) {
    let pick = marathon_rt::readable_secret;
    let ssid = format!("Marathon-{}", pick(4).to_uppercase());
    (ssid, format!("{}-{}-{}", pick(4), pick(4), pick(4)))
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "the QML properties")]
pub struct NetworkRust {
    wifi_enabled: bool,
    wifi_connected: bool,
    wifi_ssid: QString,
    wifi_signal_strength: i32,
    ethernet_connected: bool,
    ethernet_connection_name: QString,
    wifi_available: bool,
    bluetooth_available: bool,
    airplane_mode_enabled: bool,
    hotspot_active: bool,
    available_networks: QList<QVariant>,
    hotspot_ssid: QString,
    hotspot_password: QString,
    connectivity: QString,
    portal_url: QString,
    networks: Vec<AccessPoint>,
    actor: Option<Sender<Command>>,
}

enum Command {
    Wifi(bool),
    Scan,
    Connect {
        ssid: String,
        password: String,
    },
    ConnectHidden {
        ssid: String,
        security: String,
        password: String,
    },
    Disconnect,
    CancelPending,
    Forget(String),
    CheckConnectivity,
    OpenPortal,
    Airplane(bool),
    CreateHotspot {
        ssid: String,
        password: String,
    },
    StopHotspot,
}

/// An access point as QML sees it, the strongest of each SSID.
#[derive(Clone, Debug, PartialEq)]
struct AccessPoint {
    ssid: String,
    strength: u8,
    security: &'static str,
    frequency: u32,
    path: String,
    known: bool,
    connected: bool,
}

/// What is up, from the active connections.
#[derive(Clone, Default, PartialEq)]
struct Links {
    wifi: Option<String>,
    wifi_device: Option<OwnedObjectPath>,
    ethernet: Option<String>,
}

impl cxx_qt::Initialize for Network {
    fn initialize(mut self: Pin<&mut Self>) {
        let (tx, rx) = async_channel::bounded(32);
        let qt = self.qt_thread();
        let (taps, tapped) = async_channel::bounded(8);
        io::each_session_bus(move |session| follow_taps(session, taps.clone()));
        io::each_system_bus(move |_| run(qt.clone(), rx.clone(), tapped.clone()));
        self.as_mut().rust_mut().actor = Some(tx);
        let push = |obj: Pin<&mut Self>| ipc::signal("Network", "StateChanged", (state(&obj),));
        self.as_mut().on_wifi_enabled_changed(push).release();
        self.as_mut().on_wifi_connected_changed(push).release();
        self.as_mut().on_wifi_ssid_changed(push).release();
        self.as_mut()
            .on_wifi_signal_strength_changed(push)
            .release();
        self.as_mut().on_ethernet_connected_changed(push).release();
        self.as_mut()
            .on_ethernet_connection_name_changed(push)
            .release();
        self.as_mut().on_wifi_available_changed(push).release();
        self.as_mut().on_bluetooth_available_changed(push).release();
        self.as_mut().on_hotspot_supported_changed(push).release();
        self.as_mut().on_hotspot_active_changed(push).release();
        self.as_mut()
            .on_airplane_mode_enabled_changed(push)
            .release();
        self.as_mut().on_available_networks_changed(push).release();
        self.as_mut().on_connectivity_changed(push).release();
        self.as_mut().on_portal_url_changed(push).release();
        self.as_mut()
            .on_network_error(|_, m| ipc::signal("Network", "NetworkError", (m.to_string(),)))
            .release();
        self.as_mut()
            .on_connection_success(|_| ipc::signal("Network", "ConnectionSuccess", ()))
            .release();
        self.as_mut()
            .on_connection_failed(|_, m| {
                ipc::signal("Network", "ConnectionFailed", (m.to_string(),));
            })
            .release();
        ipc::export(
            "Network",
            Network1 {
                qt: self.qt_thread(),
            },
        );
    }
}

impl Network {
    #[allow(clippy::unused_self, reason = "an invokable")]
    fn set_wifi_idle(&self, idle: bool) {
        // marathon-iw-setcap.service grants iw cap_net_admin.
        io::spawn(async move {
            // With the screen on too: a radio that never sleeps cost a Jolla
            // Phone 30 mA. Set again each time, as a driver restart drops it.
            let iw = ["dev", "wlan0", "set", "power_save", "on"];
            if let Err(e) = blocking::unblock(move || {
                std::process::Command::new("/usr/sbin/iw").args(iw).status()
            })
            .await
            {
                log::warn("network", format_args!("iw power_save on: {e}"));
            }
            // MediaTek's Android driver: in suspend mode its firmware filters
            // broadcasts and answers ARP, as Android has it with the screen off.
            let mode = if idle {
                "SETSUSPENDMODE 1"
            } else {
                "SETSUSPENDMODE 0"
            };
            if let Err(e) =
                blocking::unblock(move || std::fs::write(WLAN_DRIVER_COMMANDS, mode)).await
            {
                if e.kind() != std::io::ErrorKind::NotFound {
                    log::warn("network", format_args!("{mode}: {e}"));
                }
            }
        });
    }

    fn hotspot_supported(&self) -> bool {
        self.wifi_available
    }

    fn is_hotspot_active(&self) -> bool {
        self.hotspot_active
    }

    fn send(&self, command: Command) {
        if self
            .actor
            .as_ref()
            .is_none_or(|a| a.try_send(command).is_err())
        {
            log::warn("network", "no network backend");
        }
    }

    fn enable_wifi(&self) {
        self.send(Command::Wifi(true));
    }

    fn disable_wifi(&self) {
        self.send(Command::Wifi(false));
    }

    fn toggle_wifi(&self) {
        self.send(Command::Wifi(!self.wifi_enabled));
    }

    fn scan_wifi(&self) {
        self.send(Command::Scan);
    }

    fn connect_to_network(&self, ssid: &QString, password: &QString) {
        self.send(Command::Connect {
            ssid: ssid.to_string(),
            password: password.to_string(),
        });
    }

    fn connect_to_hidden_network(&self, ssid: &QString, security: &QString, password: &QString) {
        self.send(Command::ConnectHidden {
            ssid: ssid.to_string(),
            security: security.to_string(),
            password: password.to_string(),
        });
    }

    fn disconnect_wifi(&self) {
        self.send(Command::Disconnect);
    }

    fn cancel_pending_connection(&self) {
        self.send(Command::CancelPending);
    }

    fn check_connectivity(&self) {
        self.send(Command::CheckConnectivity);
    }

    fn open_portal(&self) {
        self.send(Command::OpenPortal);
    }

    fn apply_connectivity(mut self: Pin<&mut Self>, state: u32, url: &str) {
        let name = QString::from(connectivity_name(state));
        if self.connectivity != name {
            self.as_mut().rust_mut().connectivity = name;
            self.as_mut().connectivity_changed();
        }
        let url = QString::from(url);
        if self.portal_url != url {
            self.as_mut().rust_mut().portal_url = url;
            self.as_mut().portal_url_changed();
        }
    }

    /// Pacific by deep link, where its D-Bus service could not take the page.
    #[allow(clippy::unused_self, reason = "runs on the GUI thread")]
    fn open_in_browser(&self, url: &str) {
        let mut params = QMap::<QMapPair_QString_QVariant>::default();
        params.insert(QString::from("url"), QVariant::from(&QString::from(url)));
        crate::links::deep_link("shipwright-pacific".to_owned(), "/".to_owned(), params);
    }

    fn forget_network(&self, ssid: &QString) {
        self.send(Command::Forget(ssid.to_string()));
    }

    // Airplane mode is the kernel's rfkill switches for every radio; Wi-Fi
    // follows at once so the tile does.
    fn set_airplane_mode(mut self: Pin<&mut Self>, enabled: bool) {
        self.send(Command::Airplane(enabled));
        if self.wifi_enabled == enabled {
            self.as_mut().rust_mut().wifi_enabled = !enabled;
            self.as_mut().wifi_enabled_changed();
        }
        self.as_mut().rust_mut().airplane_mode_enabled = enabled;
        self.airplane_mode_enabled_changed();
    }

    fn ensure_hotspot_credentials(self: Pin<&mut Self>) {
        self.with_hotspot_credentials(|_| {});
    }

    fn toggle_hotspot(self: Pin<&mut Self>) {
        if self.hotspot_active {
            return self.stop_hotspot();
        }
        self.with_hotspot_credentials(|n| n.create_hotspot(&n.hotspot_ssid, &n.hotspot_password));
    }

    /// `then` once the credentials are known: from the settings, else new.
    fn with_hotspot_credentials(
        self: Pin<&mut Self>,
        then: impl FnOnce(&Network) + Send + 'static,
    ) {
        if !self.hotspot_password.is_empty() {
            return then(&self);
        }
        let qt = self.qt_thread();
        crate::settings::with(move |mut settings| {
            let get = |s: &crate::settings::qobject::Settings, key: &str| {
                s.get(&QString::from(key), &QVariant::default())
                    .value::<QString>()
                    .unwrap_or_default()
            };
            let (mut ssid, mut password) = (
                get(&settings, "hotspot/ssid"),
                get(&settings, "hotspot/password"),
            );
            if password.is_empty() {
                let (new_ssid, new_password) = hotspot_credentials();
                (ssid, password) = (QString::from(&new_ssid), QString::from(&new_password));
                settings
                    .as_mut()
                    .set(&QString::from("hotspot/ssid"), &QVariant::from(&ssid));
                settings.as_mut().set(
                    &QString::from("hotspot/password"),
                    &QVariant::from(&password),
                );
                settings.sync();
            }
            qt.queue(move |mut obj| {
                {
                    let mut rust = obj.as_mut().rust_mut();
                    rust.hotspot_ssid = ssid;
                    rust.hotspot_password = password;
                }
                obj.as_mut().hotspot_credentials_changed();
                then(&obj);
            })
            .ok();
        });
    }

    fn create_hotspot(&self, ssid: &QString, password: &QString) {
        self.send(Command::CreateHotspot {
            ssid: ssid.to_string(),
            password: password.to_string(),
        });
    }

    fn stop_hotspot(&self) {
        self.send(Command::StopHotspot);
    }

    fn apply_hardware(mut self: Pin<&mut Self>, wifi: bool, bluetooth: bool) {
        if self.wifi_available != wifi {
            self.as_mut().rust_mut().wifi_available = wifi;
            self.as_mut().wifi_available_changed();
            self.as_mut().hotspot_supported_changed();
        }
        if self.bluetooth_available != bluetooth {
            self.as_mut().rust_mut().bluetooth_available = bluetooth;
            self.as_mut().bluetooth_available_changed();
        }
    }

    // Always emitted: a pending switch waits for the answer either way.
    fn apply_wifi_enabled(mut self: Pin<&mut Self>, enabled: bool) {
        self.as_mut().rust_mut().wifi_enabled = enabled;
        self.wifi_enabled_changed();
    }

    // NetworkManager's WWAN switch is off only in airplane mode, and it
    // outlives restarts and reboots, so it is the state.
    fn apply_airplane(mut self: Pin<&mut Self>, enabled: bool) {
        if self.airplane_mode_enabled != enabled {
            self.as_mut().rust_mut().airplane_mode_enabled = enabled;
            self.airplane_mode_enabled_changed();
        }
    }

    fn apply_links(mut self: Pin<&mut Self>, links: Links) {
        let connected = links.wifi.is_some();
        if self.wifi_connected != connected {
            self.as_mut().rust_mut().wifi_connected = connected;
            self.as_mut().wifi_connected_changed();
        }
        if let Some(ssid) = links.wifi.filter(|s| !s.is_empty()) {
            if self.wifi_ssid.to_string() != ssid {
                self.as_mut().rust_mut().wifi_ssid = QString::from(ssid.as_str());
                self.as_mut().wifi_ssid_changed();
            }
        }
        let ethernet = links.ethernet.is_some();
        if self.ethernet_connected != ethernet {
            self.as_mut().rust_mut().ethernet_connected = ethernet;
            self.as_mut().ethernet_connected_changed();
        }
        if let Some(name) = links.ethernet.filter(|s| !s.is_empty()) {
            if self.ethernet_connection_name.to_string() != name {
                self.as_mut().rust_mut().ethernet_connection_name = QString::from(name.as_str());
                self.as_mut().ethernet_connection_name_changed();
            }
        }
    }

    fn apply_strength(mut self: Pin<&mut Self>, strength: u8) {
        if self.wifi_signal_strength != i32::from(strength) {
            self.as_mut().rust_mut().wifi_signal_strength = i32::from(strength);
            self.wifi_signal_strength_changed();
        }
    }

    fn apply_networks(mut self: Pin<&mut Self>, networks: &[AccessPoint]) {
        let mut list = QList::<QVariant>::default();
        list.reserve(isize::try_from(networks.len()).unwrap_or(0));
        for n in networks {
            list.append(QVariant::from(&n.to_map()));
        }
        let mut rust = self.as_mut().rust_mut();
        rust.available_networks = list;
        rust.networks = networks.to_vec();
        self.available_networks_changed();
    }

    fn apply_hotspot(mut self: Pin<&mut Self>, active: bool) {
        if self.hotspot_active != active {
            self.as_mut().rust_mut().hotspot_active = active;
            self.hotspot_active_changed();
        }
    }
}

impl AccessPoint {
    fn to_map(&self) -> QMap<QMapPair_QString_QVariant> {
        let mut map = QMap::<QMapPair_QString_QVariant>::default();
        let mut put = |key: &str, value: QVariant| map.insert(QString::from(key), value);
        put("ssid", QVariant::from(&QString::from(self.ssid.as_str())));
        put("strength", QVariant::from(&i32::from(self.strength)));
        put("secured", QVariant::from(&(self.security != "Open")));
        put("security", QVariant::from(&QString::from(self.security)));
        put(
            "frequency",
            QVariant::from(&i32::try_from(self.frequency).unwrap_or(0)),
        );
        put("path", QVariant::from(&QString::from(self.path.as_str())));
        put("connected", QVariant::from(&self.connected));
        put("known", QVariant::from(&self.known));
        map
    }

    fn to_state(&self) -> OwnedValue {
        OwnedValue::from(State::from([
            ("ssid".to_owned(), value(self.ssid.clone())),
            ("strength".to_owned(), value(i32::from(self.strength))),
            ("secured".to_owned(), value(self.security != "Open")),
            ("security".to_owned(), value(self.security)),
            (
                "frequency".to_owned(),
                value(i32::try_from(self.frequency).unwrap_or(0)),
            ),
            ("path".to_owned(), value(self.path.clone())),
            ("connected".to_owned(), value(self.connected)),
            ("known".to_owned(), value(self.known)),
        ]))
    }
}

fn state(network: &Network) -> State {
    State::from([
        ("wifiEnabled".to_owned(), value(network.wifi_enabled)),
        ("wifiConnected".to_owned(), value(network.wifi_connected)),
        ("wifiSsid".to_owned(), value(network.wifi_ssid.to_string())),
        (
            "wifiSignalStrength".to_owned(),
            value(network.wifi_signal_strength),
        ),
        (
            "ethernetConnected".to_owned(),
            value(network.ethernet_connected),
        ),
        (
            "ethernetConnectionName".to_owned(),
            value(network.ethernet_connection_name.to_string()),
        ),
        ("wifiAvailable".to_owned(), value(network.wifi_available)),
        (
            "bluetoothAvailable".to_owned(),
            value(network.bluetooth_available),
        ),
        (
            "hotspotSupported".to_owned(),
            value(network.hotspot_supported()),
        ),
        (
            "airplaneModeEnabled".to_owned(),
            value(network.airplane_mode_enabled),
        ),
        (
            "availableNetworks".to_owned(),
            value(
                network
                    .networks
                    .iter()
                    .map(AccessPoint::to_state)
                    .collect::<Vec<_>>(),
            ),
        ),
        ("hotspotActive".to_owned(), value(network.hotspot_active)),
        (
            "connectivity".to_owned(),
            value(network.connectivity.to_string()),
        ),
        (
            "portalUrl".to_owned(),
            value(network.portal_url.to_string()),
        ),
    ])
}

#[derive(Clone)]
struct Network1 {
    qt: cxx_qt::CxxQtThread<Network>,
}

#[zbus::interface(name = "org.marathonos.Shell.Network1")]
impl Network1 {
    async fn get_state(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<State> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| state(&obj)).await
    }

    async fn enable_wifi(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.enable_wifi()).await
    }

    async fn disable_wifi(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.disable_wifi()).await
    }

    async fn toggle_wifi(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.toggle_wifi()).await
    }

    async fn scan_wifi(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.scan_wifi()).await
    }

    async fn connect_to_network(
        &self,
        ssid: String,
        password: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, move |obj| {
            obj.connect_to_network(&QString::from(&ssid), &QString::from(&password));
        })
        .await
    }

    async fn connect_to_hidden_network(
        &self,
        ssid: String,
        security: String,
        password: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, move |obj| {
            obj.connect_to_hidden_network(
                &QString::from(&ssid),
                &QString::from(&security),
                &QString::from(&password),
            );
        })
        .await
    }

    async fn forget_network(&self, ssid: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, move |obj| {
            obj.forget_network(&QString::from(&ssid));
        })
        .await
    }

    async fn disconnect_wifi(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.disconnect_wifi()).await
    }

    async fn set_airplane_mode(
        &self,
        enabled: bool,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, move |obj| obj.set_airplane_mode(enabled)).await
    }

    async fn create_hotspot(
        &self,
        ssid: String,
        password: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, move |obj| {
            obj.create_hotspot(&QString::from(&ssid), &QString::from(&password));
        })
        .await
    }

    async fn stop_hotspot(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.stop_hotspot()).await
    }

    async fn check_connectivity(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.check_connectivity()).await
    }

    async fn open_portal(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.open_portal()).await
    }

    /// Saved Wi-Fi networks, the one used most recently first: `ssid`,
    /// `lastUsed`.
    async fn saved_networks(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<Vec<OwnedValue>> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        Ok(
            crate::wifi_details::saved_networks(&io::system_bus().await?)
                .await
                .into_iter()
                .map(value)
                .collect(),
        )
    }

    /// A saved network's settings, and its live addresses while in use.
    async fn network_details(
        &self,
        ssid: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<State> {
        ipc::admit(&h, "Network", &["system"]).await?;
        Ok(crate::wifi_details::details(&io::system_bus().await?, &ssid).await)
    }

    /// Changes `autoJoin`, `privateAddress`, `ipv4` or `dns`; "" once done,
    /// else what was wrong.
    async fn set_network_option(
        &self,
        ssid: String,
        key: String,
        value: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<String> {
        ipc::admit(&h, "Network", &["system"]).await?;
        let bus = io::system_bus().await?;
        Ok(crate::wifi_details::set_option(&bus, &ssid, &key, &value)
            .await
            .err()
            .unwrap_or_default())
    }

    async fn is_hotspot_active(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        ipc::admit(&h, "Network", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| obj.is_hotspot_active()).await
    }
}

const NM: &str = "org.freedesktop.NetworkManager";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const HOTSPOT_UUID: &str = "5f7c2a3e-8d1b-4c6e-9a0f-3b2d1e4c5a60";
/// The command node of MediaTek's gen4m driver, given to netdev by the
/// device's udev rules. Writes take no trailing newline.
const WLAN_DRIVER_COMMANDS: &str = "/proc/net/wlan/driver";
// Active connection states.
const ACTIVATED: u32 = 2;
const DEACTIVATED: u32 = 4;
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const DEVICE_NEED_AUTH: u32 = 60;
const DEVICE_ACTIVATED: u32 = 100;
const DEVICE_FAILED: u32 = 120;
/// Why a device failed: no password, or a network that didn't answer in time.
const REASON_NO_SECRETS: u32 = 7;
const CONNECTIVITY_PORTAL: u32 = 2;
/// Longer than `NetworkManager`'s own DHCP wait (45 s), so its reason wins.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
// Device types.
const WIFI: u32 = 2;
const BLUETOOTH: u32 = 5;

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager"
)]
pub(crate) trait Nm {
    fn get_devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
    fn activate_connection(
        &self,
        connection: &ObjectPath<'_>,
        device: &ObjectPath<'_>,
        specific: &ObjectPath<'_>,
    ) -> zbus::Result<OwnedObjectPath>;
    fn add_and_activate_connection(
        &self,
        settings: Settings<'_>,
        device: &ObjectPath<'_>,
        specific: &ObjectPath<'_>,
    ) -> zbus::Result<(OwnedObjectPath, OwnedObjectPath)>;
    fn deactivate_connection(&self, active: &ObjectPath<'_>) -> zbus::Result<()>;
    fn check_connectivity(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn connectivity(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn metered(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn connectivity_check_uri(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn wireless_enabled(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn set_wireless_enabled(&self, enabled: bool) -> zbus::Result<()>;
    #[zbus(property)]
    fn wwan_enabled(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn set_wwan_enabled(&self, enabled: bool) -> zbus::Result<()>;
    #[zbus(property)]
    fn active_connections(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
    #[zbus(property)]
    fn primary_connection(&self) -> zbus::Result<OwnedObjectPath>;
    #[zbus(property)]
    fn devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Device",
    default_service = "org.freedesktop.NetworkManager"
)]
pub(crate) trait Device {
    fn disconnect(&self) -> zbus::Result<()>;
    #[zbus(property)]
    fn device_type(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn udi(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn active_connection(&self) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Device.Wireless",
    default_service = "org.freedesktop.NetworkManager"
)]
trait Wireless {
    fn request_scan(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
    fn get_all_access_points(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
    #[zbus(property)]
    fn active_access_point(&self) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.AgentManager",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager/AgentManager"
)]
trait AgentManager {
    fn register(&self, identifier: &str) -> zbus::Result<()>;
    fn unregister(&self) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Settings",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager/Settings"
)]
pub(crate) trait NmSettings {
    fn list_connections(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
    fn add_connection(&self, connection: Settings<'_>) -> zbus::Result<OwnedObjectPath>;
    fn get_connection_by_uuid(&self, uuid: &str) -> zbus::Result<OwnedObjectPath>;
    #[zbus(signal)]
    fn new_connection(&self, connection: ObjectPath<'_>) -> zbus::Result<()>;
    #[zbus(signal)]
    fn connection_removed(&self, connection: ObjectPath<'_>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Settings.Connection",
    default_service = "org.freedesktop.NetworkManager"
)]
pub(crate) trait SavedConnection {
    fn get_settings(&self) -> zbus::Result<HashMap<String, HashMap<String, OwnedValue>>>;
    fn get_secrets(
        &self,
        setting: &str,
    ) -> zbus::Result<HashMap<String, HashMap<String, OwnedValue>>>;
    fn update(&self, settings: Settings<'_>) -> zbus::Result<()>;
    fn delete(&self) -> zbus::Result<()>;
}

/// `NetworkManager`'s connection settings, `a{sa{sv}}`.
pub(crate) type Settings<'a> = HashMap<&'a str, HashMap<&'a str, Value<'a>>>;

fn wifi_settings<'a>(
    ssid: &'a str,
    key_mgmt: Option<&'a str>,
    password: &'a str,
    hidden: bool,
) -> Settings<'a> {
    let mut wireless = HashMap::from([
        ("ssid", Value::from(ssid.as_bytes())),
        ("mode", Value::from("infrastructure")),
    ]);
    if hidden {
        wireless.insert("hidden", Value::from(true));
    }
    let mut settings = HashMap::from([
        (
            "connection",
            HashMap::from([
                ("type", Value::from("802-11-wireless")),
                ("uuid", Value::from(new_uuid())),
                ("id", Value::from(ssid)),
                ("autoconnect", Value::from(true)),
            ]),
        ),
        ("802-11-wireless", wireless),
        ("ipv4", HashMap::from([("method", Value::from("auto"))])),
        ("ipv6", HashMap::from([("method", Value::from("auto"))])),
    ]);
    if let Some(key_mgmt) = key_mgmt {
        settings.insert(
            "802-11-wireless-security",
            HashMap::from([
                ("key-mgmt", Value::from(key_mgmt)),
                ("psk", Value::from(password)),
            ]),
        );
    }
    settings
}

/// A visible network's profile with the password alone, as `nmcli device
/// wifi connect` makes it: `NetworkManager` completes the key management
/// from the access point it activates on (WPA2's PSK, WPA3's SAE, or a
/// transition network's). A fixed WPA-PSK failed a WPA3-only network at
/// once, read as a wrong password.
fn visible_wifi_settings<'a>(ssid: &'a str, password: &'a str) -> Settings<'a> {
    let mut settings = wifi_settings(ssid, None, password, false);
    settings.insert(
        "802-11-wireless-security",
        HashMap::from([("psk", Value::from(password))]),
    );
    settings
}

fn hotspot_settings<'a>(ssid: &'a str, password: &'a str) -> Settings<'a> {
    let mut settings = HashMap::from([
        (
            "connection",
            HashMap::from([
                ("type", Value::from("802-11-wireless")),
                ("uuid", Value::from(HOTSPOT_UUID)),
                ("id", Value::from("Marathon hotspot")),
                ("autoconnect", Value::from(false)),
            ]),
        ),
        (
            "802-11-wireless",
            HashMap::from([
                ("ssid", Value::from(ssid.as_bytes())),
                ("mode", Value::from("ap")),
                ("band", Value::from("bg")),
            ]),
        ),
        ("ipv4", HashMap::from([("method", Value::from("shared"))])),
        ("ipv6", HashMap::from([("method", Value::from("ignore"))])),
    ]);
    if password.chars().count() >= 8 {
        settings.insert(
            "802-11-wireless-security",
            HashMap::from([
                ("key-mgmt", Value::from("wpa-psk")),
                ("psk", Value::from(password)),
            ]),
        );
    }
    settings
}

/// The kernel makes UUIDs; no crate needed for one per new profile.
pub(crate) fn new_uuid() -> String {
    io::read("/proc/sys/kernel/random/uuid").unwrap_or_default()
}

fn security(wpa_flags: u32, rsn_flags: u32) -> &'static str {
    if rsn_flags != 0 {
        "WPA2/WPA3"
    } else if wpa_flags != 0 {
        "WPA"
    } else {
        "Open"
    }
}

/// What the person reads when `NetworkManager` refuses an activation.
fn activation_error(name: &str, message: &str) -> String {
    if name.contains("InvalidArgs") || message.contains("not allowed") {
        fl!("network-rejected")
    } else if ["secrets-required", "no-secrets", "not authorized"]
        .iter()
        .any(|m| message.contains(m))
    {
        fl!("network-wrong-password")
    } else if message.contains("timeout") {
        fl!("network-timeout")
    } else if message.contains("not-found") {
        fl!("network-not-found")
    } else if !message.is_empty() {
        fl!("network-failed-because", message = message)
    } else {
        fl!("network-failed-named", name = name)
    }
}

/// An active connection's reason for going down, for the person.
fn deactivation_error(reason: u32) -> String {
    const CONNECT_TIMEOUT: u32 = 6;
    const NO_SECRETS: u32 = 9;
    const LOGIN_FAILED: u32 = 10;
    match reason {
        NO_SECRETS | LOGIN_FAILED => fl!("network-wrong-password"),
        CONNECT_TIMEOUT => fl!("network-timeout"),
        _ => fl!("network-couldnt-connect"),
    }
}

/// Taps on notifications; the actor keeps those on its own.
async fn follow_taps(session: zbus::Connection, taps: Sender<u32>) {
    let actions = async {
        NotificationsProxy::new(&session)
            .await?
            .receive_action_invoked()
            .await
    };
    let mut actions = match actions.await {
        Ok(actions) => actions,
        Err(e) => return log::warn("network", format_args!("no notification actions: {e}")),
    };
    while let Some(signal) = actions.next().await {
        if let Ok(args) = signal.args() {
            taps.try_send(args.id).ok();
        }
    }
}

/// Whether a device state ends the attempt. A new profile passes through
/// need-auth with no reason before its stored key is tried.
fn device_state_failure(state: u32, reason: u32) -> Option<String> {
    const REASON_NONE: u32 = 0;
    match state {
        DEVICE_FAILED => Some(device_failure(reason)),
        DEVICE_NEED_AUTH if reason != REASON_NONE => Some(fl!("network-wrong-password")),
        _ => None,
    }
}

/// A Wi-Fi device's reason for failing a connection, for the person.
fn device_failure(reason: u32) -> String {
    const IP_CONFIG_UNAVAILABLE: u32 = 5;
    const SUPPLICANT_DISCONNECT: u32 = 8;
    const SUPPLICANT_TIMEOUT: u32 = 11;
    const SSID_NOT_FOUND: u32 = 53;
    match reason {
        // A disconnect during the handshake is how a wrong WPA key shows.
        REASON_NO_SECRETS | SUPPLICANT_DISCONNECT => fl!("network-wrong-password"),
        SUPPLICANT_TIMEOUT => fl!("network-timeout"),
        SSID_NOT_FOUND => fl!("network-not-found"),
        IP_CONFIG_UNAVAILABLE => fl!("network-no-address"),
        _ => fl!("network-couldnt-connect"),
    }
}

/// How long to leave a saved network that failed: 30 s, doubling to half an hour.
fn retry_wait(failures: u32) -> Duration {
    Duration::from_secs((30 << failures.min(6)).min(1800))
}

fn connectivity_name(state: u32) -> &'static str {
    match state {
        1 => "none",
        CONNECTIVITY_PORTAL => "portal",
        3 => "limited",
        4 => "full",
        _ => "",
    }
}

/// An SSID's bytes as text, without the NULs a hidden network pads it with:
/// a bus drops the connection that sends a string holding one.
pub(crate) fn ssid_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace('\0', "")
}

/// The strongest access point per SSID, connected first, then by strength.
fn merge(mut aps: Vec<AccessPoint>) -> Vec<AccessPoint> {
    aps.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then(b.strength.cmp(&a.strength))
    });
    let mut seen = std::collections::HashSet::new();
    aps.retain(|n| seen.insert(n.ssid.clone()));
    aps
}

type Qt = cxx_qt::CxxQtThread<Network>;

enum Event {
    Command(Command),
    Closed,
    WirelessEnabled(bool),
    WwanEnabled(bool),
    ActiveChanged,
    // Adapters can appear after start: firmware loads late, USB is replugged.
    DevicesChanged,
    ActiveState {
        path: OwnedObjectPath,
        state: u32,
        reason: u32,
    },
    Saved,
    Strength {
        path: OwnedObjectPath,
        strength: u8,
    },
    Rescan,
    Connectivity(u32),
    DeviceState {
        path: OwnedObjectPath,
        state: u32,
        reason: u32,
    },
    /// A requested connection still hasn't ended this long after it began.
    ConnectTimeout(OwnedObjectPath),
    /// Time to read the active connections again (`Actor::links_soon`).
    LinksDue,
    /// Time to try the saved networks again (`Actor::retry_later`).
    RetryDue,
    PortalRecheck,
    /// A notification was tapped or one of its actions chosen.
    NoticeAction(u32),
}

struct Pending {
    ssid: String,
    path: Option<OwnedObjectPath>,
    cancelled: bool,
}

struct Actor {
    qt: Qt,
    bus: zbus::Connection,
    nm: NmProxy<'static>,
    wifi_device: Option<OwnedObjectPath>,
    saved: HashMap<String, Vec<OwnedObjectPath>>,
    networks: Vec<AccessPoint>,
    links: Links,
    active_ap: Option<OwnedObjectPath>,
    pending: Option<Pending>,
    connectivity: u32,
    /// The "Sign in to <network>" notification while a portal stands in the way.
    portal_notice: u32,
    hotspot: Option<OwnedObjectPath>,
    hotspot_active: bool,
    rescan: Sender<Event>,
    /// The Bluetooth adapters airplane mode powered off, to power back on.
    airplane_bluetooth: Vec<OwnedObjectPath>,
    /// A read of the active connections is on its way.
    links_due: bool,
    /// Failures since Wi-Fi last connected, and whether a retry is on its way.
    wifi_failures: u32,
    retry_due: bool,
}

async fn run(qt: Qt, commands: Receiver<Command>, taps: Receiver<u32>) {
    let bus = match io::system_bus().await {
        Ok(bus) => bus,
        Err(e) => return log::warn("network", format_args!("no system bus: {e}")),
    };
    let nm = match NmProxy::new(&bus).await {
        Ok(nm) => nm,
        Err(e) => return log::warn("network", format_args!("no NetworkManager: {e}")),
    };
    let (rescan, rescans) = async_channel::bounded(4);
    let mut actor = Actor {
        qt,
        bus,
        nm,
        wifi_device: None,
        saved: HashMap::new(),
        networks: Vec::new(),
        links: Links::default(),
        active_ap: None,
        pending: None,
        connectivity: 0,
        portal_notice: 0,
        hotspot: None,
        hotspot_active: false,
        rescan,
        airplane_bluetooth: Vec::new(),
        links_due: false,
        wifi_failures: 0,
        retry_due: false,
    };
    let events = commands
        .map(Event::Command)
        .chain(stream::once(Event::Closed))
        .or(actor.nm_events().await)
        .or(actor.signal_events().await)
        .or(taps.map(Event::NoticeAction))
        .or(rescans)
        .or(Timer::interval(Duration::from_secs(30)).map(|_| Event::Rescan))
        .or(Timer::interval(Duration::from_secs(15)).map(|_| Event::PortalRecheck));
    let mut events = std::pin::pin!(events);
    // Read once listening: a link that came up in between would stay unseen.
    actor.start().await;
    while let Some(event) = events.next().await {
        match event {
            Event::Command(command) => actor.handle(command).await,
            Event::Closed => break,
            Event::WirelessEnabled(enabled) => {
                if enabled {
                    actor.retry_saved().await;
                }
                actor
                    .qt
                    .queue(move |obj| obj.apply_wifi_enabled(enabled))
                    .ok();
            }
            Event::WwanEnabled(wwan) => actor.publish_wwan(wwan),
            Event::ActiveChanged => actor.links_soon(),
            Event::LinksDue => actor.links_now().await,
            Event::RetryDue => {
                actor.retry_due = false;
                actor.retry_saved().await;
            }
            Event::DevicesChanged => {
                actor.detect_hardware().await;
                actor.scan().await;
            }
            Event::ActiveState {
                path,
                state,
                reason,
            } => actor.on_active_state(&path, state, reason),
            Event::Saved => actor.refresh_saved().await,
            Event::Strength { path, strength } => {
                if actor.active_ap.as_ref() == Some(&path) {
                    actor.qt.queue(move |obj| obj.apply_strength(strength)).ok();
                }
            }
            // Nobody sees the list with the screen off.
            Event::Rescan if crate::display::screen_on() => actor.scan().await,
            Event::Connectivity(state) => actor.publish_connectivity(state).await,
            Event::DeviceState {
                path,
                state,
                reason,
            } => actor.on_device_state(&path, state, reason).await,
            Event::ConnectTimeout(path) => actor.on_connect_timeout(&path).await,
            // Behind a portal, so its sign-in is noticed within seconds.
            Event::PortalRecheck
                if actor.connectivity == CONNECTIVITY_PORTAL && crate::display::screen_on() =>
            {
                actor.check_connectivity().await;
            }
            Event::NoticeAction(id) if id != 0 && id == actor.portal_notice => {
                actor.open_portal().await;
            }
            Event::Rescan | Event::PortalRecheck | Event::NoticeAction(_) => {}
        }
    }
}

impl Actor {
    async fn props(&self, path: &OwnedObjectPath) -> Option<PropertiesProxy<'static>> {
        PropertiesProxy::builder(&self.bus)
            .destination(NM)
            .path(path.clone())
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .ok()
    }

    async fn get_all(
        &self,
        path: &OwnedObjectPath,
        interface: &'static str,
    ) -> HashMap<String, OwnedValue> {
        let Some(props) = self.props(path).await else {
            return HashMap::new();
        };
        let Ok(interface) = InterfaceName::try_from(interface) else {
            return HashMap::new();
        };
        props.get_all(interface).await.unwrap_or_default()
    }

    async fn detect_hardware(&mut self) {
        let devices = match self.nm.get_devices().await {
            Ok(d) => d,
            Err(e) => return log::warn("network", format_args!("no devices: {e}")),
        };
        let (mut wifi, mut bluetooth) = (false, false);
        self.wifi_device = None;
        for path in devices {
            let Ok(device) = DeviceProxy::builder(&self.bus)
                .path(path.clone())
                .cache_properties(zbus::proxy::CacheProperties::No)
                .build()
                .await
            else {
                continue;
            };
            match device.device_type().await {
                Ok(WIFI) => {
                    wifi = true;
                    self.wifi_device = Some(path);
                }
                Ok(BLUETOOTH) => bluetooth = true,
                _ => {}
            }
        }
        self.qt
            .queue(move |obj| obj.apply_hardware(wifi, bluetooth))
            .ok();
    }

    async fn handle(&mut self, command: Command) {
        match command {
            Command::Wifi(enabled) => {
                // WirelessEnabled is the wlan-only switch; Enable() would
                // sleep the modem and ethernet too.
                let result = self.nm.set_wireless_enabled(enabled).await;
                let now = if let Err(e) = result {
                    log::warn("network", format_args!("WirelessEnabled: {e}"));
                    let message = if enabled {
                        fl!("wifi-enable-failed")
                    } else {
                        fl!("wifi-disable-failed")
                    };
                    self.qt
                        .queue(move |obj| obj.network_error(&QString::from(&message)))
                        .ok();
                    !enabled
                } else {
                    enabled
                };
                self.qt.queue(move |obj| obj.apply_wifi_enabled(now)).ok();
            }
            Command::Scan => self.request_scan().await,
            Command::Connect { ssid, password } => self.connect(ssid, &password).await,
            Command::ConnectHidden {
                ssid,
                security,
                password,
            } => {
                self.forget(&ssid).await;
                let key_mgmt = (security != "none").then_some(security.as_str());
                let settings = wifi_settings(&ssid, key_mgmt, &password, true);
                self.add_and_activate(ssid.clone(), settings).await;
            }
            Command::Disconnect => {
                let Some(path) = self.wifi_device.clone() else {
                    return;
                };
                let disconnected = match DeviceProxy::builder(&self.bus)
                    .path(path)
                    .cache_properties(zbus::proxy::CacheProperties::No)
                    .build()
                    .await
                {
                    Ok(device) => device.disconnect().await,
                    Err(e) => Err(e),
                };
                if let Err(e) = disconnected {
                    log::warn("network", format_args!("disconnect: {e}"));
                    self.qt
                        .queue(|obj| {
                            obj.network_error(&QString::from(fl!("wifi-disconnect-failed")));
                        })
                        .ok();
                }
            }
            Command::CancelPending => {
                if let Some(pending) = &mut self.pending {
                    match pending.path.take() {
                        Some(path) => {
                            self.pending = None;
                            if let Err(e) = self.nm.deactivate_connection(&path).await {
                                log::warn("network", format_args!("cancel connect: {e}"));
                            }
                        }
                        // The activation reply is still on its way.
                        None => pending.cancelled = true,
                    }
                }
            }
            Command::Forget(ssid) => self.forget(&ssid).await,
            Command::CheckConnectivity => self.check_connectivity().await,
            Command::OpenPortal => self.open_portal().await,
            Command::Airplane(enabled) => self.airplane(enabled).await,
            Command::CreateHotspot { ssid, password } => {
                self.create_hotspot(&ssid, &password).await;
            }
            Command::StopHotspot => {
                if let Some(path) = self.hotspot.take() {
                    if let Err(e) = self.nm.deactivate_connection(&path).await {
                        log::warn("network", format_args!("hotspot stop: {e}"));
                    }
                }
                self.set_hotspot(false);
            }
        }
    }

    // Through the radios' own services: the shell can't write rfkill, and
    // a modem need not have a switch at all.
    async fn airplane(&mut self, enabled: bool) {
        if let Err(e) = self.nm.set_wireless_enabled(!enabled).await {
            log::warn("network", format_args!("WirelessEnabled: {e}"));
        }
        if let Err(e) = self.nm.set_wwan_enabled(!enabled).await {
            log::warn("network", format_args!("WwanEnabled: {e}"));
        }
        let adapters = if enabled {
            let mut powered = Vec::new();
            for adapter in self.bluetooth_adapters().await {
                if self.bluetooth_powered(&adapter).await {
                    powered.push(adapter);
                }
            }
            self.airplane_bluetooth.clone_from(&powered);
            powered
        } else {
            std::mem::take(&mut self.airplane_bluetooth)
        };
        for adapter in adapters {
            if let Err(e) = self.set_bluetooth_powered(&adapter, !enabled).await {
                log::warn("network", format_args!("Bluetooth Powered: {e}"));
            }
        }
    }

    async fn bluetooth_adapters(&self) -> Vec<OwnedObjectPath> {
        let objects = async {
            fdo::ObjectManagerProxy::builder(&self.bus)
                .destination("org.bluez")
                .path("/")
                .build()
                .await?
                .get_managed_objects()
                .await
                .map_err(zbus::Error::from)
        };
        objects.await.map_or_default(|objects| {
            objects
                .into_iter()
                .filter(|(_, interfaces)| interfaces.keys().any(|i| i.as_str() == BLUEZ_ADAPTER))
                .map(|(path, _)| path)
                .collect()
        })
    }

    async fn bluetooth_props(
        &self,
        adapter: &ObjectPath<'_>,
    ) -> zbus::Result<PropertiesProxy<'static>> {
        PropertiesProxy::builder(&self.bus)
            .destination("org.bluez")
            .path(adapter.to_owned())
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
    }

    async fn bluetooth_powered(&self, adapter: &ObjectPath<'_>) -> bool {
        let powered = async {
            let value = self
                .bluetooth_props(adapter)
                .await?
                .get(
                    InterfaceName::from_static_str_unchecked(BLUEZ_ADAPTER),
                    "Powered",
                )
                .await?;
            Ok::<_, zbus::Error>(bool::try_from(&value).unwrap_or(false))
        };
        powered.await.unwrap_or(false)
    }

    async fn set_bluetooth_powered(&self, adapter: &ObjectPath<'_>, on: bool) -> zbus::Result<()> {
        self.bluetooth_props(adapter)
            .await?
            .set(
                InterfaceName::from_static_str_unchecked(BLUEZ_ADAPTER),
                "Powered",
                &Value::from(on),
            )
            .await
            .map_err(zbus::Error::from)
    }

    async fn wireless(&self) -> Option<WirelessProxy<'static>> {
        let path = self.wifi_device.clone()?;
        WirelessProxy::builder(&self.bus)
            .path(path)
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .ok()
    }

    async fn request_scan(&mut self) {
        let Some(wireless) = self.wireless().await else {
            return;
        };
        // The list comes back once NetworkManager has heard the new beacons.
        let delay = match wireless.request_scan(HashMap::new()).await {
            Ok(()) => Duration::from_secs(2),
            Err(e) => {
                log::warn("network", format_args!("scan: {e}"));
                self.qt
                    .queue(|obj| obj.network_error(&QString::from(fl!("wifi-scan-failed"))))
                    .ok();
                Duration::from_millis(250)
            }
        };
        let rescan = self.rescan.clone();
        io::spawn(async move {
            Timer::after(delay).await;
            rescan.send(Event::Rescan).await.ok();
        });
    }

    async fn scan(&mut self) {
        let Some(wireless) = self.wireless().await else {
            return;
        };
        let Ok(paths) = wireless.get_all_access_points().await else {
            return;
        };
        let mut aps = Vec::with_capacity(paths.len());
        for path in paths {
            let props = self.get_all(&path, ACCESS_POINT).await;
            let get_u32 = |k: &str| {
                props
                    .get(k)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0)
            };
            let ssid = props
                .get("Ssid")
                .and_then(|v| Vec::<u8>::try_from(v.try_clone().ok()?).ok())
                .map_or_default(|b| ssid_text(&b));
            if ssid.is_empty() {
                continue;
            }
            let strength = props
                .get("Strength")
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or(0);
            aps.push(AccessPoint {
                connected: self.links.wifi.as_deref() == Some(ssid.as_str()),
                known: self.saved.contains_key(&ssid),
                ssid,
                strength,
                security: security(get_u32("WpaFlags"), get_u32("RsnFlags")),
                frequency: get_u32("Frequency"),
                path: path.to_string(),
            });
        }
        self.networks = merge(aps);
        self.publish_networks();
    }

    fn publish_wwan(&self, wwan: bool) {
        self.qt.queue(move |obj| obj.apply_airplane(!wwan)).ok();
    }

    fn publish_networks(&self) {
        let networks = self.networks.clone();
        self.qt.queue(move |obj| obj.apply_networks(&networks)).ok();
    }

    /// Reads the active connections once their changes settle: a modem that
    /// keeps failing to attach replaces its connection many times a second,
    /// and each read is a call per connection.
    fn links_soon(&mut self) {
        if std::mem::replace(&mut self.links_due, true) {
            return;
        }
        let due = self.rescan.clone();
        io::spawn(async move {
            Timer::after(LINKS_SETTLE).await;
            due.send(Event::LinksDue).await.ok();
        });
    }

    /// What the shell shows from the start: the hardware, the radios'
    /// switches, the links, the saved networks, a scan, connectivity.
    async fn start(&mut self) {
        self.detect_hardware().await;
        if let Ok(enabled) = self.nm.wireless_enabled().await {
            self.qt
                .queue(move |obj| obj.apply_wifi_enabled(enabled))
                .ok();
        }
        if let Ok(wwan) = self.nm.wwan_enabled().await {
            self.publish_wwan(wwan);
        }
        self.refresh_links().await;
        self.refresh_saved().await;
        self.scan().await;
        if let Ok(state) = self.nm.connectivity().await {
            self.publish_connectivity(state).await;
        }
    }

    async fn links_now(&mut self) {
        self.links_due = false;
        self.refresh_links().await;
    }

    async fn refresh_links(&mut self) {
        let mut links = Links::default();
        for path in self.nm.active_connections().await.unwrap_or_default() {
            let props = self.get_all(&path, ACTIVE).await;
            let text = |k: &str| {
                props
                    .get(k)
                    .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                    .unwrap_or_default()
            };
            if props.get("State").and_then(|v| u32::try_from(v).ok()) != Some(ACTIVATED) {
                continue;
            }
            match text("Type").as_str() {
                "802-11-wireless" => {
                    links.wifi = Some(text("Id"));
                    links.wifi_device = props
                        .get("Devices")
                        .and_then(|v| Vec::<OwnedObjectPath>::try_from(v.try_clone().ok()?).ok())
                        .and_then(|d| d.into_iter().next());
                }
                "802-3-ethernet" => links.ethernet = Some(text("Id")),
                _ => {}
            }
        }
        if let (Some(pending), Some(ssid)) = (&self.pending, &links.wifi) {
            if &pending.ssid == ssid {
                self.pending = None;
                self.qt.queue(Network::connection_success).ok();
            }
        }
        if links != self.links {
            self.links = links.clone();
            self.qt.queue(move |obj| obj.apply_links(links)).ok();
            for n in &mut self.networks {
                n.connected = self.links.wifi.as_deref() == Some(n.ssid.as_str());
            }
            self.publish_networks();
        }
        self.follow_access_point().await;
    }

    async fn follow_access_point(&mut self) {
        let Some(device) = self.links.wifi_device.clone() else {
            self.active_ap = None;
            return;
        };
        let Ok(wireless) = WirelessProxy::builder(&self.bus)
            .path(device)
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
        else {
            return;
        };
        let Ok(ap) = wireless.active_access_point().await else {
            return;
        };
        if ap.as_str() == "/" {
            return;
        }
        let props = self.get_all(&ap, ACCESS_POINT).await;
        if let Some(strength) = props.get("Strength").and_then(|v| u8::try_from(v).ok()) {
            self.qt.queue(move |obj| obj.apply_strength(strength)).ok();
        }
        self.active_ap = Some(ap);
    }

    async fn refresh_saved(&mut self) {
        let Ok(settings) = NmSettingsProxy::new(&self.bus).await else {
            return;
        };
        let Ok(paths) = settings.list_connections().await else {
            return;
        };
        let mut saved: HashMap<String, Vec<OwnedObjectPath>> = HashMap::new();
        for path in paths {
            let Ok(connection) = SavedConnectionProxy::builder(&self.bus)
                .path(path.clone())
                .build()
                .await
            else {
                continue;
            };
            let Ok(all) = connection.get_settings().await else {
                continue;
            };
            let Some(wireless) = all.get("802-11-wireless") else {
                continue;
            };
            let mode = wireless
                .get("mode")
                .and_then(|v| String::try_from(v.try_clone().ok()?).ok());
            if mode.as_deref() == Some("ap") {
                continue;
            }
            let ssid = wireless
                .get("ssid")
                .and_then(|v| Vec::<u8>::try_from(v.try_clone().ok()?).ok())
                .map_or_default(|b| ssid_text(&b));
            if !ssid.is_empty() {
                saved.entry(ssid).or_default().push(path);
            }
        }
        self.saved = saved;
        for n in &mut self.networks {
            n.known = self.saved.contains_key(&n.ssid);
        }
        self.publish_networks();
    }

    async fn forget(&mut self, ssid: &str) {
        for path in self.saved.remove(ssid).unwrap_or_default() {
            if let Ok(connection) = SavedConnectionProxy::builder(&self.bus)
                .path(path)
                .build()
                .await
            {
                if let Err(e) = connection.delete().await {
                    log::warn("network", format_args!("forget {ssid}: {e}"));
                }
            }
        }
    }

    async fn connect(&mut self, ssid: String, password: &str) {
        let (Some(device), Some(ap)) = (
            self.wifi_device.clone(),
            self.networks.iter().find(|n| n.ssid == ssid),
        ) else {
            let message = if self.wifi_device.is_none() {
                fl!("wifi-unavailable")
            } else {
                fl!("network-not-found")
            };
            self.qt
                .queue(move |obj| obj.connection_failed(&QString::from(message)))
                .ok();
            return;
        };
        let (ap_path, secured) = (ap.path.clone(), ap.security != "Open");
        let saved = self.saved.get(&ssid).cloned().unwrap_or_default();
        if let (Some(profile), true) = (saved.first(), password.is_empty()) {
            let Ok(ap_path) = ObjectPath::try_from(ap_path.as_str()) else {
                return;
            };
            let result = self
                .nm
                .activate_connection(profile, &device, &ap_path)
                .await;
            self.on_activating(ssid, result).await;
            return;
        }
        // A new password replaces the saved profile instead of adding another.
        self.forget(&ssid).await;
        let settings = if secured && !password.is_empty() {
            visible_wifi_settings(&ssid, password)
        } else {
            wifi_settings(&ssid, None, password, false)
        };
        let Ok(ap_path) = ObjectPath::try_from(ap_path.as_str()) else {
            return;
        };
        let result = self
            .nm
            .add_and_activate_connection(settings, &device, &ap_path)
            .await
            .map(|(_, active)| active);
        self.on_activating(ssid, result).await;
    }

    async fn add_and_activate(&mut self, ssid: String, settings: Settings<'_>) {
        let Some(device) = self.wifi_device.clone() else {
            self.qt
                .queue(|obj| obj.connection_failed(&QString::from("WiFi not available")))
                .ok();
            return;
        };
        let result = self
            .nm
            .add_and_activate_connection(
                settings,
                &device,
                &ObjectPath::from_static_str_unchecked("/"),
            )
            .await
            .map(|(_, active)| active);
        self.on_activating(ssid, result).await;
    }

    // Accepted only: authentication and DHCP haven't run. The active
    // connection's state says how it ends.
    async fn on_activating(&mut self, ssid: String, result: zbus::Result<OwnedObjectPath>) {
        let cancelled = self
            .pending
            .as_ref()
            .is_some_and(|p| p.cancelled && p.ssid == ssid);
        match result {
            Err(e) => {
                self.pending = None;
                if !cancelled {
                    let message = match &e {
                        zbus::Error::MethodError(name, text, _) => {
                            activation_error(name.as_str(), text.as_deref().unwrap_or(""))
                        }
                        other => activation_error("", &other.to_string()),
                    };
                    log::warn("network", format_args!("activation failed: {e}"));
                    self.qt
                        .queue(move |obj| obj.connection_failed(&QString::from(message.as_str())))
                        .ok();
                }
            }
            Ok(path) if cancelled => {
                self.pending = None;
                self.nm.deactivate_connection(&path).await.ok();
            }
            Ok(path) => {
                let (timeout, watched) = (self.rescan.clone(), path.clone());
                io::spawn(async move {
                    Timer::after(CONNECT_TIMEOUT).await;
                    timeout.send(Event::ConnectTimeout(watched)).await.ok();
                });
                self.pending = Some(Pending {
                    ssid,
                    path: Some(path),
                    cancelled: false,
                });
                self.refresh_links().await;
            }
        }
    }

    fn on_active_state(&mut self, path: &OwnedObjectPath, state: u32, reason: u32) {
        if self.hotspot.as_ref() == Some(path) {
            self.on_hotspot_state(state);
        }
        let pending_here = self.pending.as_ref().and_then(|p| p.path.as_ref()) == Some(path);
        // By the active connection itself: its profile may not be named for the SSID.
        if pending_here && state == ACTIVATED {
            self.pending = None;
            self.qt.queue(Network::connection_success).ok();
        }
        if pending_here && state == DEACTIVATED {
            self.pending = None;
            self.qt
                .queue(move |obj| obj.connection_failed(&QString::from(deactivation_error(reason))))
                .ok();
        }
        self.links_soon();
    }

    // The device says why a connection failed (wrong key, no network, no
    // address), and asks for secrets when a saved key is rejected, where the
    // active connection would only wait.
    async fn on_device_state(&mut self, path: &OwnedObjectPath, state: u32, reason: u32) {
        if self.wifi_device.as_ref() != Some(path) {
            return;
        }
        if state == DEVICE_ACTIVATED {
            self.wifi_failures = 0;
        }
        let Some(message) = device_state_failure(state, reason) else {
            return;
        };
        let Some(active) = self.pending.as_mut().and_then(|p| p.path.take()) else {
            if state == DEVICE_FAILED && reason == REASON_NO_SECRETS {
                self.retry_later();
            }
            return;
        };
        self.pending = None;
        self.nm.deactivate_connection(&active).await.ok();
        self.qt
            .queue(move |obj| obj.connection_failed(&QString::from(message.as_str())))
            .ok();
    }

    fn retry_later(&mut self) {
        if std::mem::replace(&mut self.retry_due, true) {
            return;
        }
        let (due, wait) = (self.rescan.clone(), retry_wait(self.wifi_failures));
        self.wifi_failures += 1;
        io::spawn(async move {
            Timer::after(wait).await;
            due.send(Event::RetryDue).await.ok();
        });
    }

    /// `NetworkManager` takes a network that didn't answer for one with a wrong
    /// password, and never joins it by itself again, not even after Wi-Fi is
    /// turned off and on. It tries again when a secret agent registers.
    async fn retry_saved(&self) {
        let retried = async {
            let agents = AgentManagerProxy::new(&self.bus).await?;
            agents.register("org.marathonos.Shell").await?;
            agents.unregister().await
        };
        if let Err(e) = retried.await {
            log::warn(
                "network",
                format_args!("can't retry the saved networks: {e}"),
            );
        }
    }

    async fn on_connect_timeout(&mut self, path: &OwnedObjectPath) {
        if self.pending.as_ref().and_then(|p| p.path.as_ref()) != Some(path) {
            return;
        }
        self.pending = None;
        self.nm.deactivate_connection(path).await.ok();
        self.qt
            .queue(|obj| obj.connection_failed(&QString::from(fl!("network-timeout"))))
            .ok();
    }

    async fn publish_connectivity(&mut self, state: u32) {
        self.connectivity = state;
        let url = self.nm.connectivity_check_uri().await.unwrap_or_default();
        self.qt
            .queue(move |obj| obj.apply_connectivity(state, &url))
            .ok();
        self.update_portal_notice().await;
    }

    // Posted while a portal stands between the connected Wi-Fi and the
    // internet, withdrawn once it is gone; tapping it opens the sign-in.
    async fn update_portal_notice(&mut self) {
        let wanted = (self.connectivity == CONNECTIVITY_PORTAL)
            .then(|| self.links.wifi.clone())
            .flatten();
        let notices = async { NotificationsProxy::new(&io::session_bus().await?).await };
        let Ok(notices) = notices.await else {
            return;
        };
        match wanted {
            Some(ssid) if self.portal_notice == 0 => {
                let sign_in = fl!("network-portal-sign-in");
                let sent = notices
                    .notify(
                        &fl!("network-portal-app"),
                        0,
                        "wifi-high",
                        &fl!("network-portal-title", ssid = ssid),
                        &fl!("network-portal-body"),
                        &["default", sign_in.as_str(), "sign-in", sign_in.as_str()],
                        HashMap::new(),
                        0,
                    )
                    .await;
                match sent {
                    Ok(id) => self.portal_notice = id,
                    Err(e) => log::warn("network", format_args!("portal notice: {e}")),
                }
            }
            None if self.portal_notice != 0 => {
                notices.close_notification(self.portal_notice).await.ok();
                self.portal_notice = 0;
            }
            _ => {}
        }
    }

    async fn check_connectivity(&mut self) {
        match self.nm.check_connectivity().await {
            Ok(state) => self.publish_connectivity(state).await,
            Err(e) => log::warn("network", format_args!("CheckConnectivity: {e}")),
        }
    }

    // The check page over plain HTTP, which the portal intercepts with its
    // sign-in: in Pacific (D-Bus starts it), else Marathon's browser.
    async fn open_portal(&self) {
        let url = self.nm.connectivity_check_uri().await.unwrap_or_default();
        if url.is_empty() {
            log::warn("network", "no connectivity check URL to open a portal with");
            return;
        }
        let pacific = match io::session_bus().await {
            Ok(bus) => bus
                .call_method(
                    Some("org.shipwright.pacific.ui"),
                    "/ui",
                    Some("org.shipwright.pacific.ui"),
                    "openUrl",
                    &(vec![url.as_str()],),
                )
                .await
                .is_ok(),
            Err(_) => false,
        };
        if !pacific {
            self.qt.queue(move |obj| obj.open_in_browser(&url)).ok();
        }
    }

    async fn create_hotspot(&mut self, ssid: &str, password: &str) {
        let Some(device) = self.wifi_device.clone() else {
            self.qt
                .queue(|obj| obj.hotspot_failed(&QString::from("Wi-Fi is not available")))
                .ok();
            return;
        };
        let no_ap = ObjectPath::from_static_str_unchecked("/");
        // One saved profile under a fixed UUID, updated and reactivated each time.
        let profile = match NmSettingsProxy::new(&self.bus).await {
            Ok(settings) => settings.get_connection_by_uuid(HOTSPOT_UUID).await.ok(),
            Err(_) => None,
        };
        let activated = match profile {
            Some(profile) => {
                let updated = match SavedConnectionProxy::builder(&self.bus)
                    .path(profile.clone())
                    .build()
                    .await
                {
                    Ok(saved) => saved.update(hotspot_settings(ssid, password)).await,
                    Err(e) => Err(e),
                };
                match updated {
                    Ok(()) => self.nm.activate_connection(&profile, &device, &no_ap).await,
                    Err(e) => Err(e),
                }
            }
            None => self
                .nm
                .add_and_activate_connection(hotspot_settings(ssid, password), &device, &no_ap)
                .await
                .map(|(_, active)| active),
        };
        match activated {
            Ok(path) => {
                let state = self
                    .get_all(&path, ACTIVE)
                    .await
                    .get("State")
                    .and_then(|v| u32::try_from(v).ok());
                self.hotspot = Some(path);
                self.on_hotspot_state(state.unwrap_or(0));
            }
            Err(e) => {
                log::warn("network", format_args!("hotspot: {e}"));
                let message = e.to_string();
                self.qt
                    .queue(move |obj| obj.hotspot_failed(&QString::from(message.as_str())))
                    .ok();
            }
        }
    }

    fn on_hotspot_state(&mut self, state: u32) {
        match state {
            ACTIVATED => self.set_hotspot(true),
            DEACTIVATED => {
                let was_active = self.hotspot_active;
                self.hotspot = None;
                self.set_hotspot(false);
                if !was_active {
                    self.qt
                        .queue(|obj| {
                            obj.hotspot_failed(&QString::from(fl!("hotspot-failed")));
                        })
                        .ok();
                }
            }
            _ => {}
        }
    }

    fn set_hotspot(&mut self, active: bool) {
        self.hotspot_active = active;
        self.qt.queue(move |obj| obj.apply_hotspot(active)).ok();
    }

    // NetworkManager's own properties, as zbus's cache sees them change.
    async fn nm_events(&self) -> stream::Boxed<Event> {
        let enabled = self
            .nm
            .receive_wireless_enabled_changed()
            .await
            .then(|change| async move { change.get().await.ok().map(Event::WirelessEnabled) })
            .filter_map(|event| event);
        let wwan = self
            .nm
            .receive_wwan_enabled_changed()
            .await
            .then(|change| async move { change.get().await.ok().map(Event::WwanEnabled) })
            .filter_map(|event| event);
        let active = self
            .nm
            .receive_active_connections_changed()
            .await
            .map(|_| Event::ActiveChanged);
        let devices = self
            .nm
            .receive_devices_changed()
            .await
            .map(|_| Event::DevicesChanged);
        let connectivity = self
            .nm
            .receive_connectivity_changed()
            .await
            .then(|change| async move { change.get().await.ok().map(Event::Connectivity) })
            .filter_map(|event| event);
        enabled
            .or(wwan)
            .or(active)
            .or(devices)
            .or(connectivity)
            .boxed()
    }

    // Signals from objects that come and go: every active connection's
    // state, saved profiles, and access points' strength.
    async fn signal_events(&self) -> stream::Boxed<Event> {
        let rule = |interface: &'static str, member: &'static str, namespace: &'static str| {
            MatchRule::builder()
                .msg_type(MessageType::Signal)
                .sender(NM)
                .interface(interface)
                .member(member)
                .path_namespace(namespace)
                .build()
        };
        let mut merged = stream::empty().boxed();
        if let Ok(rule) = rule(
            ACTIVE,
            "StateChanged",
            "/org/freedesktop/NetworkManager/ActiveConnection",
        ) {
            if let Ok(s) =
                MessageStream::for_match_rule(rule, &self.bus, std::num::NonZeroUsize::new(64))
                    .await
            {
                let states = s.filter_map(|m| {
                    let m = m.ok()?;
                    let path = OwnedObjectPath::from(m.header().path()?.clone());
                    let (state, reason): (u32, u32) = m.body().deserialize().ok()?;
                    Some(Event::ActiveState {
                        path,
                        state,
                        reason,
                    })
                });
                merged = merged.or(states).boxed();
            }
        }
        if let Ok(rule) = rule(
            DEVICE,
            "StateChanged",
            "/org/freedesktop/NetworkManager/Devices",
        ) {
            if let Ok(s) =
                MessageStream::for_match_rule(rule, &self.bus, std::num::NonZeroUsize::new(64))
                    .await
            {
                let states = s.filter_map(|m| {
                    let m = m.ok()?;
                    let path = OwnedObjectPath::from(m.header().path()?.clone());
                    let (state, _, reason): (u32, u32, u32) = m.body().deserialize().ok()?;
                    Some(Event::DeviceState {
                        path,
                        state,
                        reason,
                    })
                });
                merged = merged.or(states).boxed();
            }
        }
        if let Ok(rule) = rule(
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            "/org/freedesktop/NetworkManager/AccessPoint",
        ) {
            if let Ok(s) =
                MessageStream::for_match_rule(rule, &self.bus, std::num::NonZeroUsize::new(64))
                    .await
            {
                let strengths = s.filter_map(|m| {
                    let m = m.ok()?;
                    let path = OwnedObjectPath::from(m.header().path()?.clone());
                    let (_, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) =
                        m.body().deserialize().ok()?;
                    let strength = u8::try_from(changed.get("Strength")?).ok()?;
                    Some(Event::Strength { path, strength })
                });
                merged = merged.or(strengths).boxed();
            }
        }
        if let Ok(settings) = NmSettingsProxy::new(&self.bus).await {
            if let (Ok(added), Ok(removed)) = (
                settings.receive_new_connection().await,
                settings.receive_connection_removed().await,
            ) {
                merged = merged
                    .or(added.map(|_| Event::Saved))
                    .or(removed.map(|_| Event::Saved))
                    .boxed();
            }
        }
        merged
    }
}

/// Soft-blocks or unblocks every rfkill switch of the given types; the
/// number of switches written. sysfs, not the rfkill CLI, which aborts on
/// some rows.
pub(crate) fn set_rfkill(types: &[&str], block: bool) -> usize {
    let Ok(entries) = std::fs::read_dir("/sys/class/rfkill") else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| {
            io::read::<String>(e.path().join("type")).is_some_and(|t| types.contains(&t.as_str()))
        })
        .filter(|e| {
            std::fs::write(e.path().join("soft"), if block { "1\n" } else { "0\n" }).is_ok()
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::{
        activation_error, connectivity_name, deactivation_error, device_failure,
        device_state_failure, merge, retry_wait, security, ssid_text, visible_wifi_settings,
        wifi_settings, AccessPoint, Value, DEVICE_FAILED, DEVICE_NEED_AUTH,
    };

    #[test]
    fn an_ssid_loses_its_nul_padding() {
        assert_eq!(ssid_text(b"Cafe\0\0"), "Cafe");
        assert_eq!(ssid_text(&[0; 8]), "");
        assert_eq!(ssid_text(b"Caf\xe9"), "Caf\u{fffd}");
    }

    #[test]
    fn a_new_profile_asking_for_secrets_is_not_a_wrong_password() {
        assert_eq!(device_state_failure(DEVICE_NEED_AUTH, 0), None);
    }

    #[test]
    fn a_rejected_key_is_a_wrong_password() {
        assert_eq!(
            device_state_failure(DEVICE_NEED_AUTH, 8).as_deref(),
            Some("Incorrect password")
        );
        assert_eq!(
            device_state_failure(DEVICE_FAILED, 53).as_deref(),
            Some("Network not found")
        );
        assert_eq!(device_state_failure(100, 0), None);
    }

    #[test]
    fn a_failed_device_says_why() {
        assert_eq!(device_failure(7), "Incorrect password");
        assert_eq!(device_failure(8), "Incorrect password");
        assert_eq!(device_failure(53), "Network not found");
        assert_eq!(device_failure(5), "The network gave no address");
        assert_eq!(device_failure(36), "Couldn't connect");
    }

    #[test]
    fn a_failed_network_is_left_longer_each_time() {
        let waits: Vec<_> = [0, 1, 2, 6, 40].map(|n| retry_wait(n).as_secs()).to_vec();
        assert_eq!(waits, [30, 60, 120, 1800, 1800]);
    }

    #[test]
    fn connectivity_states_are_named() {
        let names: Vec<_> = (0..=4).map(connectivity_name).collect();
        assert_eq!(names, ["", "none", "portal", "limited", "full"]);
    }

    fn ap(ssid: &str, strength: u8, connected: bool) -> AccessPoint {
        AccessPoint {
            ssid: ssid.to_owned(),
            strength,
            security: "WPA2/WPA3",
            frequency: 2412,
            path: format!("/ap/{ssid}{strength}"),
            known: false,
            connected,
        }
    }

    #[test]
    fn each_ssid_shows_once_at_its_strongest_connected_first() {
        let merged = merge(vec![
            ap("Cafe", 40, false),
            ap("Home", 30, true),
            ap("Cafe", 70, false),
            ap("Home", 20, true),
        ]);
        let shown: Vec<(&str, u8)> = merged
            .iter()
            .map(|n| (n.ssid.as_str(), n.strength))
            .collect();
        assert_eq!(shown, [("Home", 30), ("Cafe", 70)]);
    }

    #[test]
    fn a_visible_network_leaves_the_key_management_to_networkmanager() {
        let settings = visible_wifi_settings("Home", "hunter22");
        let security = &settings["802-11-wireless-security"];
        assert!(!security.contains_key("key-mgmt"));
        assert_eq!(security["psk"], Value::from("hunter22"));
        assert!(!wifi_settings("Cafe", None, "", false).contains_key("802-11-wireless-security"));
    }

    #[test]
    fn security_reads_from_the_flags() {
        assert_eq!(security(0, 0), "Open");
        assert_eq!(security(0x8, 0), "WPA");
        assert_eq!(security(0x8, 0x188), "WPA2/WPA3");
    }

    #[test]
    fn errors_read_as_the_person_needs_them() {
        assert_eq!(
            activation_error("org.freedesktop.NetworkManager.InvalidArgs", ""),
            "Connection rejected by NetworkManager (bad config)"
        );
        assert_eq!(
            activation_error("x", "802-1x: no-secrets"),
            "Incorrect password"
        );
        assert_eq!(
            activation_error("x", "activation timeout"),
            "Connection timeout"
        );
        assert_eq!(
            activation_error("org.x.Failed", ""),
            "Failed (org.x.Failed)"
        );
        assert_eq!(deactivation_error(9), "Incorrect password");
        assert_eq!(deactivation_error(6), "Connection timeout");
        assert_eq!(deactivation_error(1), "Couldn't connect");
    }
}
