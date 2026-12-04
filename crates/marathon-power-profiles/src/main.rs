//! marathon-power-profiles: the power-profiles D-Bus service
//! (`org.freedesktop.UPower.PowerProfiles`) on a phone, where a profile is
//! only the CPU governor: power-saver `powersave`, balanced the device
//! profile's governor, performance `performance`. It sleeps between calls.
//! A profile chosen by hand lasts across restarts, except performance; a
//! hold (`HoldProfile`) lasts while its caller is on the bus and is never
//! kept. Switching or holding takes polkit's yes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use futures_lite::StreamExt;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::Str;
use zbus::{fdo, interface, OwnedVariant, Variant};

const BUS_NAME: &str = "org.freedesktop.UPower.PowerProfiles";
const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const ACTION: &str = "org.marathonos.power-profiles.switch";
const PROFILES: [&str; 3] = ["power-saver", "balanced", "performance"];
const CPUFREQ: &str = "/sys/devices/system/cpu/cpufreq";
const DEVICE_PROFILE: &str = "/etc/marathon/device-profile.conf";

#[allow(clippy::print_stderr, reason = "journald collects stderr")]
fn log(message: &str) {
    eprintln!("marathon-power-profiles: {message}");
}

/// The governors a profile asks for, best first.
fn governors(profile: &str) -> Vec<String> {
    match profile {
        "power-saver" => vec!["powersave".into()],
        "performance" => vec!["performance".into()],
        _ => {
            let device = fs::read_to_string(DEVICE_PROFILE)
                .unwrap_or_default()
                .lines()
                .find_map(|l| l.trim().strip_prefix("CPU_GOVERNOR="))
                .map(|g| g.trim_matches(['"', '\'']).to_owned());
            device
                .into_iter()
                .chain(["ondemand".into(), "schedutil".into()])
                .collect()
        }
    }
}

/// Puts each CPU policy on the first of the profile's governors it has.
fn apply(profile: &str) {
    let wanted = governors(profile);
    for policy in fs::read_dir(CPUFREQ).into_iter().flatten().flatten() {
        let dir = policy.path();
        let available =
            fs::read_to_string(dir.join("scaling_available_governors")).unwrap_or_default();
        let Some(governor) = wanted
            .iter()
            .find(|g| available.split_whitespace().any(|a| a == g.as_str()))
        else {
            log(&format!("{}: none of {wanted:?} available", dir.display()));
            continue;
        };
        if let Err(e) = fs::write(dir.join("scaling_governor"), governor) {
            log(&format!("{}: {governor}: {e}", dir.display()));
        }
    }
}

fn state_file() -> Option<PathBuf> {
    env::var_os("STATE_DIRECTORY").map(|d| Path::new(&d).join("profile"))
}

/// The kept profile a boot starts in: never performance, which pins the
/// clocks at their top.
fn kept(saved: &str) -> &'static str {
    match saved.trim() {
        "power-saver" => "power-saver",
        _ => "balanced",
    }
}

async fn authorized(conn: &zbus::Connection, header: &Header<'_>) -> fdo::Result<()> {
    let sender = header
        .sender()
        .ok_or_else(|| fdo::Error::AccessDenied("unknown caller".into()))?
        .to_string();
    let subject = (
        "system-bus-name",
        HashMap::from([("name", Variant::from(sender.as_str()))]),
    );
    let reply = conn
        .call_method(
            Some("org.freedesktop.PolicyKit1"),
            "/org/freedesktop/PolicyKit1/Authority",
            Some("org.freedesktop.PolicyKit1.Authority"),
            "CheckAuthorization",
            &(subject, ACTION, HashMap::<&str, &str>::new(), 0_u32, ""),
        )
        .await?;
    let (yes, _, _): (bool, bool, HashMap<String, String>) = reply.body().deserialize()?;
    if yes {
        Ok(())
    } else {
        Err(fdo::Error::AccessDenied("not authorized".into()))
    }
}

struct Hold {
    cookie: u32,
    profile: String,
    reason: String,
    application: String,
    owner: String,
}

struct Profiles {
    /// The profile chosen by hand.
    chosen: String,
    holds: Vec<Hold>,
    next_cookie: u32,
}

impl Profiles {
    /// As in power-profiles-daemon, a power-saver hold wins over a
    /// performance one, and either over the profile chosen by hand.
    fn active(&self) -> &str {
        ["power-saver", "performance"]
            .into_iter()
            .find(|p| self.holds.iter().any(|h| h.profile == *p))
            .unwrap_or(&self.chosen)
    }

    /// Ends the holds `gone` picks.
    async fn release(&mut self, emitter: &SignalEmitter<'_>, gone: impl Fn(&Hold) -> bool) {
        let before = self.active().to_owned();
        let (released, kept): (Vec<_>, Vec<_>) = self.holds.drain(..).partition(|h| gone(h));
        self.holds = kept;
        self.announce(emitter, &before).await;
        for hold in released {
            Self::profile_released(emitter, hold.cookie).await.ok();
        }
    }

    async fn announce(&self, emitter: &SignalEmitter<'_>, before: &str) {
        if self.active() != before {
            apply(self.active());
            self.active_profile_changed(emitter).await.ok();
        }
        self.active_profile_holds_changed(emitter).await.ok();
    }
}

#[interface(name = "org.freedesktop.UPower.PowerProfiles")]
#[allow(clippy::unused_self, reason = "D-Bus properties")]
impl Profiles {
    #[zbus(property)]
    fn active_profile(&self) -> String {
        self.active().to_owned()
    }

    /// A choice by hand ends every hold, as in power-profiles-daemon.
    #[zbus(property)]
    async fn set_active_profile(
        &mut self,
        profile: String,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Option<Header<'_>>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        if !PROFILES.contains(&profile.as_str()) {
            return Err(fdo::Error::InvalidArgs(format!("no profile {profile}")));
        }
        let header = header.ok_or_else(|| fdo::Error::AccessDenied("unknown caller".into()))?;
        authorized(conn, &header).await?;
        if let Some(file) = state_file() {
            fs::write(file, &profile).ok();
        }
        let before = self.active().to_owned();
        self.chosen = profile;
        let (released, kept): (Vec<_>, Vec<_>) = self.holds.drain(..).partition(|_| true);
        self.holds = kept;
        self.announce(&emitter, &before).await;
        for hold in released {
            Self::profile_released(&emitter, hold.cookie).await.ok();
        }
        Ok(())
    }

    async fn hold_profile(
        &mut self,
        profile: String,
        reason: String,
        application_id: String,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<u32> {
        if profile != "performance" && profile != "power-saver" {
            return Err(fdo::Error::InvalidArgs(format!("cannot hold {profile}")));
        }
        authorized(conn, &header).await?;
        let owner = header
            .sender()
            .ok_or_else(|| fdo::Error::AccessDenied("unknown caller".into()))?
            .to_string();
        let before = self.active().to_owned();
        self.next_cookie = self.next_cookie.wrapping_add(1).max(1);
        let cookie = self.next_cookie;
        self.holds.push(Hold {
            cookie,
            profile,
            reason,
            application: application_id,
            owner,
        });
        self.announce(&emitter, &before).await;
        Ok(cookie)
    }

    async fn release_profile(
        &mut self,
        cookie: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let sender = header.sender().map(ToString::to_string);
        if !self
            .holds
            .iter()
            .any(|h| h.cookie == cookie && Some(&h.owner) == sender.as_ref())
        {
            return Err(fdo::Error::InvalidArgs(format!("no hold {cookie}")));
        }
        self.release(&emitter, |h| h.cookie == cookie).await;
        Ok(())
    }

    #[zbus(signal)]
    async fn profile_released(emitter: &SignalEmitter<'_>, cookie: u32) -> zbus::Result<()>;

    #[zbus(property)]
    fn profiles(&self) -> Vec<HashMap<&'static str, Variant<'static>>> {
        PROFILES
            .iter()
            .map(|p| {
                HashMap::from([
                    ("Profile", Variant::from(*p)),
                    ("Driver", Variant::from("marathon")),
                    ("CpuDriver", Variant::from("marathon")),
                    ("PlatformDriver", Variant::from("placeholder")),
                ])
            })
            .collect()
    }

    #[zbus(property)]
    fn performance_degraded(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn actions(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn active_profile_holds(&self) -> Vec<HashMap<String, OwnedVariant>> {
        let text = |s: &str| OwnedVariant::from(Str::from(s.to_owned()));
        self.holds
            .iter()
            .map(|h| {
                HashMap::from([
                    ("Profile".to_owned(), text(&h.profile)),
                    ("Reason".to_owned(), text(&h.reason)),
                    ("ApplicationId".to_owned(), text(&h.application)),
                ])
            })
            .collect()
    }

    #[zbus(property)]
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }
}

/// Ends the holds of callers that leave the bus.
async fn release_departed(conn: &zbus::Connection) -> zbus::Result<()> {
    let dbus = fdo::DBusProxy::new(conn).await?;
    let mut changes = dbus.receive_name_owner_changed().await?;
    let iface = conn.object_server().interface::<_, Profiles>(PATH).await?;
    while let Some(change) = changes.next().await {
        let Ok(args) = change.args() else { continue };
        if args.new_owner().is_some() || !args.name().starts_with(':') {
            continue;
        }
        let gone = args.name().to_string();
        let mut profiles = iface.get_mut().await;
        if profiles.holds.iter().any(|h| h.owner == gone) {
            profiles
                .release(iface.signal_emitter(), |h| h.owner == gone)
                .await;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let chosen = state_file()
        .and_then(|f| fs::read_to_string(f).ok())
        .map_or("balanced", |saved| kept(&saved))
        .to_owned();
    apply(&chosen);
    let profiles = Profiles {
        chosen,
        holds: Vec::new(),
        next_cookie: 0,
    };
    let served = zbus::block_on(async {
        let conn = zbus::connection::Builder::system()
            .serve_at(PATH, profiles)
            .name(BUS_NAME)
            .build()
            .await?;
        release_departed(&conn).await?;
        std::future::pending::<()>().await;
        zbus::Result::Ok(())
    });
    if let Err(e) = served {
        log(&format!("cannot serve {BUS_NAME}: {e}"));
    }
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(chosen: &str, holds: &[&str]) -> Profiles {
        Profiles {
            chosen: chosen.into(),
            holds: holds
                .iter()
                .zip(1..)
                .map(|(p, cookie)| Hold {
                    cookie,
                    profile: (*p).into(),
                    reason: String::new(),
                    application: String::new(),
                    owner: ":1.1".into(),
                })
                .collect(),
            next_cookie: 0,
        }
    }

    #[test]
    fn a_boot_never_starts_in_performance() {
        assert_eq!(kept("performance\n"), "balanced");
        assert_eq!(kept("power-saver"), "power-saver");
        assert_eq!(kept("balanced"), "balanced");
        assert_eq!(kept("anything"), "balanced");
    }

    #[test]
    fn a_hold_wins_over_the_choice_and_saver_over_performance() {
        assert_eq!(held("balanced", &[]).active(), "balanced");
        assert_eq!(held("balanced", &["performance"]).active(), "performance");
        assert_eq!(
            held("performance", &["performance", "power-saver"]).active(),
            "power-saver"
        );
    }
}
