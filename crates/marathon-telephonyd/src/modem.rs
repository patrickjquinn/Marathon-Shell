//! Texts through `ModemManager`: a received text moves from the modem's
//! storage into `messages.db`; a sent one goes out through the first modem
//! that has `Messaging`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use async_io::Timer;
use futures_lite::StreamExt;
use marathon_rt::{io, log};
use phonenumber::country;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::{MatchRule, MessageStream};
use zbus::{OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value};

use crate::store::Message;
use crate::{now_ms, Core, SmsService};

const MM: &str = "org.freedesktop.ModemManager1";
const MESSAGING: &str = "org.freedesktop.ModemManager1.Modem.Messaging";
const SMS: &str = "org.freedesktop.ModemManager1.Sms";
const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const SIM: &str = "org.freedesktop.ModemManager1.Sim";
const BEARER: &str = "org.freedesktop.ModemManager1.Bearer";
pub const PROVIDERS: &str = "/usr/share/mobile-broadband-provider-info/serviceproviders.xml";
/// Marathon's additions to the carrier database (marathon-base-config), in
/// AOSP's apns-conf.xml format; read before it.
pub const MARATHON_APNS: &str = "/usr/share/marathon/apns-conf.xml";
/// `MMSmsState`.
const RECEIVING: u32 = 2;
const RECEIVED: u32 = 3;
const SENT: u32 = 5;

#[zbus::proxy(
    interface = "org.freedesktop.ModemManager1.Modem.Messaging",
    default_service = "org.freedesktop.ModemManager1"
)]
trait Messaging {
    fn list(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
    fn create(&self, properties: HashMap<&str, Value<'_>>) -> zbus::Result<OwnedObjectPath>;
    fn delete(&self, path: &OwnedObjectPath) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.ModemManager1.Sms",
    default_service = "org.freedesktop.ModemManager1"
)]
trait Sms {
    fn send(&self) -> zbus::Result<()>;
}

/// An ISO 8601 time (`ModemManager`'s and mmsd-tng's) as Unix milliseconds.
pub fn iso_ms(text: &str) -> Option<i64> {
    let digits = |s: &str| s.parse::<u8>().ok();
    let (date, time) = text.trim().split_once('T')?;
    let mut ymd = date.splitn(3, '-');
    let year: i32 = ymd.next()?.parse().ok()?;
    let (month, day) = (digits(ymd.next()?)?, digits(ymd.next()?)?);
    let zone_at = time.find(['Z', '+', '-']).unwrap_or(time.len());
    let (clock, zone) = time.split_at(zone_at);
    let mut hms = clock.split(':');
    let (hour, minute) = (digits(hms.next()?)?, digits(hms.next()?)?);
    let second = hms
        .next()
        .map_or(Some(0), |s| digits(s.split('.').next()?))?;
    let offset = match zone.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let zone: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
            let hours: i64 = zone.get(..2)?.parse().ok()?;
            let minutes: i64 = zone.get(2..4).map_or(Some(0), |m| m.parse().ok())?;
            (hours * 60 + minutes) * 60 * if sign == '-' { -1 } else { 1 }
        }
        _ => 0,
    };
    let utc = tz::UtcDateTime::new(year, month, day, hour, minute, second, 0).ok()?;
    Some((utc.unix_time() - offset) * 1000)
}

async fn modems(bus: &zbus::Connection) -> zbus::Result<Vec<MessagingProxy<'static>>> {
    let manager = ObjectManagerProxy::builder(bus)
        .destination(MM)
        .path("/org/freedesktop/ModemManager1")
        .build()
        .await?;
    let mut found = Vec::new();
    for (path, interfaces) in manager.get_managed_objects().await? {
        if interfaces.keys().any(|i| i.as_str() == MESSAGING) {
            found.push(MessagingProxy::builder(bus).path(path).build().await?);
        }
    }
    Ok(found)
}

fn providers(text: &str) -> Option<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    roxmltree::Document::parse_with_options(text, options).ok()
}

/// The country of the carrier database's networks with `mcc`.
fn country_of(text: &str, mcc: &str) -> Option<country::Id> {
    providers(text)?
        .descendants()
        .find(|n| n.has_tag_name("network-id") && n.attribute("mcc") == Some(mcc))?
        .ancestors()
        .find(|n| n.has_tag_name("country"))?
        .attribute("code")?
        .to_uppercase()
        .parse()
        .ok()
}

/// An operator's MMS settings, as mmsd-tng names them.
#[derive(Debug, PartialEq, Eq)]
pub struct Carrier {
    pub apn: String,
    pub mmsc: String,
    pub proxy: String,
}

/// The carrier database's MMS settings for `operator` (MCC and MNC): the
/// MMS APN that is `data_apn` if there is one, as mmsd-tng picks, else the
/// first, as oFono's provisioning does.
pub fn carrier_of(text: &str, operator: &str, data_apn: &str) -> Option<Carrier> {
    let doc = providers(text)?;
    let mut found = doc
        .descendants()
        .filter(|n| {
            n.has_tag_name("network-id")
                && n.attribute("mcc")
                    .and_then(|mcc| operator.strip_prefix(mcc))
                    .is_some_and(|mnc| n.attribute("mnc") == Some(mnc))
        })
        .filter_map(|n| n.parent())
        .flat_map(|gsm| gsm.children().filter(|n| n.has_tag_name("apn")))
        .filter(|apn| {
            apn.children()
                .any(|n| n.has_tag_name("usage") && n.attribute("type") == Some("mms"))
        })
        .filter_map(|apn| {
            let text = |tag: &str| {
                apn.children()
                    .find(|n| n.has_tag_name(tag))
                    .and_then(|n| n.text())
                    .map(|t| t.trim().to_owned())
            };
            Some(Carrier {
                apn: apn.attribute("value")?.to_owned(),
                mmsc: text("mmsc")?,
                proxy: text("mmsproxy").unwrap_or_default(),
            })
        })
        .collect::<Vec<_>>();
    let pick = found
        .iter()
        .position(|c| c.apn.eq_ignore_ascii_case(data_apn))
        .unwrap_or(0);
    (!found.is_empty()).then(|| found.swap_remove(pick))
}

/// `operator`'s MMS settings in an apns-conf.xml (AOSP's format): the first
/// entry for it whose type includes mms, its proxy and port joined.
pub fn carrier_of_apns(text: &str, operator: &str) -> Option<Carrier> {
    let doc = roxmltree::Document::parse(text).ok()?;
    doc.descendants()
        .filter(|n| n.has_tag_name("apn"))
        .find_map(|n| {
            let id = format!("{}{}", n.attribute("mcc")?, n.attribute("mnc")?);
            let mms = n
                .attribute("type")
                .is_some_and(|t| t.split(',').any(|t| t.trim() == "mms"));
            if id != operator || !mms {
                return None;
            }
            let proxy = match (n.attribute("mmsproxy"), n.attribute("mmsport")) {
                (Some(host), Some(port)) if !host.is_empty() => format!("{host}:{port}"),
                (Some(host), _) => host.to_owned(),
                _ => String::new(),
            };
            Some(Carrier {
                apn: n.attribute("apn")?.to_owned(),
                mmsc: n.attribute("mmsc")?.to_owned(),
                proxy,
            })
        })
}

async fn properties(bus: &zbus::Connection, path: OwnedObjectPath) -> Option<PropertiesProxy<'_>> {
    PropertiesProxy::builder(bus)
        .destination(MM)
        .path(path)
        .build()
        .await
        .ok()
}

/// The first modem's SIM's home network, as MCC and MNC.
pub async fn home_operator(bus: &zbus::Connection) -> Option<String> {
    let modem = modems(bus).await.ok()?.into_iter().next()?;
    let sim = properties(bus, modem.inner().path().to_owned().into())
        .await?
        .get(MODEM.try_into().ok()?, "Sim")
        .await
        .ok()?;
    let sim = OwnedObjectPath::try_from(sim).ok()?;
    if sim.as_str() == "/" {
        return None;
    }
    let operator = properties(bus, sim)
        .await?
        .get(SIM.try_into().ok()?, "OperatorIdentifier")
        .await
        .ok()?;
    String::try_from(operator).ok().filter(|o| o.len() >= 5)
}

/// The APN of the first modem's connected bearer.
pub async fn data_apn(bus: &zbus::Connection) -> Option<String> {
    let modem = modems(bus).await.ok()?.into_iter().next()?;
    let bearers = properties(bus, modem.inner().path().to_owned().into())
        .await?
        .get(MODEM.try_into().ok()?, "Bearers")
        .await
        .ok()?;
    for bearer in Vec::<OwnedObjectPath>::try_from(bearers).ok()? {
        let Some(props) = properties(bus, bearer).await else {
            continue;
        };
        let bearer = props.get_all(BEARER.try_into().ok()?).await.ok()?;
        if field::<bool>(&bearer, "Connected") == Some(true) {
            let settings: HashMap<String, OwnedValue> = field(&bearer, "Properties")?;
            return field(&settings, "apn");
        }
    }
    None
}

/// Rekeys the threads when the SIM's country is first known or changes.
async fn follow_region(core: &Core, bus: &zbus::Connection, known: &mut Option<String>) {
    let Some(mcc) = home_operator(bus)
        .await
        .and_then(|o| o.get(..3).map(str::to_owned))
    else {
        return;
    };
    if known.as_ref() == Some(&mcc) {
        return;
    }
    *known = Some(mcc.clone());
    let lookup = mcc.clone();
    let region =
        blocking::unblock(move || country_of(&std::fs::read_to_string(PROVIDERS).ok()?, &lookup))
            .await;
    let Some(region) = region else {
        return log::warn("Sms", format_args!("no country for MCC {mcc}"));
    };
    match core.store.with(move |s| s.set_region(region)).await {
        Ok(true) => {
            SmsService::conversations_changed(&core.sms()).await.ok();
        }
        Ok(false) => {}
        Err(e) => {
            *known = None;
            log::warn("Sms", format_args!("cannot rekey the threads: {e}"));
        }
    }
}

fn field<T: TryFrom<OwnedValue>>(props: &HashMap<String, OwnedValue>, key: &str) -> Option<T> {
    props
        .get(key)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| T::try_from(v).ok())
}

/// How long a text of several parts waits for a missing part before the
/// parts that came are kept: a network retries a part it could not deliver
/// within minutes (one came six minutes late in testing). The tests shorten
/// it with `MARATHON_SMS_PARTS_WAIT_MS`.
fn parts_wait() -> Duration {
    std::env::var("MARATHON_SMS_PARTS_WAIT_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(Duration::from_mins(15), Duration::from_millis)
}

/// Stores a text from the modem unless it is stored already; false if the
/// store could not say, so the text stays on the modem.
async fn keep(
    core: &Core,
    props: &HashMap<String, OwnedValue>,
    text: String,
    status: &'static str,
) -> bool {
    let sender: String = field(props, "Number").unwrap_or_default();
    let timestamp = field::<String>(props, "Timestamp")
        .and_then(|t| iso_ms(&t))
        .unwrap_or_else(now_ms);
    let (who, said) = (sender.clone(), text.clone());
    match core
        .store
        .with(move |s| s.has(&who, timestamp, &said))
        .await
    {
        Ok(false) => {
            core.receive(sender, text, timestamp, status, String::new(), Vec::new())
                .await;
            true
        }
        Ok(true) => true,
        Err(e) => {
            log::warn(
                "Sms",
                format_args!("cannot check whether a text from {sender} is stored: {e}"),
            );
            false
        }
    }
}

/// Moves each received text into the store. A text still arriving is left
/// until `parts_wait` after it was first seen in `arriving`, then its parts
/// so far are kept as incomplete; a part that comes later arrives as a text
/// of its own. One without text (an MMS notification) is left for mmsd-tng.
/// Returns when the next text still arriving is due.
async fn drain(
    core: &Core,
    bus: &zbus::Connection,
    arriving: &mut HashMap<OwnedObjectPath, Instant>,
) -> zbus::Result<Option<Instant>> {
    let wait = parts_wait();
    let mut seen = Vec::new();
    let mut due: Option<Instant> = None;
    for modem in modems(bus).await? {
        for path in modem.list().await? {
            let props = PropertiesProxy::builder(bus)
                .destination(MM)
                .path(&path)
                .build()
                .await?;
            let props = props.get_all(SMS.try_into()?).await?;
            let state: u32 = field(&props, "State").unwrap_or_default();
            let text: String = field(&props, "Text").unwrap_or_default();
            let done = match state {
                SENT => true,
                RECEIVED if !text.is_empty() => keep(core, &props, text, "received").await,
                RECEIVING => {
                    let since = *arriving.entry(path.clone()).or_insert_with(Instant::now);
                    if since.elapsed() < wait {
                        let at = since + wait;
                        due = Some(due.map_or(at, |d| d.min(at)));
                        false
                    } else if text.is_empty() {
                        log::warn("Sms", format_args!("{path} never came in full"));
                        true
                    } else {
                        keep(core, &props, text, "incomplete").await
                    }
                }
                _ => false,
            };
            if done {
                if let Err(e) = modem.delete(&path).await {
                    log::warn(
                        "Sms",
                        format_args!("cannot delete {path} from the modem: {e}"),
                    );
                }
            }
            seen.push(path);
        }
    }
    arriving.retain(|path, _| seen.contains(path));
    Ok(due)
}

/// A rule's signals, or none if it cannot be followed.
async fn signals(
    bus: &zbus::Connection,
    rule: zbus::Result<MatchRule<'static>>,
    what: &str,
) -> futures_lite::stream::Boxed<()> {
    let stream = match rule {
        Ok(rule) => MessageStream::for_match_rule(rule, bus, None).await,
        Err(e) => Err(e),
    };
    match stream {
        Ok(stream) => stream.map(|_| ()).boxed(),
        Err(e) => {
            log::warn("Sms", format_args!("no {what}: {e}"));
            futures_lite::stream::pending().boxed()
        }
    }
}

/// Drains the modem at start, on each `Messaging.Added` and change to a text, when `ModemManager`
/// comes onto the bus and, while it is there, once a minute and when a text
/// still arriving is due. While it is not
/// there nothing is asked of it (asking would try to start it) and a failure
/// is logged once, not each minute.
pub async fn watch(core: &Core) {
    let Ok(bus) = io::system_bus().await else {
        return log::warn("Sms", "no system bus");
    };
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.ok();
    let mut owner_changed = match &dbus {
        Some(dbus) => match dbus.receive_name_owner_changed_with_args(&[(0, MM)]).await {
            Ok(stream) => stream.map(|_| ()).boxed(),
            Err(e) => {
                log::warn("Sms", format_args!("cannot follow ModemManager: {e}"));
                futures_lite::stream::pending().boxed()
            }
        },
        None => futures_lite::stream::pending().boxed(),
    };
    let added = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(MM)
        .interface(MESSAGING)
        .member("Added")
        .build();
    // A text of several parts is added when its first part comes, and is
    // received when its last part does.
    let changed = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(MM)
        .path_namespace("/org/freedesktop/ModemManager1/SMS")
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .arg(0, SMS)
        .build();
    let mut added =
        signals(&bus, added, "Messaging.Added")
            .await
            .or(signals(&bus, changed, "Sms changes").await);
    let mut mcc = None;
    let mut failing: Option<String> = None;
    let mut arriving = HashMap::new();
    loop {
        let mut due = None;
        let present = match &dbus {
            Some(dbus) => match zbus::names::BusName::try_from(MM) {
                Ok(name) => dbus.name_has_owner(name).await.unwrap_or(true),
                Err(_) => true,
            },
            None => true,
        };
        let result = if present {
            follow_region(core, &bus, &mut mcc).await;
            drain(core, &bus, &mut arriving)
                .await
                .map(|next| due = next)
                .map_err(|e| e.to_string())
        } else {
            Err("ModemManager is not running".to_owned())
        };
        match result {
            Err(e) if failing.as_ref() != Some(&e) => {
                log::warn("Sms", format_args!("cannot read the modem's texts: {e}"));
                failing = Some(e);
            }
            Err(_) => {}
            Ok(()) => {
                if failing.take().is_some() {
                    log::warn("Sms", "the modem's texts can be read again");
                }
            }
        }
        let signal = futures_lite::future::or(async { added.next().await.unwrap_or(()) }, async {
            owner_changed.next().await.unwrap_or(());
        });
        if present {
            futures_lite::future::or(signal, async {
                let sweep = Instant::now() + Duration::from_mins(1);
                Timer::at(due.map_or(sweep, |due: Instant| due.min(sweep))).await;
            })
            .await;
        } else {
            signal.await;
        }
    }
}

/// Why a text was not sent, as `SendFailed` names it: the app words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendError {
    /// No modem, or none with messaging yet.
    NoModem,
    /// The SIM has no message centre number.
    NoSmsc,
    /// No network, or it did not answer.
    Network,
    /// The SIM is missing, locked or failing.
    Sim,
    /// The network or modem refused it.
    Refused,
    /// Anything else.
    Failed,
}

impl SendError {
    pub fn code(self) -> &'static str {
        match self {
            SendError::NoModem => "no-modem",
            SendError::NoSmsc => "no-smsc",
            SendError::Network => "network",
            SendError::Sim => "sim",
            SendError::Refused => "refused",
            SendError::Failed => "failed",
        }
    }

    /// `ModemManager`'s error, by its D-Bus name (`...Error.Message.<name>`,
    /// the modem's CMS error).
    fn of(e: &zbus::Error) -> SendError {
        let name = match e {
            zbus::Error::MethodError(name, _, _) => name.as_str(),
            _ => return SendError::Failed,
        };
        match name.rsplit('.').next().unwrap_or_default() {
            "SmscAddressUnknown" => SendError::NoSmsc,
            "NoNetwork" | "NetworkTimeout" => SendError::Network,
            "SimNotInserted" | "SimPin" | "PhSimPin" | "SimFailure" | "SimBusy" | "SimWrong"
            | "SimPuk" | "SimPin2" | "SimPuk2" => SendError::Sim,
            "NotAllowed" | "NotSupported" | "SmsServiceReserved" => SendError::Refused,
            _ => SendError::Failed,
        }
    }
}

/// How long a send waits for a modem with messaging: `ModemManager` adds it
/// a few seconds after the modem, and again after it restarts.
const MESSAGING_WAIT: Duration = Duration::from_secs(10);

async fn messaging_modem(bus: &zbus::Connection) -> Option<MessagingProxy<'static>> {
    let until = std::time::Instant::now() + MESSAGING_WAIT;
    loop {
        match modems(bus).await {
            Ok(m) if !m.is_empty() => return m.into_iter().next(),
            Ok(_) => {}
            Err(e) => log::warn("Sms", format_args!("no modem: {e}")),
        }
        if std::time::Instant::now() >= until {
            return None;
        }
        Timer::after(Duration::from_secs(1)).await;
    }
}

async fn send_through_modem(recipient: &str, text: &str) -> Result<(), SendError> {
    let bus = io::system_bus().await.map_err(|e| {
        log::warn("Sms", format_args!("no system bus: {e}"));
        SendError::NoModem
    })?;
    let modem = messaging_modem(&bus).await.ok_or(SendError::NoModem)?;
    let properties = HashMap::from([
        ("number", Value::from(recipient)),
        ("text", Value::from(text)),
    ]);
    let path = modem.create(properties).await.map_err(|e| {
        log::warn(
            "Sms",
            format_args!("the modem would not take the text: {e}"),
        );
        SendError::of(&e)
    })?;
    let sms = SmsProxy::builder(&bus)
        .path(path)
        .build()
        .await
        .map_err(|e| {
            log::warn("Sms", format_args!("{e}"));
            SendError::Failed
        })?;
    sms.send().await.map_err(|e| {
        log::warn("Sms", format_args!("the text was not sent: {e}"));
        SendError::of(&e)
    })
}

/// Sends a text and stores it as sent, or as failed with `SendFailed`.
pub async fn send(core: &Core, recipient: String, text: String) {
    if recipient.is_empty() || text.is_empty() {
        return core.send_failed(&recipient, SendError::Failed.code()).await;
    }
    let sent = send_through_modem(&recipient, &text).await;
    let timestamp = now_ms();
    let (to, body, ok) = (recipient.clone(), text, sent.is_ok());
    let stored = core
        .store
        .with(move |s| {
            let status = if ok { "sent" } else { "failed" };
            s.insert(&Message {
                sender: "me",
                recipient: &to,
                text: &body,
                timestamp,
                outgoing: true,
                status,
                mms_path: "",
            })
        })
        .await;
    if let Err(e) = stored {
        log::warn(
            "Sms",
            format_args!("cannot store a text to {recipient}: {e}"),
        );
    }
    SmsService::conversations_changed(&core.sms()).await.ok();
    match sent {
        Ok(()) => SmsService::message_sent(&core.sms(), &recipient, timestamp)
            .await
            .ok(),
        Err(reason) => SmsService::send_failed(&core.sms(), &recipient, reason.code())
            .await
            .ok(),
    };
}

#[cfg(test)]
mod tests {
    use super::{carrier_of, carrier_of_apns, country, country_of, iso_ms, Carrier, SendError};

    #[test]
    #[allow(clippy::unwrap_used, reason = "tests")]
    fn a_modem_error_is_named_by_its_cms_error() {
        let error = |name: &str| {
            zbus::Error::MethodError(
                zbus::names::OwnedErrorName::try_from(name.to_owned()).unwrap(),
                Some("text the app never shows".into()),
                zbus::message::Message::method_call("/", "x")
                    .build(&())
                    .unwrap(),
            )
        };
        let prefix = "org.freedesktop.ModemManager1.Error.Message.";
        assert_eq!(
            SendError::of(&error(&format!("{prefix}SmscAddressUnknown"))),
            SendError::NoSmsc
        );
        assert_eq!(
            SendError::of(&error(&format!("{prefix}NetworkTimeout"))),
            SendError::Network
        );
        assert_eq!(
            SendError::of(&error(&format!("{prefix}SimPin"))),
            SendError::Sim
        );
        assert_eq!(
            SendError::of(&error(&format!("{prefix}NotAllowed"))),
            SendError::Refused
        );
        assert_eq!(
            SendError::of(&error("org.freedesktop.ModemManager1.Error.Core.Failed")),
            SendError::Failed
        );
        assert_eq!(SendError::NoSmsc.code(), "no-smsc");
    }

    #[test]
    fn an_mcc_names_its_carriers_country() {
        let providers = r#"<?xml version="1.0"?>
<!DOCTYPE serviceproviders SYSTEM "serviceproviders.2.dtd">
<serviceproviders format="2.0">
<country code="gb"><provider><gsm><network-id mcc="234" mnc="15"/></gsm></provider></country>
<country code="ie"><provider><gsm><network-id mcc="272" mnc="01"/></gsm></provider></country>
</serviceproviders>"#;
        assert_eq!(country_of(providers, "272"), Some(country::Id::IE));
        assert_eq!(country_of(providers, "999"), None);
    }

    #[test]
    fn marathons_carrier_file_gives_tesco_its_mms_settings() {
        let xml = include_str!("../../../packaging/packages/marathon-base-config/apns-conf.xml");
        let tesco = Carrier {
            apn: "tescomobile.liffeytelecom.com".to_owned(),
            mmsc: "http://mmc1/servlets/mms".to_owned(),
            proxy: "10.1.11.19:8080".to_owned(),
        };
        assert_eq!(carrier_of_apns(xml, "27211"), Some(tesco));
        // eir's entry is data only: its MMS settings come from the database.
        assert_eq!(carrier_of_apns(xml, "27203"), None);
        assert_eq!(carrier_of_apns(xml, "2721"), None);
    }

    #[test]
    fn an_operator_has_its_mms_settings() {
        let providers = r#"<?xml version="1.0"?>
<serviceproviders format="2.0">
<country code="ie">
<provider><name>eir</name><gsm><network-id mcc="272" mnc="03"/>
  <apn value="broadband.eircommbb.ie"><usage type="internet"/></apn>
  <apn value="mms.mymeteor.ie"><usage type="mms"/>
    <mmsc>http://mms.mymeteor.ie</mmsc><mmsproxy>10.85.85.85:8799</mmsproxy></apn>
</gsm></provider>
<provider><name>Meteor</name><gsm><network-id mcc="272" mnc="03"/>
  <apn value="data.mymeteor.ie"><usage type="internet"/></apn>
</gsm></provider>
<provider><name>Three</name><gsm><network-id mcc="272" mnc="05"/><network-id mcc="272" mnc="02"/>
  <apn value="3ireland.ie"><usage type="mms"/><mmsc>http://mms.um.3ireland.ie:10021/mmsc</mmsc></apn>
  <apn value="mms.3ireland.ie"><usage type="mms"/><mmsc>http://mms.3ireland.ie/mmsc</mmsc></apn>
</gsm></provider>
</country></serviceproviders>"#;
        let eir = Carrier {
            apn: "mms.mymeteor.ie".to_owned(),
            mmsc: "http://mms.mymeteor.ie".to_owned(),
            proxy: "10.85.85.85:8799".to_owned(),
        };
        assert_eq!(carrier_of(providers, "27203", ""), Some(eir));
        let apn = |operator: &str, data: &str| carrier_of(providers, operator, data).map(|c| c.apn);
        assert_eq!(apn("27205", "x").as_deref(), Some("3ireland.ie"));
        assert_eq!(
            apn("27205", "MMS.3ireland.ie").as_deref(),
            Some("mms.3ireland.ie")
        );
        assert_eq!(apn("27202", "").as_deref(), Some("3ireland.ie"));
        assert_eq!(carrier_of(providers, "2720", ""), None);
        assert_eq!(carrier_of(providers, "27201", ""), None);
    }

    #[test]
    fn modem_times_keep_their_zone() {
        assert_eq!(iso_ms("2026-10-20T10:00:00Z"), Some(1_792_490_400_000));
        assert_eq!(iso_ms("2026-10-20T12:00:00+02"), Some(1_792_490_400_000));
        assert_eq!(iso_ms("2026-10-20T05:30:00-0430"), Some(1_792_490_400_000));
        assert_eq!(
            iso_ms("2026-10-20T10:00:00.5+00:00"),
            Some(1_792_490_400_000)
        );
        assert_eq!(iso_ms("yesterday"), None);
    }
}
