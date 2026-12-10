//! NFC through neard: the adapter is powered while the NFC setting is on,
//! and polls for tags only while the screen is also on, so its field never
//! runs in a pocket. A tag's first record shows as a notification; a web
//! link on it opens in Pacific when the notification is tapped.
//!
//! While Deckard's Android runs on a phone whose controller it can take
//! (its runtime's `nfc`), Android's NFC stack has the controller, for
//! reader mode and card emulation by Android apps: neard powers it down,
//! and Deckard turns Android's NFC on and off with the setting.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_io::Timer;

use async_channel::{Receiver, Sender};
use futures_lite::{stream, StreamExt};
use zbus::fdo::{DBusProxy, ObjectManagerProxy};
use zbus::message::Type as MessageType;
use zbus::{MatchRule, MessageStream, OwnedObjectPath, OwnedVariant as OwnedValue};

use crate::i18n::fl;
use crate::notifications::NotificationsProxy;
use crate::{io, log};

const NEARD: &str = "org.neard";
const ADAPTER: &str = "org.neard.Adapter";
const TAG: &str = "org.neard.Tag";
const RECORD: &str = "org.neard.Record";
const DECKARD: &str = "org.marathonos.Deckard";
const DECKARD_PATH: &str = "/org/marathonos/Deckard";
const DECKARD_IFACE: &str = "org.marathonos.Deckard1";

static ENABLED: AtomicBool = AtomicBool::new(false);
static SCREEN_ON: AtomicBool = AtomicBool::new(true);
static ADAPTER_PRESENT: AtomicBool = AtomicBool::new(false);
static ANDROID_HAS_IT: AtomicBool = AtomicBool::new(false);
static WAKE: OnceLock<Sender<()>> = OnceLock::new();
/// The wait after the first failed try at what the adapter should be doing;
/// each failure after it doubles the wait, up to `MAX_WAIT`.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const MAX_WAIT: Duration = Duration::from_secs(60);
/// Notifications whose tap opens a link, by id.
static LINKS: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);

/// The phone has an NFC adapter that neard drives.
pub(crate) fn available() -> bool {
    ADAPTER_PRESENT.load(Ordering::Relaxed)
}

/// The NFC setting; the first call starts following neard.
pub(crate) fn enable(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    wake();
}

pub(crate) fn screen(on: bool) {
    SCREEN_ON.store(on, Ordering::Relaxed);
    if WAKE.get().is_some() {
        wake();
    }
}

fn wake() {
    let wake = WAKE.get_or_init(|| {
        let (tx, rx) = async_channel::bounded(4);
        io::each_system_bus(move |bus| run(bus, rx.clone()));
        io::each_session_bus(follow_taps);
        io::each_session_bus(follow_android);
        tx
    });
    wake.try_send(()).ok();
}

enum Event {
    Wake,
    Retry,
    Rescan,
    Added(
        OwnedObjectPath,
        HashMap<String, HashMap<String, OwnedValue>>,
    ),
    Removed(OwnedObjectPath, Vec<String>),
    Changed(HashMap<String, OwnedValue>),
}

/// Tries again after a failure, further apart each time, for as long as
/// the adapter is not doing what it should.
#[derive(Default)]
struct Retry {
    failures: u32,
    due: Option<Instant>,
}

impl Retry {
    fn ready(&self, now: Instant) -> bool {
        self.due.is_none_or(|due| now >= due)
    }

    /// One more failure: the wait before the next try.
    fn failed(&mut self, now: Instant) -> Duration {
        let wait = FIRST_WAIT
            .saturating_mul(1u32 << self.failures.min(16))
            .min(MAX_WAIT);
        self.failures = self.failures.saturating_add(1);
        self.due = Some(now + wait);
        wait
    }
}

#[derive(Default)]
struct Neard {
    adapter: Option<OwnedObjectPath>,
    powered: bool,
    polling: bool,
    tags: HashSet<OwnedObjectPath>,
}

impl Neard {
    /// Follows what neard reports in `event`.
    async fn take(&mut self, event: Event, manager: &ObjectManagerProxy<'_>) {
        match event {
            Event::Wake | Event::Retry => {}
            Event::Rescan => *self = scan(manager).await,
            Event::Added(path, ifaces) => {
                if let Some(props) = ifaces.get(ADAPTER) {
                    self.powered = flag(props, "Powered");
                    self.polling = flag(props, "Polling");
                    self.adapter = Some(path.clone());
                }
                if ifaces.contains_key(TAG) {
                    self.tags.insert(path.clone());
                }
                if let Some(record) = ifaces.get(RECORD) {
                    show(record).await;
                }
            }
            Event::Removed(path, ifaces) => {
                if ifaces.iter().any(|i| i == ADAPTER) {
                    *self = Self::default();
                }
                if ifaces.iter().any(|i| i == TAG) {
                    self.tags.remove(&path);
                }
            }
            Event::Changed(changed) => {
                if changed.contains_key("Powered") {
                    self.powered = flag(&changed, "Powered");
                }
                if changed.contains_key("Polling") {
                    self.polling = flag(&changed, "Polling");
                }
            }
        }
    }
}

async fn run(bus: zbus::Connection, wakes: Receiver<()>) {
    let manager = async {
        ObjectManagerProxy::builder(&bus)
            .destination(NEARD)
            .path("/")
            .build()
            .await
    };
    let manager = match manager.await {
        Ok(m) => m,
        Err(e) => return log::warn("nfc", format_args!("cannot follow neard: {e}")),
    };
    let signals = |interface: &'static str, member: &'static str| {
        let bus = bus.clone();
        async move {
            let rule = neard_signals(interface, member)?;
            MessageStream::for_match_rule(rule, &bus, std::num::NonZeroUsize::new(64)).await
        }
    };
    let owners = async {
        DBusProxy::new(&bus)
            .await?
            .receive_name_owner_changed_with_args(&[(0, NEARD)])
            .await
    };
    let (Ok(added), Ok(removed), Ok(changed), Ok(owners)) = (
        signals("org.freedesktop.DBus.ObjectManager", "InterfacesAdded").await,
        signals("org.freedesktop.DBus.ObjectManager", "InterfacesRemoved").await,
        signals("org.freedesktop.DBus.Properties", "PropertiesChanged").await,
        owners.await,
    ) else {
        return log::warn("nfc", "cannot follow neard's signals");
    };
    let (retry_tx, retries) = async_channel::bounded(1);
    let events = stream::once(Event::Rescan)
        .chain(wakes.map(|()| Event::Wake))
        .or(retries.map(|()| Event::Retry))
        .or(owners.map(|_| Event::Rescan))
        .or(added.filter_map(|m| {
            let (path, ifaces) = m.ok()?.body().deserialize().ok()?;
            Some(Event::Added(path, ifaces))
        }))
        .or(removed.filter_map(|m| {
            let (path, ifaces) = m.ok()?.body().deserialize().ok()?;
            Some(Event::Removed(path, ifaces))
        }))
        .or(changed.filter_map(|m| {
            let (iface, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) =
                m.ok()?.body().deserialize().ok()?;
            (iface == ADAPTER).then_some(Event::Changed(changed))
        }));
    let mut events = std::pin::pin!(events);
    let mut neard = Neard::default();
    let mut retry = Retry::default();
    while let Some(event) = events.next().await {
        // The setting or the screen changed: try at once.
        if matches!(event, Event::Wake) {
            retry = Retry::default();
        }
        neard.take(event, &manager).await;
        let present = neard.adapter.is_some();
        if ADAPTER_PRESENT.swap(present, Ordering::Relaxed) != present {
            crate::power::state_changed();
        }
        // A burst of events during a wait only updates what neard reports.
        if !retry.ready(Instant::now()) {
            continue;
        }
        match apply(&bus, &mut neard).await {
            Ok(()) => retry = Retry::default(),
            Err(e) => {
                let wait = retry.failed(Instant::now());
                if wait < MAX_WAIT || retry.failures == 1 {
                    log::warn("nfc", format_args!("{e}; again in {}s", wait.as_secs()));
                }
                let retry_tx = retry_tx.clone();
                io::spawn(async move {
                    Timer::after(wait).await;
                    retry_tx.try_send(()).ok();
                });
            }
        }
    }
}

/// neard's `member` signals of `interface`, by path: zbus can't match a
/// well-known sender.
fn neard_signals(
    interface: &'static str,
    member: &'static str,
) -> zbus::Result<MatchRule<'static>> {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(NEARD)
        .interface(interface)
        .member(member);
    if interface == "org.freedesktop.DBus.ObjectManager" {
        rule.path("/")
    } else {
        rule.path_namespace("/org/neard")
    }
    .build()
}

async fn scan(manager: &ObjectManagerProxy<'_>) -> Neard {
    let mut neard = Neard::default();
    for (path, ifaces) in manager.get_managed_objects().await.unwrap_or_default() {
        if let Some(props) = ifaces
            .iter()
            .find(|(i, _)| i.as_str() == ADAPTER)
            .map(|(_, p)| p)
        {
            let props: HashMap<String, OwnedValue> = props
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.try_clone().ok()?)))
                .collect();
            neard.powered = flag(&props, "Powered");
            neard.polling = flag(&props, "Polling");
            neard.adapter = Some(path.clone());
        }
        if ifaces.iter().any(|(i, _)| i.as_str() == TAG) {
            neard.tags.insert(path);
        }
    }
    neard
}

fn flag(props: &HashMap<String, OwnedValue>, key: &str) -> bool {
    props
        .get(key)
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

fn text(props: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    props
        .get(key)
        .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
        .filter(|s| !s.is_empty())
}

/// Powered with the setting; polling with the screen on and no tag held.
/// An error means the adapter is not yet as it should be.
async fn apply(bus: &zbus::Connection, neard: &mut Neard) -> Result<(), String> {
    let Some(path) = neard.adapter.clone() else {
        return Ok(());
    };
    let enabled = ENABLED.load(Ordering::Relaxed) && !ANDROID_HAS_IT.load(Ordering::Relaxed);
    let poll = enabled && SCREEN_ON.load(Ordering::Relaxed) && neard.tags.is_empty();
    let adapter = match zbus::Proxy::new(bus, NEARD, path.clone(), ADAPTER).await {
        Ok(a) => a,
        Err(e) => return Err(format!("adapter: {e}")),
    };
    // neard refuses to power down an adapter while it polls.
    if !enabled && neard.polling {
        if let Err(e) = adapter.call_method("StopPollLoop", &()).await {
            let now: bool = adapter.get_property("Polling").await.unwrap_or(true);
            if now {
                return Err(format!("polling false: {e}"));
            }
        }
        neard.polling = false;
    }
    if neard.powered != enabled {
        // neard can answer with an error when the adapter did come up (the
        // kernel complains about the secure element), and with "already
        // enabled" once it is: what it reports is what counts.
        if let Err(e) = adapter.set_property("Powered", enabled).await {
            let now: bool = adapter.get_property("Powered").await.unwrap_or(!enabled);
            if now != enabled {
                return Err(format!("Powered {enabled}: {e}"));
            }
        }
        neard.powered = enabled;
        neard.polling &= enabled;
    }
    // A Polling signal can be older than the shell's last call, so after an
    // error ("Resource busy" while the kernel already polls) neard's
    // property is what counts.
    let method = match (poll, neard.polling) {
        (true, false) => adapter.call_method("StartPollLoop", &("Initiator",)).await,
        (false, true) if neard.powered => adapter.call_method("StopPollLoop", &()).await,
        _ => return Ok(()),
    };
    if let Err(e) = method {
        let now: bool = adapter.get_property("Polling").await.unwrap_or(!poll);
        if now != poll {
            return Err(format!("polling {poll}: {e}"));
        }
    }
    neard.polling = poll;
    Ok(())
}

/// A record as a notification: a link, else its text.
async fn show(record: &HashMap<String, OwnedValue>) {
    let uri = text(record, "URI");
    let body = uri
        .clone()
        .or_else(|| text(record, "Representation"))
        .or_else(|| text(record, "MIMEType"))
        .unwrap_or_else(|| fl!("nfc-tag-empty"));
    let link = uri.filter(|u| u.starts_with("https://") || u.starts_with("http://"));
    let open = fl!("nfc-open");
    let actions: Vec<&str> = match link {
        Some(_) => vec!["default", open.as_str()],
        None => Vec::new(),
    };
    let notices = async { NotificationsProxy::new(&io::session_bus().await?).await };
    let sent = match notices.await {
        Ok(n) => {
            n.notify(
                &fl!("nfc-app"),
                0,
                "contactless-payment",
                &fl!("nfc-tag-title"),
                &body,
                &actions,
                HashMap::new(),
                0,
            )
            .await
        }
        Err(e) => Err(e),
    };
    match (sent, link) {
        (Ok(id), Some(link)) => {
            if let Ok(mut links) = LINKS.lock() {
                links.get_or_insert_with(HashMap::new).insert(id, link);
            }
        }
        (Ok(_), None) => {}
        (Err(e), _) => log::warn("nfc", format_args!("tag notice: {e}")),
    }
}

/// Whether a Deckard runtime dictionary says Android runs, or is starting,
/// and can take the controller: its NFC stack opens the controller while it
/// boots, which fails while neard has it powered.
fn android_has_it(runtime: &HashMap<String, OwnedValue>) -> bool {
    matches!(
        text(runtime, "state").as_deref(),
        Some("starting" | "running")
    ) && flag(runtime, "nfc")
}

fn set_android(has_it: bool) {
    if ANDROID_HAS_IT.swap(has_it, Ordering::Relaxed) != has_it {
        wake();
    }
}

/// Follows Deckard's runtime: Android takes the controller while it runs.
async fn follow_android(session: zbus::Connection) {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .path(DECKARD_PATH)
        .and_then(|b| b.interface(DECKARD_IFACE))
        .and_then(|b| b.member("RuntimeChanged"))
        .map(|b| b.build());
    let changes = match rule {
        Ok(rule) => {
            MessageStream::for_match_rule(rule, &session, std::num::NonZeroUsize::new(8)).await
        }
        Err(e) => Err(e),
    };
    let owners = async {
        DBusProxy::new(&session)
            .await?
            .receive_name_owner_changed_with_args(&[(0, DECKARD)])
            .await
    };
    let (Ok(changes), Ok(owners)) = (changes, owners.await) else {
        return log::warn("nfc", "cannot follow Deckard");
    };
    let read = || async {
        let reply = session
            .call_method(
                Some(DECKARD),
                DECKARD_PATH,
                Some(DECKARD_IFACE),
                "GetRuntime",
                &(),
            )
            .await;
        reply
            .ok()
            .and_then(|r| r.body().deserialize::<HashMap<String, OwnedValue>>().ok())
            .is_some_and(|runtime| android_has_it(&runtime))
    };
    set_android(read().await);
    let events = changes
        .filter_map(|m| {
            let runtime: HashMap<String, OwnedValue> = m.ok()?.body().deserialize().ok()?;
            Some(Some(android_has_it(&runtime)))
        })
        .or(owners.map(|_| None));
    let mut events = std::pin::pin!(events);
    while let Some(event) = events.next().await {
        let has_it = match event {
            Some(has_it) => has_it,
            // Deckard came or went: ask it, or nobody has Android.
            None => read().await,
        };
        set_android(has_it);
    }
}

async fn follow_taps(session: zbus::Connection) {
    let actions = async {
        NotificationsProxy::new(&session)
            .await?
            .receive_action_invoked()
            .await
    };
    let mut actions = match actions.await {
        Ok(actions) => actions,
        Err(e) => return log::warn("nfc", format_args!("no notification actions: {e}")),
    };
    while let Some(signal) = actions.next().await {
        let Ok(args) = signal.args() else { continue };
        let link = LINKS
            .lock()
            .ok()
            .and_then(|mut l| l.as_mut()?.remove(&args.id));
        let Some(link) = link else { continue };
        let opened = session
            .call_method(
                Some("org.shipwright.pacific.ui"),
                "/ui",
                Some("org.shipwright.pacific.ui"),
                "openUrl",
                &(vec![link.as_str()],),
            )
            .await;
        if let Err(e) = opened {
            log::warn("nfc", format_args!("cannot open {link}: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_back_off_and_never_stop() {
        let mut retry = Retry::default();
        let now = Instant::now();
        assert!(retry.ready(now));
        let waits: Vec<u64> = (0..10).map(|_| retry.failed(now).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60, 60]);
        assert!(!retry.ready(now + Duration::from_secs(59)));
        assert!(retry.ready(now + MAX_WAIT));
    }

    #[test]
    fn android_has_the_controller_while_it_starts_or_runs_on_an_nci_phone() {
        let runtime = |state: &str, nfc: bool| {
            HashMap::from([
                (
                    "state".to_owned(),
                    OwnedValue::from(zbus::Str::from(state.to_owned())),
                ),
                ("nfc".to_owned(), OwnedValue::from(nfc)),
            ])
        };
        assert!(android_has_it(&runtime("running", true)));
        assert!(!android_has_it(&runtime("running", false)));
        assert!(android_has_it(&runtime("starting", true)));
        assert!(!android_has_it(&runtime("stopping", true)));
        assert!(!android_has_it(&runtime("stopped", true)));
        assert!(!android_has_it(&HashMap::new()));
    }

    #[test]
    fn events_inside_a_wait_do_not_retry() {
        let mut retry = Retry::default();
        let now = Instant::now();
        retry.failed(now);
        assert!(!retry.ready(now + Duration::from_millis(3)));
        assert!(retry.ready(now + FIRST_WAIT));
    }
}
