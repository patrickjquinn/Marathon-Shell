//! Writes the phone's own number to the SIM's own-number phonebook (`ON`),
//! as Android's "My phone number" does, so `ModemManager` and every app read
//! it from the SIM. `ModemManager` has no call for it and owns the modem's
//! AT port, so this runs as root from `marathon-own-number@.service`: it
//! inhibits the modem, which closes `ModemManager`'s ports, writes the first
//! record over the primary AT port, and lets `ModemManager` take the modem
//! back, reading the new number as it does.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

use async_io::Async;
use futures_lite::{AsyncReadExt, AsyncWriteExt};
use marathon_rt::{io, log};
use zbus::fdo::ObjectManagerProxy;
use zbus::{OwnedObjectPath, OwnedVariant as OwnedValue};

use crate::own_number::normalise;

const MM: &str = "org.freedesktop.ModemManager1";
const MM_PATH: &str = "/org/freedesktop/ModemManager1";
const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const VOICE: &str = "org.freedesktop.ModemManager1.Modem.Voice";
/// `MMModemPortType`'s AT port.
const AT_PORT: u32 = 3;
/// Per command, written and answered: three stay within the unit's timeout.
const REPLY_WAIT: Duration = Duration::from_secs(10);

/// One AT command's reply: its lines before `OK`, or the error that ended it.
pub trait At {
    fn command(&mut self, command: &str) -> Result<Vec<String>, String>;
}

/// Writes `number` as the first own-number record, then puts the SIM's
/// phonebook back as `ModemManager` leaves it.
pub fn write(at: &mut impl At, number: &str) -> Result<(), String> {
    let kind = if number.starts_with('+') { 145 } else { 129 };
    at.command("AT+CPBS=\"ON\"")?;
    let written = at.command(&format!("AT+CPBW=1,\"{number}\",{kind}"));
    at.command("AT+CPBS=\"SM\"").ok();
    written.map(drop)
}

/// The modem's device, as `InhibitDevice` names it, and its primary port
/// when that is an AT port; None while it is in a call.
fn target(props: &HashMap<String, OwnedValue>, in_call: bool) -> Option<(String, String)> {
    let get = |key: &str| props.get(key).and_then(|v| v.try_clone().ok());
    let device = String::try_from(get("Device")?).ok()?;
    let primary = String::try_from(get("PrimaryPort")?).ok()?;
    let ports = Vec::<(String, u32)>::try_from(get("Ports")?).ok()?;
    let at = ports.iter().any(|(p, t)| *p == primary && *t == AT_PORT);
    (at && !in_call && !device.is_empty()).then_some((device, primary))
}

/// Whether `line` ends a reply, and how.
fn outcome(line: &str) -> Option<Result<(), String>> {
    match line {
        "OK" => Some(Ok(())),
        "ERROR" | "NO CARRIER" => Some(Err(line.to_owned())),
        _ if line.starts_with("+CME ERROR") || line.starts_with("+CMS ERROR") => {
            Some(Err(line.to_owned()))
        }
        _ => None,
    }
}

/// The modem's AT port, on one descriptor: closed when this drops, before
/// `ModemManager` takes the port back (it opens it exclusively).
struct Port {
    file: Async<File>,
    read: Vec<u8>,
}

impl Port {
    fn open(name: &str) -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(format!("/dev/{name}"))?;
        Ok(Self {
            file: Async::new(file)?,
            read: Vec::new(),
        })
    }

    async fn line(&mut self) -> std::io::Result<String> {
        loop {
            if let Some(end) = self.read.iter().position(|&b| b == b'\n' || b == b'\r') {
                let line: Vec<u8> = self.read.drain(..=end).collect();
                return Ok(String::from_utf8_lossy(&line).trim().to_owned());
            }
            let mut chunk = [0_u8; 256];
            let n = (&self.file).read(&mut chunk).await?;
            if n == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            self.read.extend_from_slice(&chunk[..n]);
        }
    }
}

impl At for Port {
    fn command(&mut self, command: &str) -> Result<Vec<String>, String> {
        let reply = async {
            (&self.file)
                .write_all(format!("{command}\r").as_bytes())
                .await
                .map_err(|e| format!("{command}: {e}"))?;
            let mut reply = Vec::new();
            loop {
                let line = self.line().await.map_err(|e| format!("{command}: {e}"))?;
                if line.is_empty() || line == command {
                    continue;
                }
                match outcome(&line) {
                    Some(Ok(())) => return Ok(reply),
                    Some(Err(e)) => return Err(format!("{command}: {e}")),
                    None => reply.push(line),
                }
            }
        };
        async_io::block_on(io::timeout(REPLY_WAIT, reply))
            .unwrap_or_else(|| Err(format!("{command}: no reply")))
    }
}

async fn modem(bus: &zbus::Connection) -> zbus::Result<Option<(String, String)>> {
    let manager = ObjectManagerProxy::builder(bus)
        .destination(MM)
        .path(MM_PATH)
        .build()
        .await?;
    for (_, interfaces) in manager.get_managed_objects().await? {
        let Some((_, props)) = interfaces.iter().find(|(i, _)| i.as_str() == MODEM) else {
            continue;
        };
        let calls = interfaces
            .iter()
            .find(|(i, _)| i.as_str() == VOICE)
            .and_then(|(_, voice)| voice.get("Calls")?.try_clone().ok())
            .and_then(|calls| Vec::<OwnedObjectPath>::try_from(calls).ok())
            .unwrap_or_default();
        return Ok(target(props, !calls.is_empty()));
    }
    Ok(None)
}

async fn inhibit(bus: &zbus::Connection, device: &str, on: bool) -> zbus::Result<()> {
    bus.call_method(Some(MM), MM_PATH, Some(MM), "InhibitDevice", &(device, on))
        .await
        .map(drop)
}

async fn run(number: &str) -> Result<(), String> {
    let bus = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    let (device, port) = modem(&bus)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("no idle modem with an AT port")?;
    inhibit(&bus, &device, true)
        .await
        .map_err(|e| e.to_string())?;
    let number = number.to_owned();
    // The port closes as the closure returns: each command is bounded, so
    // it does, and only then is the modem handed back.
    let written = blocking::unblock(move || {
        let mut at = Port::open(&port).map_err(|e| format!("/dev/{port}: {e}"))?;
        write(&mut at, &number)
    })
    .await;
    if let Err(e) = inhibit(&bus, &device, false).await {
        log::warn("OwnNumber", format_args!("cannot release the modem: {e}"));
    }
    written
}

/// `marathon-telephonyd --write-sim-number <number>`, as root.
pub fn main(number: &str) -> std::process::ExitCode {
    let Some(number) = normalise(number).filter(|n| n == number) else {
        log::warn("OwnNumber", "not a phone number");
        return std::process::ExitCode::from(2);
    };
    match async_io::block_on(run(&number)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            log::warn("OwnNumber", format_args!("the SIM was not written: {e}"));
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    /// A modem that answers each command from a script and records it.
    struct Script(
        Vec<(&'static str, Result<Vec<String>, String>)>,
        Vec<String>,
    );

    impl At for Script {
        fn command(&mut self, command: &str) -> Result<Vec<String>, String> {
            self.1.push(command.to_owned());
            let (expected, reply) = self.0.remove(0);
            assert_eq!(command, expected);
            reply
        }
    }

    #[test]
    fn the_number_goes_in_the_first_own_number_record() {
        let mut modem = Script(
            vec![
                ("AT+CPBS=\"ON\"", Ok(vec![])),
                ("AT+CPBW=1,\"+35315550100\",145", Ok(vec![])),
                ("AT+CPBS=\"SM\"", Ok(vec![])),
            ],
            vec![],
        );
        assert_eq!(write(&mut modem, "+35315550100"), Ok(()));
        let mut national = Script(
            vec![
                ("AT+CPBS=\"ON\"", Ok(vec![])),
                ("AT+CPBW=1,\"015550100\",129", Ok(vec![])),
                ("AT+CPBS=\"SM\"", Ok(vec![])),
            ],
            vec![],
        );
        assert_eq!(write(&mut national, "015550100"), Ok(()));
    }

    #[test]
    fn a_sim_that_refuses_is_left_on_its_usual_phonebook() {
        let refused = Err("AT+CPBW: +CME ERROR: 17".to_owned());
        let mut modem = Script(
            vec![
                ("AT+CPBS=\"ON\"", Ok(vec![])),
                ("AT+CPBW=1,\"+35315550100\",145", refused.clone()),
                ("AT+CPBS=\"SM\"", Ok(vec![])),
            ],
            vec![],
        );
        assert!(write(&mut modem, "+35315550100").is_err());
        assert_eq!(modem.1.last().unwrap(), "AT+CPBS=\"SM\"");

        let mut no_phonebook = Script(vec![("AT+CPBS=\"ON\"", refused)], vec![]);
        assert!(write(&mut no_phonebook, "+35315550100").is_err());
        assert_eq!(no_phonebook.1.len(), 1);
    }

    #[test]
    fn replies_end_at_a_result_code() {
        assert_eq!(outcome("OK"), Some(Ok(())));
        assert!(outcome("ERROR").unwrap().is_err());
        assert!(outcome("+CME ERROR: SIM PIN2 required").unwrap().is_err());
        assert_eq!(outcome("+CPBS: \"ON\",0,4"), None);
    }

    #[test]
    fn only_an_idle_modem_on_an_at_port_is_written() {
        let props = |primary: &str| {
            HashMap::from([
                (
                    "Device".to_owned(),
                    OwnedValue::try_from(zbus::Variant::from("md1")).unwrap(),
                ),
                (
                    "PrimaryPort".to_owned(),
                    OwnedValue::try_from(zbus::Variant::from(primary)).unwrap(),
                ),
                (
                    "Ports".to_owned(),
                    OwnedValue::try_from(zbus::Variant::from(vec![
                        ("ccmni0".to_owned(), 2_u32),
                        ("ttyC0".to_owned(), 3_u32),
                        ("cdc-wdm0".to_owned(), 6_u32),
                    ]))
                    .unwrap(),
                ),
            ])
        };
        assert_eq!(
            target(&props("ttyC0"), false),
            Some(("md1".to_owned(), "ttyC0".to_owned()))
        );
        assert_eq!(target(&props("ttyC0"), true), None);
        assert_eq!(target(&props("cdc-wdm0"), false), None);
    }
}
