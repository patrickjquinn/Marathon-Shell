//! `Network`: the shell's Network1, Wi-Fi, Ethernet, the hotspot and
//! airplane mode.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QString, QVariant};

use crate::shell::{get, mirror, relay, Service, Update};

#[cxx_qt::bridge(namespace = "marathon::platform")]
pub mod qobject {
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(bool, wifi_enabled, cxx_name = "wifiEnabled", READ, NOTIFY)]
        #[qproperty(bool, wifi_connected, cxx_name = "wifiConnected", READ, NOTIFY)]
        #[qproperty(QString, wifi_ssid, cxx_name = "wifiSsid", READ, NOTIFY)]
        /// "" (unknown), "none", "portal", "limited" or "full".
        #[qproperty(QString, connectivity, READ, NOTIFY)]
        #[qproperty(QString, portal_url, cxx_name = "portalUrl", READ, NOTIFY)]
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
        #[qproperty(bool, hotspot_supported, cxx_name = "hotspotSupported", READ, NOTIFY)]
        #[qproperty(bool, hotspot_active, cxx_name = "hotspotActive", READ, NOTIFY)]
        #[qproperty(
            bool,
            airplane_mode_enabled,
            cxx_name = "airplaneModeEnabled",
            READ,
            NOTIFY
        )]
        #[qproperty(
            QList_QVariant,
            available_networks,
            cxx_name = "availableNetworks",
            READ,
            NOTIFY
        )]
        type Network = super::NetworkRust;

        #[qsignal]
        #[cxx_name = "networkError"]
        fn network_error(self: Pin<&mut Self>, message: &QString);
        #[qsignal]
        #[cxx_name = "connectionSuccess"]
        fn connection_success(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "connectionFailed"]
        fn connection_failed(self: Pin<&mut Self>, message: &QString);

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
        #[qinvokable]
        #[cxx_name = "connectToHiddenNetwork"]
        fn connect_to_hidden_network(
            self: &Network,
            ssid: &QString,
            security: &QString,
            password: &QString,
        );
        #[qinvokable]
        #[cxx_name = "forgetNetwork"]
        fn forget_network(self: &Network, ssid: &QString);
        #[qinvokable]
        #[cxx_name = "checkConnectivity"]
        fn check_connectivity(self: &Network);
        /// Opens a captive portal's sign-in in the browser.
        #[qinvokable]
        #[cxx_name = "openPortal"]
        fn open_portal(self: &Network);
        #[qinvokable]
        #[cxx_name = "disconnectWifi"]
        fn disconnect_wifi(self: &Network);
        #[qinvokable]
        #[cxx_name = "setAirplaneMode"]
        fn set_airplane_mode(self: &Network, enabled: bool);
        #[qinvokable]
        #[cxx_name = "createHotspot"]
        fn create_hotspot(self: &Network, ssid: &QString, password: &QString);
        #[qinvokable]
        #[cxx_name = "stopHotspot"]
        fn stop_hotspot(self: &Network);
        #[qinvokable]
        #[cxx_name = "isHotspotActive"]
        fn is_hotspot_active(self: &Network) -> bool;
        /// Saved Wi-Fi networks, most recently used first: `ssid`, `lastUsed`.
        #[qinvokable]
        #[cxx_name = "savedNetworks"]
        fn saved_networks(self: &Network) -> QList_QVariant;
        /// A saved network's settings, and its addresses while in use.
        #[qinvokable]
        #[cxx_name = "networkDetails"]
        fn network_details(self: &Network, ssid: &QString) -> QMap_QString_QVariant;
        /// `autoJoin`, `privateAddress`, `ipv4` or `dns`; "" once done.
        #[qinvokable]
        #[cxx_name = "setNetworkOption"]
        fn set_network_option(
            self: &Network,
            ssid: &QString,
            key: &QString,
            value: &QString,
        ) -> QString;
        /// A Wi-Fi join code (the `WIFI:` QR payload) as an SVG data URL.
        #[qinvokable]
        #[cxx_name = "wifiQr"]
        fn wifi_qr(self: &Network, ssid: &QString, password: &QString) -> QString;
    }

    impl cxx_qt::Threading for Network {}
    impl cxx_qt::Initialize for Network {}

    extern "RustQt" {
        #[qobject]
        /// Text a camera read, such as a QR code's.
        #[qproperty(QString, text, READ, WRITE = set_text, NOTIFY = changed)]
        /// The network of the Wi-Fi join code in `text`; "" if it is none.
        #[qproperty(QString, ssid, READ, NOTIFY = changed)]
        type WifiCode = super::WifiCodeRust;

        #[qsignal]
        fn changed(self: Pin<&mut WifiCode>);
        #[cxx_name = "setText"]
        fn set_text(self: Pin<&mut WifiCode>, text: &QString);
    }
}

use qobject::{Network, WifiCode};

const NETWORK: Service = Service::shell("Network");

#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "the QML properties")]
pub struct NetworkRust {
    wifi_enabled: bool,
    wifi_connected: bool,
    wifi_ssid: QString,
    connectivity: QString,
    portal_url: QString,
    wifi_signal_strength: i32,
    ethernet_connected: bool,
    ethernet_connection_name: QString,
    wifi_available: bool,
    bluetooth_available: bool,
    hotspot_supported: bool,
    hotspot_active: bool,
    airplane_mode_enabled: bool,
    available_networks: QList<QVariant>,
}

impl cxx_qt::Initialize for Network {
    fn initialize(self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        relay(
            qt.clone(),
            NETWORK,
            "NetworkError",
            |obj, (m,): (String,)| obj.network_error(&QString::from(&m)),
        );
        relay(qt.clone(), NETWORK, "ConnectionSuccess", |obj, ()| {
            obj.connection_success();
        });
        relay(
            qt.clone(),
            NETWORK,
            "ConnectionFailed",
            |obj, (m,): (String,)| obj.connection_failed(&QString::from(&m)),
        );
        mirror(qt, NETWORK, "network", |mut obj, update| {
            let Update::State(s) = update else { return };
            set!(
                obj,
                wifi_enabled,
                wifi_enabled_changed,
                get(&s, "wifiEnabled")
            );
            set!(
                obj,
                wifi_connected,
                wifi_connected_changed,
                get(&s, "wifiConnected")
            );
            set!(obj, wifi_ssid, wifi_ssid_changed, get(&s, "wifiSsid"));
            set!(
                obj,
                connectivity,
                connectivity_changed,
                get(&s, "connectivity")
            );
            set!(obj, portal_url, portal_url_changed, get(&s, "portalUrl"));
            set!(
                obj,
                wifi_signal_strength,
                wifi_signal_strength_changed,
                get(&s, "wifiSignalStrength")
            );
            set!(
                obj,
                ethernet_connected,
                ethernet_connected_changed,
                get(&s, "ethernetConnected")
            );
            set!(
                obj,
                ethernet_connection_name,
                ethernet_connection_name_changed,
                get(&s, "ethernetConnectionName")
            );
            set!(
                obj,
                wifi_available,
                wifi_available_changed,
                get(&s, "wifiAvailable")
            );
            set!(
                obj,
                bluetooth_available,
                bluetooth_available_changed,
                get(&s, "bluetoothAvailable")
            );
            set!(
                obj,
                hotspot_supported,
                hotspot_supported_changed,
                get(&s, "hotspotSupported")
            );
            set!(
                obj,
                hotspot_active,
                hotspot_active_changed,
                get(&s, "hotspotActive")
            );
            set!(
                obj,
                airplane_mode_enabled,
                airplane_mode_enabled_changed,
                get(&s, "airplaneModeEnabled")
            );
            set!(
                obj,
                available_networks,
                available_networks_changed,
                get(&s, "availableNetworks")
            );
        });
    }
}

impl Network {
    crate::shell::calls! { NETWORK;
        enable_wifi() => "EnableWifi";
        disable_wifi() => "DisableWifi";
        toggle_wifi() => "ToggleWifi";
        scan_wifi() => "ScanWifi";
        disconnect_wifi() => "DisconnectWifi";
        set_airplane_mode(enabled: bool) => "SetAirplaneMode";
        stop_hotspot() => "StopHotspot";
        connect_to_network(ssid: &QString, password: &QString) => "ConnectToNetwork";
        connect_to_hidden_network(ssid: &QString, security: &QString, password: &QString) => "ConnectToHiddenNetwork";
        forget_network(ssid: &QString) => "ForgetNetwork";
        check_connectivity() => "CheckConnectivity";
        open_portal() => "OpenPortal";
        create_hotspot(ssid: &QString, password: &QString) => "CreateHotspot";
    }
    crate::shell::asks! { NETWORK;
        is_hotspot_active() -> bool => "IsHotspotActive";
        saved_networks() -> QList<QVariant> => "SavedNetworks";
        network_details(ssid: &QString) -> cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant> => "NetworkDetails";
        set_network_option(ssid: &QString, key: &QString, value: &QString) -> QString => "SetNetworkOption";
    }

    fn wifi_qr(&self, ssid: &QString, password: &QString) -> QString {
        let payload = wifi_payload(&ssid.to_string(), &password.to_string());
        let Ok(code) = qrcode::QrCode::new(payload.as_bytes()) else {
            return QString::default();
        };
        let svg = code
            .render::<qrcode::render::svg::Color<'_>>()
            .quiet_zone(true)
            .min_dimensions(256, 256)
            .build();
        QString::from(&format!(
            "data:image/svg+xml;base64,{}",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, svg)
        ))
    }
}

/// The join code phones' cameras read: `WIFI:T:WPA;S:<ssid>;P:<key>;;`,
/// with `\ ; , : "` escaped.
fn wifi_payload(ssid: &str, password: &str) -> String {
    let escape = |s: &str| {
        s.chars().fold(String::new(), |mut out, c| {
            if matches!(c, '\\' | ';' | ',' | ':' | '"') {
                out.push('\\');
            }
            out.push(c);
            out
        })
    };
    if password.is_empty() {
        format!("WIFI:T:nopass;S:{};;", escape(ssid))
    } else {
        format!("WIFI:T:WPA;S:{};P:{};;", escape(ssid), escape(password))
    }
}

/// A Wi-Fi join code read back: `WIFI:`, then `K:value;` fields in any
/// order, `\` escaping the next character, and `;;` at the end.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct JoinCode {
    pub ssid: String,
    /// `T` upper-cased (WPA, WEP, SAE); "" for an open network.
    pub security: String,
    pub password: String,
    pub hidden: bool,
}

pub(crate) fn join_code(text: &str) -> Option<JoinCode> {
    let body = text
        .get(..5)
        .filter(|p| p.eq_ignore_ascii_case("WIFI:"))
        .and_then(|_| text.get(5..))?;
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => field.extend(chars.next()),
            ';' => fields.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    fields.push(field);
    let mut code = JoinCode::default();
    let mut kind = String::new();
    for field in fields.iter().take_while(|f| !f.is_empty()) {
        match field.split_once(':') {
            Some(("S", v)) => v.clone_into(&mut code.ssid),
            Some(("T", v)) => kind = v.to_ascii_uppercase(),
            Some(("P", v)) => v.clone_into(&mut code.password),
            Some(("H", v)) => code.hidden = v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    code.security = match kind.as_str() {
        "NOPASS" => String::new(),
        "" if code.password.is_empty() => String::new(),
        "" => "WPA".to_owned(),
        _ => kind,
    };
    if code.security.is_empty() {
        code.password.clear();
    }
    (!code.ssid.is_empty()).then_some(code)
}

#[derive(Default)]
pub struct WifiCodeRust {
    text: QString,
    ssid: QString,
}

impl WifiCode {
    fn set_text(mut self: Pin<&mut Self>, text: &QString) {
        if self.text == *text {
            return;
        }
        let ssid = join_code(&text.to_string())
            .map(|c| c.ssid)
            .unwrap_or_default();
        let mut r = self.as_mut().rust_mut();
        r.text = text.clone();
        r.ssid = QString::from(&ssid);
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::{join_code, wifi_payload, JoinCode};

    fn code(ssid: &str, security: &str, password: &str, hidden: bool) -> JoinCode {
        JoinCode {
            ssid: ssid.to_owned(),
            security: security.to_owned(),
            password: password.to_owned(),
            hidden,
        }
    }

    #[test]
    fn join_codes_read_back_what_we_make() {
        for (ssid, password) in [
            ("Home", "hunter22"),
            ("Cafe;1", ""),
            ("A", "p:w\"q"),
            ("a\\b;c,d:e\"f", "x;y,z\\:\""),
            ("Café ☕", "pässwörd"),
        ] {
            let security = if password.is_empty() { "" } else { "WPA" };
            assert_eq!(
                join_code(&wifi_payload(ssid, password)),
                Some(code(ssid, security, password, false)),
                "{ssid}"
            );
        }
    }

    #[test]
    fn join_codes_take_fields_in_any_order() {
        assert_eq!(
            join_code("WIFI:P:secret12;H:true;T:WPA;S:Attic;;"),
            Some(code("Attic", "WPA", "secret12", true))
        );
        assert_eq!(
            join_code("wifi:S:Lab;T:sae;P:k\\;ey;H:TRUE;;"),
            Some(code("Lab", "SAE", "k;ey", true))
        );
        assert_eq!(
            join_code("WIFI:S:Old;T:WEP;P:abcde;H:false;;"),
            Some(code("Old", "WEP", "abcde", false))
        );
    }

    #[test]
    fn join_codes_without_a_password_are_open() {
        assert_eq!(
            join_code("WIFI:T:nopass;S:Guest;;"),
            Some(code("Guest", "", "", false))
        );
        assert_eq!(
            join_code("WIFI:S:Guest;;"),
            Some(code("Guest", "", "", false))
        );
        assert_eq!(
            join_code("WIFI:S:Guest;T:;;"),
            Some(code("Guest", "", "", false))
        );
        assert_eq!(
            join_code("WIFI:T:nopass;S:Guest;P:ignored;;"),
            Some(code("Guest", "", "", false))
        );
        // No type but a password: WPA, as other readers take it.
        assert_eq!(
            join_code("WIFI:S:Flat;P:12345678;;"),
            Some(code("Flat", "WPA", "12345678", false))
        );
    }

    #[test]
    fn join_codes_end_at_their_end_and_need_a_network() {
        assert_eq!(
            join_code("WIFI:S:Net;;P:after;"),
            Some(code("Net", "", "", false))
        );
        assert_eq!(
            join_code("WIFI:S:Net;P:unterminated"),
            Some(code("Net", "WPA", "unterminated", false))
        );
        assert_eq!(join_code("WIFI:T:WPA;P:secret12;;"), None);
        assert_eq!(join_code("WIFI:S:;;"), None);
        assert_eq!(join_code("https://example.com/WIFI:S:x;;"), None);
        assert_eq!(join_code("WIFI"), None);
        assert_eq!(join_code(""), None);
    }

    #[test]
    fn join_codes_escape_what_the_format_reserves() {
        assert_eq!(
            wifi_payload("Home", "hunter22"),
            "WIFI:T:WPA;S:Home;P:hunter22;;"
        );
        assert_eq!(wifi_payload("Cafe;1", ""), "WIFI:T:nopass;S:Cafe\\;1;;");
        assert_eq!(wifi_payload("A", "p:w\"q"), "WIFI:T:WPA;S:A;P:p\\:w\\\"q;;");
    }
}
