// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

//! Wiring: configuration, store, adapters, backends and the pipeline, then
//! the D-Bus service and the privacy-switch watcher.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::adapters::{self, Adapters, Missing};
use crate::config::{Config, JevConfig};
use crate::dbus::{BackendFactory, PilotService, BUS_NAME, PATH};
use crate::jev::{HttpJev, JevClient, LocalJev, ScoreJev};
use crate::llm::{LlmClient, OpenAiClient};
use crate::localtime::{self, LocalNow};
use crate::pipeline::{Backends, Pipeline, PipelineParts, TurnResult};
use crate::privacy::{self, Offline, OfflineControl, PrivacySwitch};
use crate::redact::Redactor;
use crate::remote::{Credential, Remote};
use crate::settings::{Settings, SettingsFile};
use crate::store::{EgressSink, Store, StoreError};
use crate::system_tools::{self, SystemTools};
use crate::tools::Registry;
use crate::triage::{Incoming, Triage};

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{0}")]
    Store(#[from] StoreError),
    #[error("HTTP client: {0}")]
    Http(#[from] reqwest::Error),
    #[error("session bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("backend {0} is not configured")]
    Backend(String),
    #[error("direct mode: {0}")]
    Direct(#[from] crate::direct::KeyFileError),
}

/// `[direct]` with its key file present: the standard backend goes
/// straight to Groq and Jev with the owner's keys, and web search is not
/// offered. `None`: not set up.
pub fn direct_mode(cfg: &mut Config) -> Result<Option<crate::direct::Direct>, StartError> {
    let d = cfg.direct.clone();
    let Some(path) = d.key_path().filter(|_| d.enabled) else {
        return Ok(None);
    };
    if !path.exists() {
        log::info!("no {}: the model on the phone instead", path.display());
        return Ok(None);
    }
    let (groq, jev) = crate::direct::read_keys(&path)?;
    let standard = cfg
        .backends
        .get_mut("standard")
        .ok_or_else(|| StartError::Backend("standard".into()))?;
    standard.jev = match std::mem::replace(
        &mut standard.jev,
        JevConfig::Jev {
            url: String::new(),
            model: String::new(),
            provider: String::new(),
        },
    ) {
        JevConfig::Jev { model, .. } => JevConfig::Jev {
            url: d.jev_url.clone(),
            model,
            provider: "jev".into(),
        },
        other => other,
    };
    standard.llm.url.clone_from(&d.llm_url);
    standard.llm.provider = "groq".into();
    cfg.web_search_url.clear();
    log::info!(
        "direct mode: Groq and Jev with the keys in {}",
        path.display()
    );
    Ok(Some(crate::direct::Direct {
        jev: crate::direct::Upstream {
            url: d.jev_url,
            key: jev,
            region: None,
        },
        llm: crate::direct::Upstream {
            url: d.llm_url,
            key: groq,
            region: Some(d.llm_region),
        },
        region_header: standard.llm.region_header.to_ascii_lowercase(),
        max_completion_tokens: d.max_completion_tokens,
    }))
}

/// Inputs to [`build`].
pub struct Options {
    pub config: Config,
    /// `None`: in-memory store and settings (`--ask`, tests).
    pub data_dir: Option<PathBuf>,
    pub session: Option<zbus::Connection>,
    pub system: Option<zbus::Connection>,
    /// Replaces the Sailfish adapters (tests).
    pub adapters: Option<Adapters>,
    /// Replaces the HTTP credential (tests use none).
    pub credential: Option<Credential>,
    pub now: fn() -> LocalNow,
}

pub struct Daemon {
    pub pipeline: Arc<Pipeline>,
    pub store: Arc<Store>,
    pub settings: Arc<Mutex<SettingsFile>>,
    pub live: Arc<Mutex<Settings>>,
    pub offline_ctl: Arc<OfflineControl>,
    pub offline: Offline,
    pub factory: BackendFactory,
    pub backend_names: Vec<String>,
    pub adapters: Arc<Adapters>,
    pub triage: Arc<Triage>,
    pub events: Arc<crate::events::EventsEntry>,
    pub events_requested: Arc<std::sync::atomic::AtomicU32>,
    pub open_events: Vec<String>,
    pub sheet_requested: Arc<std::sync::atomic::AtomicU32>,
    pub listen_requested: Arc<std::sync::atomic::AtomicU32>,
    /// What the last `ShowSheet`, `ListenFor` or `OpenEvents` asked for
    /// ("sheet", "listen", "events") and when, for an app just started to
    /// take.
    pub launch_request: Arc<std::sync::Mutex<Option<(String, std::time::Instant)>>>,
    pub open_sheet: Vec<String>,
    /// Health URLs of the models on this machine, asked when the app
    /// opens so their socket-activated servers load before the question.
    pub warm: Vec<String>,
    pub http: reqwest::Client,
    /// Who may call the D-Bus interface: on Marathon, Pilot and the shell.
    pub callers: Arc<crate::callers::Callers>,
    pub models: Arc<crate::models::Models>,
}

/// The health URLs of the servers on this machine to warm: the router's
/// embeddings in local mode, and the chat model when it answers too.
fn local_health_urls(config: &Config) -> Vec<String> {
    if !config.local.enabled {
        return Vec::new();
    }
    // The router runs on the phone even when a cloud model answers (Groq):
    // started cold, it made the first question after boot take 10 s.
    let chat = config
        .backends
        .get("standard")
        .is_some_and(|b| b.llm.provider == "local");
    chat.then_some(&config.local.llm_url)
        .into_iter()
        .chain([&config.local.embed_url])
        .filter_map(|url| {
            let mut url = reqwest::Url::parse(url).ok()?;
            url.set_path("/health");
            url.set_query(None);
            Some(url.into())
        })
        .collect()
}

/// The models local mode answers with, when the chat model is the phone's.
fn local_models(config: &Config, system: Option<zbus::Connection>) -> crate::models::Models {
    let run = PathBuf::from(&config.local.models_command);
    let on_phone = config.local.enabled
        && config
            .backends
            .get("standard")
            .is_some_and(|b| b.llm.provider == "local")
        && run.exists();
    crate::models::Models::new(on_phone.then_some(run), system)
}

fn sailfish_adapters(
    cfg: &Config,
    session: Option<&zbus::Connection>,
    system: Option<&zbus::Connection>,
) -> Adapters {
    if let Some(c) = session.filter(|c| adapters::marathon::present(c)) {
        log::info!("Marathon shell found: using its clock, calendar, contacts, phone and radios");
        return marathon_adapters(cfg, c);
    }
    // While the privileged group is held back the databases are the
    // account's own, never paths from the configuration (privilege.rs).
    let held = crate::privilege::held_back();
    let calendar: Box<dyn adapters::Calendar> = match cfg
        .adapters
        .calendar_db
        .clone()
        .filter(|_| !held)
        .or_else(adapters::calendar::default_path)
    {
        Some(path) => Box::new(adapters::calendar::Mkcal {
            path,
            utc_offset: || localtime::now().utc_offset,
        }),
        None => Box::new(Missing("the calendar")),
    };
    let contacts: Arc<dyn adapters::Contacts> = match cfg
        .adapters
        .contacts_db
        .clone()
        .filter(|_| !held)
        .or_else(adapters::contacts::default_path)
    {
        Some(path) => Arc::new(adapters::contacts::SqliteContacts::new(path)),
        None => Arc::new(Missing("the address book")),
    };
    Adapters {
        clock: match system {
            Some(c) => Box::new(adapters::clock::TimedClock { system: c.clone() }),
            None => Box::new(Missing("the clock service")),
        },
        media: match session {
            Some(c) => Box::new(adapters::media::Mpris { session: c.clone() }),
            None => Box::new(Missing("media control")),
        },
        calendar,
        contacts,
        telephony: match system {
            Some(c) => Box::new(adapters::telephony::Ofono { system: c.clone() }),
            None => Box::new(Missing("telephony")),
        },
        toggles: match system {
            Some(c) => Box::new(adapters::connman::ConnMan { system: c.clone() }),
            None => Box::new(Missing("device settings")),
        },
        voice: match session {
            Some(c) => Box::new(adapters::voice::SystemdVoice {
                session: c.clone(),
                unit: cfg.adapters.voice_unit.clone(),
            }),
            None => Box::new(Missing("voice")),
        },
        speech: match adapters::voice::TtsSocket::default_path() {
            Some(path) => Box::new(adapters::voice::TtsSocket::new(path)),
            None => Box::new(Missing("speech")),
        },
        notifier: match session {
            Some(c) => Box::new(adapters::FdoNotifier { session: c.clone() }),
            None => Box::new(Missing("notifications")),
        },
        stock: match session {
            Some(c) => Box::new(adapters::stock::JollaApps { session: c.clone() }),
            None => Box::new(Missing("the phone's apps")),
        },
    }
}

/// Marathon OS: the shell's services (`adapters::marathon`); media,
/// notifications and speech as on Sailfish.
fn marathon_adapters(cfg: &Config, session: &zbus::Connection) -> Adapters {
    use adapters::marathon::{
        ShellCalendar, ShellClock, ShellContacts, ShellTelephony, ShellToggles,
    };
    Adapters {
        clock: Box::new(ShellClock::new(session.clone())),
        media: Box::new(adapters::media::Mpris {
            session: session.clone(),
        }),
        calendar: Box::new(ShellCalendar {
            session: session.clone(),
        }),
        contacts: Arc::new(ShellContacts::new(session.clone())),
        telephony: Box::new(ShellTelephony {
            session: session.clone(),
        }),
        toggles: Box::new(ShellToggles {
            session: session.clone(),
        }),
        voice: Box::new(adapters::voice::SystemdVoice {
            session: session.clone(),
            unit: cfg.adapters.voice_unit.clone(),
        }),
        speech: match adapters::voice::TtsSocket::default_path() {
            Some(path) => Box::new(adapters::voice::TtsSocket::new(path)),
            None => Box::new(Missing("speech")),
        },
        notifier: Box::new(adapters::FdoNotifier {
            session: session.clone(),
        }),
        // Marathon's Notes, Mail, Messages and Settings, through their Keel
        // actions (stock.rs).
        stock: Box::new(adapters::stock::JollaApps {
            session: session.clone(),
        }),
    }
}

/// Builds the named backend pair from configuration.
pub fn make_backends(cfg: &Config, name: &str, remote: &Remote) -> Option<Backends> {
    let b = cfg.backends.get(name)?;
    let jev: Arc<dyn JevClient> = match &b.jev {
        JevConfig::Jev {
            url,
            model,
            provider,
        } => Arc::new(HttpJev {
            remote: remote.clone(),
            url: url.clone(),
            model: model.clone(),
            provider: provider.clone(),
        }),
        JevConfig::Local { url } => Arc::new(LocalJev {
            remote: remote.clone(),
            embed_url: url.clone(),
            cache: std::sync::Mutex::default(),
            last_query: std::sync::Mutex::default(),
        }),
        JevConfig::Score {
            url,
            model,
            provider,
            labels,
            yes,
            no,
        } => Arc::new(ScoreJev {
            remote: remote.clone(),
            url: url.clone(),
            model: model.clone(),
            provider: provider.clone(),
            labels: labels.clone(),
            yes: yes.clone(),
            no: no.clone(),
        }),
    };
    let llm: Arc<dyn LlmClient> = Arc::new(OpenAiClient {
        remote: remote.clone(),
        url: b.llm.url.clone(),
        model: b.llm.model.clone(),
        provider: b.llm.provider.clone(),
        region_header: b.llm.region_header.to_ascii_lowercase(),
        allowed_regions: b.llm.allowed_regions.clone(),
        effort: (&b.llm.effort).into(),
        max_completion_tokens: b.llm.max_completion_tokens,
    });
    Some(Backends {
        name: name.to_owned(),
        jev,
        llm,
    })
}

/// Triage (spec section 5.3) and its Events view entry.
fn proactive(
    pipeline: &Arc<Pipeline>,
    store: &Arc<Store>,
    live: &Arc<Mutex<Settings>>,
    offline: &Offline,
    adapters: &Arc<Adapters>,
    cfg: &Config,
    now: fn() -> LocalNow,
) -> (Arc<Triage>, Arc<crate::events::EventsEntry>) {
    let triage = Arc::new(Triage::new(
        Arc::clone(pipeline),
        Arc::clone(store),
        Arc::clone(live),
        offline.clone(),
        Arc::clone(adapters),
        cfg.triage.clone(),
        now,
    ));
    let events = Arc::new(crate::events::EventsEntry::new(
        cfg.events.notification,
        Arc::clone(store),
        Arc::clone(adapters),
        Arc::clone(live),
        offline.clone(),
    ));
    (triage, events)
}

/// The standard backend is the model on this machine, which stamps no
/// processing region of its own. With `[direct]` on too and a Groq key in
/// its key file, tools are still picked on the phone and the model is
/// Groq's (the configured cloud model).
pub fn local_mode(cfg: &mut Config) -> Result<crate::direct::Direct, StartError> {
    let l = cfg.local.clone();
    let d = cfg.direct.clone();
    let groq = match d.key_path().filter(|p| d.enabled && p.exists()) {
        Some(path) => Some(crate::direct::read_key(&path, "PILOT_RELAY_GROQ_KEY")?),
        None => None,
    };
    let standard = cfg
        .backends
        .get_mut("standard")
        .ok_or_else(|| StartError::Backend("standard".into()))?;
    standard.jev = JevConfig::Local {
        url: l.embed_url.clone(),
    };
    let llm = if let Some(key) = groq {
        standard.llm.url.clone_from(&d.llm_url);
        standard.llm.provider = "groq".into();
        standard.llm.allowed_regions = vec![d.llm_region.clone()];
        log::info!(
            "local mode with Groq: tools picked on the phone, {} answers",
            standard.llm.model
        );
        crate::direct::Upstream {
            url: d.llm_url,
            key,
            region: Some(d.llm_region),
        }
    } else {
        standard.llm.url.clone_from(&l.llm_url);
        standard.llm.model.clone_from(&l.model);
        standard.llm.provider = "local".into();
        standard.llm.allowed_regions = vec!["device".into()];
        log::info!("local mode: the model at {}", l.llm_url);
        crate::direct::Upstream {
            url: l.llm_url,
            key: String::new(),
            region: Some("device".into()),
        }
    };
    cfg.web_search_url.clone_from(&l.web_search_url);
    cfg.timeout_secs = cfg.timeout_secs.max(l.timeout_secs);
    Ok(crate::direct::Direct {
        jev: crate::direct::Upstream {
            url: String::new(),
            key: String::new(),
            region: None,
        },
        max_completion_tokens: if llm.key.is_empty() {
            l.max_completion_tokens
        } else {
            d.max_completion_tokens
        },
        llm,
        region_header: standard.llm.region_header.to_ascii_lowercase(),
    })
}

/// The given credential, else direct mode's keys when `[direct]` is set up
/// and `[local]` is not on, else the model on this machine.
fn choose_credential(
    given: Option<Credential>,
    config: &mut Config,
) -> Result<Credential, StartError> {
    if let Some(c) = given {
        return Ok(c);
    }
    let direct = if config.local.enabled {
        None
    } else {
        direct_mode(config)?
    };
    let d = match direct {
        Some(d) => d,
        None => local_mode(config)?,
    };
    Ok(Credential::Direct(Arc::new(d)))
}

pub fn build(opts: Options) -> Result<Daemon, StartError> {
    let Options {
        mut config,
        data_dir,
        session,
        system,
        adapters: injected,
        credential,
        now,
    } = opts;
    let store = Arc::new(match &data_dir {
        Some(d) => Store::open(&d.join("pilot.db"))?,
        None => Store::memory()?,
    });
    let settings_file = SettingsFile::load(data_dir.as_ref().map(|d| d.join("settings.json")));
    let live = Arc::new(Mutex::new(settings_file.current.clone()));
    let (ctl, offline) = privacy::offline_state(false);
    let egress: Arc<dyn EgressSink> = Arc::<Store>::clone(&store);
    let http = crate::remote::http_client()?;
    let credential = choose_credential(credential, &mut config)?;
    let warm = local_health_urls(&config);
    let models = Arc::new(local_models(&config, system.clone()));
    let remote = Remote::new(
        http.clone(),
        credential,
        egress,
        offline.clone(),
        Duration::from_secs(config.timeout_secs),
    );
    // The shell may not own its name yet (it restarts): the file that
    // declares pilotd to it says the same thing without a race.
    let marathon = session.as_ref().is_some_and(|c| {
        adapters::marathon::present(c)
            || std::path::Path::new("/usr/share/marathon-shell/services/shoal-pilotd.service.json")
                .exists()
    });
    let adapters = Arc::new(
        injected.unwrap_or_else(|| sailfish_adapters(&config, session.as_ref(), system.as_ref())),
    );
    let tools = Arc::new(SystemTools {
        adapters: Arc::clone(&adapters),
        now,
        local_at: localtime::at,
    });
    let mut registry = Registry::new();
    system_tools::register(&mut registry, &tools);
    crate::web::register(&mut registry, remote.clone(), &config.web_search_url);
    crate::weather::register(&mut registry);
    crate::memory::register(&mut registry, Arc::clone(&store));

    let chosen = settings_file.current.backend.clone();
    let cfg = Arc::new(config);
    let factory: BackendFactory = {
        let cfg = Arc::clone(&cfg);
        let remote = remote;
        Arc::new(move |name: &str| make_backends(&cfg, name, &remote))
    };
    let backends = factory(&chosen)
        .or_else(|| factory("standard"))
        .ok_or_else(|| StartError::Backend(chosen.clone()))?;
    let pipeline = Arc::new(Pipeline::new(PipelineParts {
        redactor: Redactor::new(Box::new(adapters::NamesFrom(Arc::clone(
            &adapters.contacts,
        )))),
        backends,
        registry,
        store: Arc::clone(&store),
        thresholds: cfg.thresholds,
        settings: Arc::clone(&live),
        offline: offline.clone(),
        max_rounds: cfg.max_tool_rounds.max(1),
        now,
    }));
    let (triage, events) = proactive(&pipeline, &store, &live, &offline, &adapters, &cfg, now);
    Ok(Daemon {
        events,
        events_requested: Arc::default(),
        open_events: cfg.events.open_command.clone(),
        sheet_requested: Arc::default(),
        listen_requested: Arc::default(),
        launch_request: Arc::default(),
        open_sheet: cfg.sheet.open_command.clone(),
        triage,
        pipeline,
        store,
        settings: Arc::new(Mutex::new(settings_file)),
        live,
        offline_ctl: Arc::new(ctl),
        offline,
        factory,
        backend_names: cfg.backends.keys().cloned().collect(),
        adapters,
        warm,
        http,
        callers: Arc::new(crate::callers::Callers::new(if marathon {
            crate::callers::Policy::Marathon
        } else {
            crate::callers::Policy::Any
        })),
        models,
    })
}

impl Daemon {
    /// The D-Bus object for this daemon, served on `conn`. Call from within
    /// the Tokio runtime.
    pub fn service(&self, conn: &zbus::Connection) -> PilotService {
        PilotService {
            pipeline: Arc::clone(&self.pipeline),
            settings: Arc::clone(&self.settings),
            live: Arc::clone(&self.live),
            store: Arc::clone(&self.store),
            offline: self.offline.clone(),
            backends: self.backend_names.clone(),
            factory: Arc::clone(&self.factory),
            adapters: Arc::clone(&self.adapters),
            triage: Arc::clone(&self.triage),
            events: Arc::clone(&self.events),
            events_requested: Arc::clone(&self.events_requested),
            open_events: self.open_events.clone(),
            sheet_requested: Arc::clone(&self.sheet_requested),
            listen_requested: Arc::clone(&self.listen_requested),
            launch_request: Arc::clone(&self.launch_request),
            open_sheet: self.open_sheet.clone(),
            runtime: tokio::runtime::Handle::current(),
            card_owners: Arc::default(),
            warm: self.warm.clone(),
            http: self.http.clone(),
            callers: Arc::clone(&self.callers),
            session: conn.clone(),
            models: Arc::clone(&self.models),
        }
    }

    /// Applies a privacy-switch state: offline flag, pending requests
    /// dropped, `pilot-voice` stopped, `Offline` property signalled.
    pub async fn apply_privacy(&self, engaged: bool, conn: Option<&zbus::Connection>) {
        if !self.offline_ctl.set(engaged) {
            return;
        }
        if engaged {
            log::info!("privacy switch engaged: offline, voice stopped, pending dropped");
            self.pipeline.drop_pending();
            self.adapters.speech.stop();
            if let Err(e) = self.adapters.voice.stop().await {
                log::warn!("stopping pilot-voice: {e}");
            }
        } else {
            log::info!("privacy switch released: online");
        }
        // The Events view entry goes while offline and comes back after.
        self.events.refresh().await;
        if let Some(conn) = conn {
            if let Ok(iface) = conn
                .object_server()
                .interface::<_, PilotService>(PATH)
                .await
            {
                iface
                    .get()
                    .await
                    .offline_changed(iface.signal_emitter())
                    .await
                    .ok();
            }
        }
    }

    /// Reads the switch once, then follows it. Unknown state is treated as
    /// engaged (fail closed).
    pub async fn follow_switch(
        self: Arc<Self>,
        switch: Arc<dyn PrivacySwitch>,
        conn: Option<zbus::Connection>,
    ) {
        let initial = switch.current().await.unwrap_or_else(|e| {
            log::warn!("privacy switch state unknown ({e}); staying offline");
            true
        });
        self.apply_privacy(initial, conn.as_ref()).await;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let watcher = {
            let switch = Arc::clone(&switch);
            tokio::spawn(async move {
                switch
                    .watch(Box::new(move |v| {
                        tx.send(v).ok();
                    }))
                    .await;
            })
        };
        while let Some(v) = rx.recv().await {
            self.apply_privacy(v, conn.as_ref()).await;
        }
        watcher.abort();
    }
}

impl Daemon {
    /// Runs a spoken turn whenever `pilot-voice`'s wake-word hook fires.
    pub async fn follow_wake(self: Arc<Self>, conn: zbus::Connection) {
        use futures_util::StreamExt as _;
        let Ok(p) = zbus::Proxy::new(
            &conn,
            adapters::voice::VOICE_BUS_NAME,
            adapters::voice::VOICE_PATH,
            adapters::voice::VOICE_INTERFACE,
        )
        .await
        else {
            return;
        };
        let Ok(mut wakes) = p.receive_signal("WakeWord").await else {
            return;
        };
        while wakes.next().await.is_some() {
            let r = listen_turn(&self.pipeline, &self.adapters, &self.offline).await;
            if let Ok(iface) = conn
                .object_server()
                .interface::<_, PilotService>(PATH)
                .await
            {
                let json = serde_json::to_string(&r).unwrap_or_default();
                PilotService::turn_finished(iface.signal_emitter(), &json)
                    .await
                    .ok();
                iface
                    .get()
                    .await
                    .last_response_changed(iface.signal_emitter())
                    .await
                    .ok();
            }
        }
    }
}

impl Daemon {
    /// Triages each incoming event (spec section 5.3) and announces the
    /// result with `TriageAdded` on `conn`.
    pub async fn run_triage(
        self: Arc<Self>,
        mut rx: tokio::sync::mpsc::Receiver<Incoming>,
        conn: Option<zbus::Connection>,
    ) {
        while let Some(ev) = rx.recv().await {
            let Ok(item) = self.triage.handle(&ev).await else {
                continue;
            };
            self.events.refresh().await;
            let Some(conn) = &conn else { continue };
            if let Ok(iface) = conn
                .object_server()
                .interface::<_, PilotService>(PATH)
                .await
            {
                let json = serde_json::to_string(&item).unwrap_or_default();
                PilotService::triage_added(iface.signal_emitter(), &json)
                    .await
                    .ok();
            }
        }
    }

    /// Starts the feeders: the notification monitor (on `monitor`, a
    /// connection of its own) and the calendar poll.
    pub fn start_triage(
        self: &Arc<Self>,
        monitor: Option<zbus::Connection>,
        conn: Option<zbus::Connection>,
    ) {
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        if let Some(m) = monitor {
            let tx = tx.clone();
            tokio::spawn(async move {
                if let Err(e) = crate::triage::watch_notifications(m, tx).await {
                    log::warn!("notification triage unavailable: {e}");
                }
            });
        }
        tokio::spawn(crate::triage::watch_calendar(
            Arc::clone(&self.adapters),
            Arc::clone(&self.triage),
            tx,
        ));
        tokio::spawn(Arc::clone(self).run_triage(rx, conn));
    }
}

/// Registers the service on `conn` (already owning or about to own
/// [`BUS_NAME`]).
pub async fn serve_on(d: &Daemon, conn: &zbus::Connection) -> zbus::Result<()> {
    conn.object_server().at(PATH, d.service(conn)).await?;
    conn.request_name(BUS_NAME).await?;
    let mut models = d.models.subscribe();
    let on = conn.clone();
    tokio::spawn(async move {
        while models.changed().await.is_ok() {
            if let Ok(iface) = on.object_server().interface::<_, PilotService>(PATH).await {
                iface
                    .get()
                    .await
                    .model_state_changed(iface.signal_emitter())
                    .await
                    .ok();
            }
        }
    });
    // A turn's stages, as TurnProgress signals.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    d.pipeline.set_progress(tx);
    let conn = conn.clone();
    tokio::spawn(async move {
        while let Some(stage) = rx.recv().await {
            if let Ok(iface) = conn
                .object_server()
                .interface::<_, PilotService>(PATH)
                .await
            {
                PilotService::turn_progress(iface.signal_emitter(), &stage)
                    .await
                    .ok();
            }
        }
    });
    Ok(())
}

const VOICE_UNAVAILABLE: &str =
    "Speaking to Pilot isn't available on this phone yet. Type your question instead.";

/// A push-to-talk turn: `pilot-voice` hears it, the pipeline handles the
/// transcript as a spoken turn, and `pilot-tts` speaks the headline.
pub async fn listen_turn(
    pipeline: &Pipeline,
    adapters: &Adapters,
    offline: &Offline,
) -> TurnResult {
    use crate::pipeline::Card;
    if offline.is_offline() {
        return pipeline.record(TurnResult::single(
            pipeline.turn_id(),
            "offline",
            Card::Offline {
                text: "The microphone is closed while Pilot is offline.".into(),
                code: crate::pipeline::ErrorCode::Offline,
            },
            true,
        ));
    }
    if !adapters.voice.available().await {
        return pipeline.record(TurnResult::single(
            pipeline.turn_id(),
            "voice-error",
            Card::Error {
                text: VOICE_UNAVAILABLE.into(),
                code: crate::pipeline::ErrorCode::VoiceUnavailable,
            },
            true,
        ));
    }
    // Pressing the microphone while Pilot speaks interrupts it, as it
    // would a person: the new question matters more than the old answer.
    adapters.speech.stop();
    let heard = adapters
        .voice
        .listen_reporting(&|stage, level| pipeline.progress(stage, level))
        .await;
    let result = match heard {
        // A processor whisper.cpp was not built for (pilot-voice NO_CPU).
        Err(crate::adapters::AdapterError::Failed(m)) if m.starts_with("NoCpu") => pipeline
            .record(TurnResult::single(
                pipeline.turn_id(),
                "voice-cpu",
                Card::Error {
                    text: "Speaking to Pilot needs a newer phone processor than this one has. Typing works as usual.".into(),
                    code: crate::pipeline::ErrorCode::VoiceUnavailable,
                },
                true,
            )),
        // pilot-voice has no model yet and has started fetching one.
        Err(crate::adapters::AdapterError::Failed(m)) if m.starts_with("NoModel") => {
            pipeline.record(TurnResult::single(
                pipeline.turn_id(),
                "voice-model",
                Card::Clarify {
                    text: "Getting speech recognition ready: a one-time download of about 78 MB. Try the microphone again in a minute.".into(),
                    intent: "open_ended".into(),
                },
                true,
            ))
        }
        Err(crate::adapters::AdapterError::Unavailable(_)) => pipeline.record(TurnResult::single(
            pipeline.turn_id(),
            "voice-error",
            Card::Error {
                text: VOICE_UNAVAILABLE.into(),
                code: crate::pipeline::ErrorCode::VoiceUnavailable,
            },
            true,
        )),
        Err(e) => pipeline.record(TurnResult::single(
            pipeline.turn_id(),
            "voice-error",
            Card::Error {
                text: format!("Voice: {e}"),
                code: crate::pipeline::ErrorCode::Internal,
            },
            true,
        )),
        Ok(t) if t.trim().is_empty() => pipeline.record(TurnResult::single(
            pipeline.turn_id(),
            "no-speech",
            Card::Clarify {
                text: "I didn't hear anything.".into(),
                intent: "open_ended".into(),
            },
            true,
        )),
        Ok(t) => pipeline.ask(&t, true).await,
    };
    let say = result.headline();
    if !say.is_empty() && !offline.is_offline() {
        adapters.speech.say(&say);
    }
    result
}
