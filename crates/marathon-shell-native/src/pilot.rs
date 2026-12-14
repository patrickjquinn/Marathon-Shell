//! `PilotClient`: Shipwright Pilot's session service, `org.shipwright.Pilot`
//! (pilotd), while the Pilot setting is on; off, Pilot and what it runs on
//! stay stopped.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_channel::Sender;
use async_io::Timer;
use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use futures_lite::{future, StreamExt};
use zbus::fdo::DBusProxy;
use zbus::names::BusName;

use cxx_qt_lib::QString;

use crate::systemd::SystemdManagerProxy;
use crate::{io, log};

#[cxx_qt::bridge(namespace = "marathon")]
pub mod qobject {
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        /// Pilot can be asked: it is on, and its service is activatable or
        /// on the bus.
        #[qproperty(bool, available, READ, NOTIFY)]
        /// Re-check availability every 30 s while true (unlocked).
        #[qproperty(bool, watching, READ, WRITE = set_watching, NOTIFY)]
        type PilotClient = super::PilotClientRust;

        #[cxx_name = "setWatching"]
        fn set_watching(self: Pin<&mut PilotClient>, watching: bool);
        /// The sheet over the app whose process is `pid` (0: the home
        /// screen); an older pilotd without ShowSheetFor gets ShowSheet.
        #[qinvokable]
        #[cxx_name = "showSheetFor"]
        fn show_sheet_for(self: &PilotClient, pid: u32);
        /// As `showSheetFor`, with Pilot listening; an older pilotd without
        /// ListenFor gets ShowSheetFor.
        #[qinvokable]
        #[cxx_name = "listenFor"]
        fn listen_for(self: &PilotClient, pid: u32);
        /// Starts Pilot and its models on this machine ahead of a question.
        #[qinvokable]
        fn warm(self: &PilotClient);
        /// The overlay closed: the app it was over is no longer the
        /// context of questions.
        #[qinvokable]
        #[cxx_name = "clearOnScreen"]
        fn clear_on_screen(self: &PilotClient);
        /// Asks Pilot `question`; `answered` follows.
        #[qinvokable]
        fn ask(self: &PilotClient, question: &QString);
        /// The answer's text, empty when Pilot had none.
        #[qsignal]
        fn answered(self: Pin<&mut PilotClient>, question: QString, text: QString);
    }

    impl cxx_qt::Threading for PilotClient {}
    impl cxx_qt::Initialize for PilotClient {}
}

use qobject::PilotClient;

const NAME: &str = "org.shipwright.Pilot";

/// The sockets of the on-device models and web search only Pilot uses,
/// stopped before their services so none starts one again on the way down.
/// Pilot's own service comes back by D-Bus activation.
const SOCKETS: [&str; 3] = [
    "marathon-llm-chat.socket",
    "marathon-llm-embed.socket",
    "marathon-websearch.socket",
];
const SERVICES: [&str; 6] = [
    "shoal-pilotd.service",
    "marathon-llm-chat-proxy.service",
    "marathon-llm-embed-proxy.service",
    "marathon-llm-chat.service",
    "marathon-llm-embed.service",
    "marathon-websearch.service",
];

/// The Pilot setting, off until the settings are read.
static ENABLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

#[zbus::proxy(
    interface = "org.shipwright.Pilot1",
    default_service = "org.shipwright.Pilot",
    default_path = "/org/shipwright/Pilot"
)]
trait Pilot {
    fn show_sheet_for(&self, pid: u32) -> zbus::Result<String>;
    fn show_sheet(&self) -> zbus::Result<()>;
    fn listen_for(&self, pid: u32) -> zbus::Result<String>;
    fn ask(&self, question: &str, spoken: bool) -> zbus::Result<String>;
    fn warm(&self) -> zbus::Result<()>;
    fn clear_on_screen(&self) -> zbus::Result<()>;
}

#[derive(Default)]
pub struct PilotClientRust {
    available: bool,
    watching: bool,
    /// Activatable or on the bus, whatever the setting.
    found: bool,
    actor: Option<Sender<bool>>,
}

impl cxx_qt::Initialize for PilotClient {
    fn initialize(mut self: Pin<&mut Self>) {
        let (tx, watching) = async_channel::unbounded();
        let qt = self.qt_thread();
        io::each_session_bus(move |bus| {
            let (qt, watching) = (qt.clone(), watching.clone());
            async move {
                let dbus = match DBusProxy::new(&bus).await {
                    Ok(dbus) => dbus,
                    Err(e) => return log::warn("pilot", e),
                };
                let mut owners = dbus
                    .receive_name_owner_changed_with_args(&[(0, NAME)])
                    .await
                    .ok();
                let mut watch = false;
                loop {
                    publish(&qt, available(&dbus).await);
                    let poll = async {
                        if watch {
                            Timer::after(Duration::from_secs(30)).await;
                        } else {
                            future::pending::<()>().await;
                        }
                        Some(watch)
                    };
                    let owner = async {
                        match &mut owners {
                            Some(owners) => owners.next().await.map(|_| watch),
                            None => future::pending().await,
                        }
                    };
                    match future::or(future::or(poll, owner), async {
                        watching.recv().await.ok()
                    })
                    .await
                    {
                        Some(now) => watch = now,
                        None => return,
                    }
                }
            }
        });
        self.as_mut().rust_mut().actor = Some(tx);
        let qt = self.qt_thread();
        crate::settings::with(move |mut s| {
            let on = *s.pilot_enabled();
            ENABLED.store(on, Ordering::Relaxed);
            if !on {
                io::spawn(stop_at_start());
            }
            let follow = qt.clone();
            s.as_mut()
                .on_pilot_enabled_changed(move |s| {
                    let on = *s.pilot_enabled();
                    ENABLED.store(on, Ordering::Relaxed);
                    io::spawn(switch(on));
                    follow.queue(PilotClient::show_available).ok();
                })
                .release();
            qt.queue(PilotClient::show_available).ok();
        });
    }
}

/// Activatable, or running without a service file (a developer's pilotd).
async fn available(dbus: &DBusProxy<'_>) -> bool {
    if dbus
        .list_activatable_names()
        .await
        .is_ok_and(|names| names.iter().any(|n| n.as_str() == NAME))
    {
        return true;
    }
    match BusName::try_from(NAME) {
        Ok(name) => dbus.name_has_owner(name).await.unwrap_or(false),
        Err(_) => false,
    }
}

fn publish(qt: &CxxQtThread<PilotClient>, found: bool) {
    qt.queue(move |mut obj| {
        obj.as_mut().rust_mut().found = found;
        obj.show_available();
    })
    .ok();
}

/// Starts the sockets again, or stops everything Pilot runs.
async fn switch(on: bool) {
    let switched = async {
        let manager = SystemdManagerProxy::new(&io::session_bus().await?).await?;
        if on {
            switch_units(&manager, &SOCKETS, true).await;
        } else {
            stop(&manager).await;
        }
        Ok::<(), zbus::Error>(())
    };
    if let Err(e) = switched.await {
        log::warn("pilot", e);
    }
}

/// Off as the shell starts: stopped now, and again once the graphical
/// session is up, which starts web search's socket after the first frame.
async fn stop_at_start() {
    let stopped = async {
        let manager = SystemdManagerProxy::new(&io::session_bus().await?).await?;
        manager.subscribe().await?;
        let mut removed = manager.receive_job_removed().await?;
        stop(&manager).await;
        let session = async {
            while let Some(job) = removed.next().await {
                if job
                    .args()
                    .is_ok_and(|args| args.unit == "graphical-session.target")
                {
                    return true;
                }
            }
            false
        };
        let late = async {
            Timer::after(Duration::from_secs(120)).await;
            false
        };
        if future::or(session, late).await && !enabled() {
            stop(&manager).await;
        }
        Ok::<(), zbus::Error>(())
    };
    if let Err(e) = stopped.await {
        log::warn("pilot", e);
    }
}

async fn stop(manager: &SystemdManagerProxy<'_>) {
    switch_units(manager, &SOCKETS, false).await;
    switch_units(manager, &SERVICES, false).await;
}

/// Starts or stops each unit, going on past any that fails.
async fn switch_units(manager: &SystemdManagerProxy<'_>, units: &[&str], on: bool) {
    for unit in units {
        let switched = if on {
            manager.start_unit(unit, "replace").await
        } else {
            manager.stop_unit(unit, "replace").await
        };
        if let Err(e) = switched {
            log::warn("pilot", format_args!("{unit}: {e}"));
        }
    }
}

impl PilotClient {
    fn show_available(mut self: Pin<&mut Self>) {
        let available = self.found && enabled();
        set!(self, available, available_changed, available);
    }

    fn set_watching(mut self: Pin<&mut Self>, watching: bool) {
        if watching != self.watching {
            if let Some(actor) = &self.actor {
                actor.try_send(watching).ok();
            }
            set!(self, watching, watching_changed, watching);
        }
    }

    #[allow(clippy::unused_self, reason = "an invokable")]
    fn show_sheet_for(&self, pid: u32) {
        if !enabled() {
            return;
        }
        io::spawn(async move {
            let shown = async {
                let pilot = PilotProxy::new(&io::session_bus().await?).await?;
                match pilot.show_sheet_for(pid).await {
                    Err(zbus::Error::FDO(error))
                        if matches!(*error, zbus::fdo::Error::UnknownMethod(_)) =>
                    {
                        pilot.show_sheet().await
                    }
                    shown => shown.map(drop),
                }
            };
            if let Err(e) = shown.await {
                log::warn("pilot", format_args!("ShowSheetFor: {e}"));
            }
        });
    }

    #[allow(clippy::unused_self, reason = "an invokable")]
    fn listen_for(&self, pid: u32) {
        if !enabled() {
            return;
        }
        io::spawn(async move {
            let shown = async {
                let pilot = PilotProxy::new(&io::session_bus().await?).await?;
                match pilot.listen_for(pid).await {
                    Err(zbus::Error::FDO(error))
                        if matches!(*error, zbus::fdo::Error::UnknownMethod(_)) =>
                    {
                        pilot.show_sheet_for(pid).await.map(drop)
                    }
                    shown => shown.map(drop),
                }
            };
            if let Err(e) = shown.await {
                log::warn("pilot", format_args!("ListenFor: {e}"));
            }
        });
    }

    #[allow(clippy::unused_self, reason = "an invokable")]
    fn warm(&self) {
        if !enabled() {
            return;
        }
        io::spawn(async {
            let warmed = async {
                let pilot = PilotProxy::new(&io::session_bus().await?).await?;
                pilot.warm().await
            };
            if let Err(e) = warmed.await {
                log::warn("pilot", format_args!("Warm: {e}"));
            }
        });
    }

    #[allow(clippy::unused_self, reason = "an invokable")]
    fn clear_on_screen(&self) {
        if !enabled() {
            return;
        }
        io::spawn(async {
            let cleared = async {
                let pilot = PilotProxy::new(&io::session_bus().await?).await?;
                pilot.clear_on_screen().await
            };
            if let Err(e) = cleared.await {
                log::warn("pilot", format_args!("ClearOnScreen: {e}"));
            }
        });
    }

    fn ask(&self, question: &QString) {
        if !enabled() {
            return;
        }
        let question = question.to_string();
        let qt = self.qt_thread();
        io::spawn(async move {
            let reply = async {
                let pilot = PilotProxy::new(&io::session_bus().await?).await?;
                pilot.ask(&question, false).await
            };
            let text = match reply.await {
                Ok(json) => answer_text(&json),
                Err(e) => {
                    log::warn("pilot", format_args!("Ask: {e}"));
                    String::new()
                }
            };
            qt.queue(move |obj| {
                obj.answered(QString::from(&question), QString::from(&text));
            })
            .ok();
        });
    }
}

/// The text of the reply's cards (an answer, a set timer's line), one per line.
fn answer_text(json: &str) -> String {
    let reply: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    reply["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|card| card["text"].as_str().or_else(|| card["title"].as_str()))
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
