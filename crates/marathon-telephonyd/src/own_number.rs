//! The phone's own number, `OwnNumber1`: the one the person gave for the
//! SIM in it, else the SIM's own (`ModemManager`'s `OwnNumbers`). The given
//! one wins because a SIM can hold a stale number. Giving one also writes
//! it to the SIM (`sim_number`), and keeps it here for a SIM that refuses.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_lite::StreamExt;
use marathon_rt::daemon::{admit, same_number};
use marathon_rt::{io, log};
use phonenumber::country;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{fdo, interface, MatchRule, MessageStream};
use zbus::{ObjectPath, OwnedObjectPath, OwnedVariant as OwnedValue};

use crate::Core;

pub const PATH: &str = "/org/marathonos/Shell/OwnNumber";
const MM: &str = "org.freedesktop.ModemManager1";
const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const SIM: &str = "org.freedesktop.ModemManager1.Sim";
const READERS: &[&str] = &["system", "telephony", "sms", "phone"];
/// Inhibiting the modem, writing and releasing it takes a few seconds.
const WRITE_WAIT: Duration = Duration::from_mins(1);

/// A number as the SIM stores it: its digits, after a `+` if it has one.
/// None for anything else, or fewer than 3 or more than 20 digits.
pub fn normalise(number: &str) -> Option<String> {
    let number = number.trim();
    let (plus, rest) = match number.strip_prefix('+') {
        Some(rest) => ("+", rest),
        None => ("", number),
    };
    let mut digits = String::new();
    for c in rest.chars() {
        match c {
            '0'..='9' => digits.push(c),
            ' ' | '-' | '(' | ')' | '.' => {}
            _ => return None,
        }
    }
    (3..=20)
        .contains(&digits.len())
        .then(|| format!("{plus}{digits}"))
}

/// `number` in E.164 where it reads as a number of `region`, the SIM's
/// country: dialled there, or international without its `+`, as a SIM's
/// own-number record keeps it (`ModemManager` drops `+CNUM`'s type).
pub fn e164(number: &str, region: Option<country::Id>) -> String {
    let Some(region) = region else {
        return number.to_owned();
    };
    if number.starts_with('+') {
        return number.to_owned();
    }
    let valid = |n: phonenumber::PhoneNumber| {
        n.is_valid()
            .then(|| n.format().mode(phonenumber::Mode::E164).to_string())
    };
    phonenumber::parse(None, format!("+{number}"))
        .ok()
        .filter(|n| n.country().id() == Some(region))
        .and_then(valid)
        .or_else(|| {
            phonenumber::parse(Some(region), number)
                .ok()
                .and_then(valid)
        })
        .unwrap_or_else(|| number.to_owned())
}

/// `marathon-own-number@<number>.service`, its instance escaped as
/// `systemd-escape` would.
fn unit(number: &str) -> String {
    format!(
        "marathon-own-number@{}.service",
        number.replace('+', "\\x2b")
    )
}

/// What is known of the number: the SIM in the phone, the numbers it holds
/// and the ones the person gave, by SIM (ICCID).
#[derive(Default)]
pub struct Numbers {
    pub sim: Option<String>,
    pub on_sim: Vec<String>,
    given: BTreeMap<String, String>,
    file: PathBuf,
}

impl Numbers {
    /// The numbers given before, from `file`: a line of ICCID and number each.
    pub fn open(file: PathBuf) -> Self {
        let given = std::fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let (sim, number) = line.split_once(' ')?;
                Some((sim.to_owned(), normalise(number)?))
            })
            .collect();
        Self {
            given,
            file,
            ..Self::default()
        }
    }

    pub fn current(&self) -> String {
        self.sim
            .as_ref()
            .and_then(|sim| self.given.get(sim))
            .or_else(|| self.on_sim.first())
            .cloned()
            .unwrap_or_default()
    }

    /// Keeps `number` for the SIM in the phone, or forgets it for None.
    fn give(&mut self, number: Option<String>) -> std::io::Result<()> {
        let sim = self
            .sim
            .clone()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "No SIM card"))?;
        match number {
            Some(n) => self.given.insert(sim, n),
            None => self.given.remove(&sim),
        };
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text: String = self
            .given
            .iter()
            .flat_map(|(sim, n)| [sim, " ", n, "\n"])
            .collect();
        std::fs::write(&self.file, text)
    }
}

pub struct OwnNumber {
    pub core: Core,
    pub numbers: Arc<Mutex<Numbers>>,
}

fn lock(numbers: &Mutex<Numbers>) -> std::sync::MutexGuard<'_, Numbers> {
    numbers.lock().unwrap_or_else(|_| std::process::abort())
}

async fn shown(core: &Core, number: String) -> (String, String) {
    if number.is_empty() {
        return (number, String::new());
    }
    let n = number.clone();
    (number, core.store.with(move |s| s.display_number(&n)).await)
}

fn emitter(core: &Core) -> SignalEmitter<'static> {
    SignalEmitter::from_parts(
        core.bus.clone(),
        ObjectPath::from_static_str_unchecked(PATH),
    )
}

/// Tells the apps when the number shown changes, from `before`.
async fn changed(core: &Core, before: &str, numbers: &Mutex<Numbers>) {
    let now = lock(numbers).current();
    if now != before {
        let (number, text) = shown(core, now).await;
        OwnNumber::number_changed(&emitter(core), &number, &text)
            .await
            .ok();
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1"
)]
trait Systemd {
    fn subscribe(&self) -> zbus::Result<()>;
    fn start_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;
    #[zbus(signal)]
    fn job_removed(
        &self,
        id: u32,
        job: OwnedObjectPath,
        unit: String,
        result: String,
    ) -> zbus::Result<()>;
}

/// Has root write `number` to the SIM; whether it took it.
async fn write_to_sim(number: &str) -> zbus::Result<bool> {
    let systemd = SystemdProxy::new(&io::system_bus().await?).await?;
    systemd.subscribe().await?;
    let mut done = systemd.receive_job_removed().await?;
    let job = systemd.start_unit(&unit(number), "replace").await?;
    let result = io::timeout(WRITE_WAIT, async {
        while let Some(signal) = done.next().await {
            let args = signal.args()?;
            if *args.job() == job {
                return Ok(args.result().clone());
            }
        }
        Err(zbus::Error::Failure("systemd went away".into()))
    })
    .await
    .ok_or_else(|| zbus::Error::Failure("the SIM took too long".into()))??;
    Ok(result == "done")
}

#[interface(name = "org.marathonos.Shell.OwnNumber1")]
impl OwnNumber {
    /// The number, and as people read it; both "" when it is not known.
    async fn get_number(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<(String, String)> {
        admit(&self.core.bus, &h, "OwnNumber", READERS).await?;
        let number = lock(&self.numbers).current();
        Ok(shown(&self.core, number).await)
    }

    /// Keeps `number` for the SIM in the phone and writes it to the SIM;
    /// "" forgets it. Says where it is kept: "sim", or "phone" when the SIM
    /// would not take it.
    async fn set_number(
        &self,
        #[zbus(header)] h: Header<'_>,
        number: String,
    ) -> fdo::Result<String> {
        admit(&self.core.bus, &h, "OwnNumber", &["system"]).await?;
        let region = self.core.store.with(|s| s.region()).await;
        let number = if number.trim().is_empty() {
            None
        } else {
            let n = normalise(&number)
                .ok_or_else(|| fdo::Error::InvalidArgs("Not a phone number".into()))?;
            Some(e164(&n, region))
        };
        let (before, on_sim) = {
            let mut numbers = lock(&self.numbers);
            let before = numbers.current();
            numbers
                .give(number.clone())
                .map_err(|e| fdo::Error::Failed(e.to_string()))?;
            (before, numbers.on_sim.first().cloned())
        };
        changed(&self.core, &before, &self.numbers).await;
        let Some(number) = number else {
            return Ok(String::new());
        };
        if on_sim.is_some_and(|n| same_number(&n, &number)) {
            return Ok("sim".into());
        }
        match write_to_sim(&number).await {
            Ok(true) => Ok("sim".into()),
            Ok(false) => Ok("phone".into()),
            Err(e) => {
                log::warn("OwnNumber", format_args!("cannot write the SIM: {e}"));
                Ok("phone".into())
            }
        }
    }

    #[zbus(signal)]
    async fn number_changed(e: &SignalEmitter<'_>, number: &str, text: &str) -> zbus::Result<()>;
}

/// The first modem's SIM (ICCID) and the numbers it holds.
async fn read_modem(bus: &zbus::Connection) -> zbus::Result<(Option<String>, Vec<String>)> {
    let manager = ObjectManagerProxy::builder(bus)
        .destination(MM)
        .path("/org/freedesktop/ModemManager1")
        .build()
        .await?;
    for (_, interfaces) in manager.get_managed_objects().await? {
        let Some((_, modem)) = interfaces.iter().find(|(i, _)| i.as_str() == MODEM) else {
            continue;
        };
        let get = |key: &str| modem.get(key).and_then(|v| v.try_clone().ok());
        let on_sim = get("OwnNumbers")
            .and_then(|v| Vec::<String>::try_from(v).ok())
            .unwrap_or_default();
        let Some(sim) = get("Sim").and_then(|v| OwnedObjectPath::try_from(v).ok()) else {
            return Ok((None, on_sim));
        };
        if sim.as_str() == "/" {
            return Ok((None, Vec::new()));
        }
        let iccid: OwnedValue = PropertiesProxy::builder(bus)
            .destination(MM)
            .path(sim)
            .build()
            .await?
            .get(SIM.try_into()?, "SimIdentifier")
            .await?;
        let iccid = String::try_from(iccid).ok().filter(|i| !i.is_empty());
        return Ok((iccid, on_sim));
    }
    Ok((None, Vec::new()))
}

/// Follows the modem: at start, when `ModemManager` comes or goes, and when
/// a modem's properties change, such as its numbers or its SIM. While
/// `ModemManager` is not there nothing is asked of it.
pub async fn watch(core: Core, numbers: Arc<Mutex<Numbers>>) {
    let Ok(bus) = io::system_bus().await else {
        return log::warn("OwnNumber", "no system bus");
    };
    let Ok(dbus) = fdo::DBusProxy::new(&bus).await else {
        return;
    };
    let owner = dbus
        .receive_name_owner_changed_with_args(&[(0, MM)])
        .await
        .map(|s| s.map(|_| ()).boxed());
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(MM)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .arg(0, MODEM)
        .build();
    let properties = match rule {
        Ok(rule) => MessageStream::for_match_rule(rule, &bus, None)
            .await
            .map(|s| s.map(|_| ()).boxed()),
        Err(e) => Err(e),
    };
    let (Ok(owner), Ok(properties)) = (owner, properties) else {
        return log::warn("OwnNumber", "cannot follow ModemManager");
    };
    let mut events = owner.or(properties);
    loop {
        let present = match zbus::names::BusName::try_from(MM) {
            Ok(name) => dbus.name_has_owner(name).await.unwrap_or(false),
            Err(_) => false,
        };
        let read = if present {
            read_modem(&bus).await
        } else {
            Ok((None, Vec::new()))
        };
        match read {
            Ok((sim, on_sim)) => {
                let region = core.store.with(|s| s.region()).await;
                let on_sim = on_sim.iter().map(|n| e164(n, region)).collect();
                let before = {
                    let mut n = lock(&numbers);
                    let before = n.current();
                    n.sim = sim;
                    n.on_sim = on_sim;
                    before
                };
                changed(&core, &before, &numbers).await;
            }
            Err(e) => log::warn("OwnNumber", format_args!("cannot read the modem: {e}")),
        }
        if events.next().await.is_none() {
            return;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_kept_as_its_digits() {
        assert_eq!(
            normalise(" +353 (1) 555-0100 ").as_deref(),
            Some("+35315550100")
        );
        assert_eq!(normalise("01 555 0100").as_deref(), Some("015550100"));
        assert_eq!(normalise("12"), None);
        assert_eq!(normalise("call me"), None);
        assert_eq!(normalise("+353*1"), None);
        assert_eq!(normalise("1".repeat(21).as_str()), None);
    }

    #[test]
    fn a_sims_number_is_read_in_e164() {
        let ie = Some(country::Id::IE);
        assert_eq!(e164("35315550100", ie), "+35315550100");
        assert_eq!(e164("015550100", ie), "+35315550100");
        assert_eq!(e164("+35315550100", ie), "+35315550100");
        assert_eq!(e164("35315550100", None), "35315550100");
        // Digits that are not this country's stay as the SIM gave them.
        assert_eq!(e164("14155550142", ie), "14155550142");
        assert_eq!(e164("123", ie), "123");
    }

    #[test]
    fn the_unit_carries_the_number_escaped() {
        assert_eq!(
            unit("+35315550100"),
            "marathon-own-number@\\x2b35315550100.service"
        );
        assert_eq!(unit("015550100"), "marathon-own-number@015550100.service");
    }

    #[test]
    fn a_given_number_wins_over_the_sims_for_that_sim_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("marathon/own-numbers");
        let mut numbers = Numbers::open(file.clone());
        assert_eq!(numbers.current(), "");
        assert!(numbers.give(Some("+35315550100".into())).is_err());

        numbers.sim = Some("8935300000000000001".into());
        numbers.on_sim = vec!["+35315550199".into()];
        assert_eq!(numbers.current(), "+35315550199");
        numbers.give(Some("+35315550100".into())).unwrap();
        assert_eq!(numbers.current(), "+35315550100");

        let mut again = Numbers::open(file.clone());
        again.sim = Some("8935300000000000001".into());
        assert_eq!(again.current(), "+35315550100");
        again.sim = Some("8935300000000000002".into());
        assert_eq!(again.current(), "");
        again.on_sim = vec!["+35315550142".into()];
        assert_eq!(again.current(), "+35315550142");

        again.sim = Some("8935300000000000001".into());
        again.give(None).unwrap();
        assert_eq!(again.current(), "+35315550142");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
    }
}
