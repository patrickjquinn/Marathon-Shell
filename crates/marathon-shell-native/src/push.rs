//! The `UnifiedPush` distributor (spec v2, unifiedpush.org/developers/spec/dbus)
//! on the session bus, with ntfy as its push server: a registration is an ntfy
//! topic, its endpoint `https://<server>/<topic>?up=1`, and one WebSocket for
//! every topic hands their messages to the apps' `org.unifiedpush.Connector2`.
//! The server is ntfy.sh unless `MARATHON_NTFY_SERVER` names another.

use crate::i18n::fl;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use async_io::Timer;
use async_tungstenite::tungstenite::Message;
use base64::Engine as _;
use futures_lite::{future, StreamExt};
use serde::{Deserialize, Serialize};
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::Connection;
use zbus::{OwnedVariant as OwnedValue, Variant as Value};

use crate::network::NmProxy;
use crate::notifications::NotificationsProxy;
use crate::{io, log, stored};

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "marathon::push"]
    extern "Rust" {
        /// Takes the distributor's name, unless another distributor has it.
        fn serve();
        /// Each message also posts "New push notification" for its app.
        fn set_fallback_notifications(on: bool);
    }
}

const NAME: &str = "org.unifiedpush.Distributor.marathon";
const PATH: &str = "/org/unifiedpush/Distributor";
const BACKOFF_MAX: Duration = Duration::from_mins(1);
const SILENCE: Duration = Duration::from_mins(2);
const RESUME: &str = "unifiedpush-resume.json";

static FALLBACK: AtomicBool = AtomicBool::new(false);

fn set_fallback_notifications(on: bool) {
    FALLBACK.store(on, Ordering::Relaxed);
}

fn serve() {
    io::each_session_bus(|conn| async move {
        if let Err(e) = start(conn).await {
            log::warn("push", format_args!("no distributor: {e}"));
        }
    });
}

async fn start(conn: Connection) -> zbus::Result<()> {
    let registrations = load();
    let (changed, topic_changes) = async_channel::bounded(1);
    // Endpoints from before topics were UnifiedPush topics take binary
    // payloads as attachments; those apps get a new one.
    let pending = registrations
        .iter()
        .filter(|(_, r)| !is_up_topic(topic_of(&r.endpoint)))
        .map(|(token, _)| (token.clone(), mint_topic()))
        .collect();
    let distributor = Distributor {
        registrations,
        pending,
        changed,
    };
    conn.object_server().at(PATH, distributor).await?;
    let reply = conn
        .request_name_with_flags(NAME, RequestNameFlags::DO_NOT_QUEUE)
        .await?;
    if !matches!(
        reply,
        RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
    ) {
        log::warn(
            "push",
            format_args!("another distributor has {NAME}; yielding"),
        );
        conn.object_server().remove::<Distributor, _>(PATH).await?;
        return Ok(());
    }
    // The socket resumes without waiting for apps to register again.
    io::spawn(socket(conn, topic_changes));
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Registration {
    /// The app's well-known name.
    service: String,
    description: String,
    /// The last endpoint the app was given; "" until the topic is subscribed.
    endpoint: String,
}

struct Distributor {
    registrations: HashMap<String, Registration>,
    /// Topics minted for tokens whose endpoint goes out once the socket
    /// carries them.
    pending: HashMap<String, String>,
    /// Tells the socket the topics may have changed.
    changed: Sender<()>,
}

type Reply = HashMap<&'static str, Value<'static>>;

#[zbus::interface(name = "org.unifiedpush.Distributor2")]
impl Distributor {
    /// `service`, `token`, optional `description` and `vapid`; answers
    /// `success`: "OK" or why not, and `reason`.
    fn register(
        &mut self,
        mut args: HashMap<String, OwnedValue>,
        #[zbus(connection)] conn: &Connection,
    ) -> Reply {
        let (service, token, description) = (
            take(&mut args, "service"),
            take(&mut args, "token"),
            take(&mut args, "description"),
        );
        if service.is_empty() || token.is_empty() {
            return Reply::from([
                ("success", "INVALID_ARGUMENTS".into()),
                ("reason", "service and token are required".into()),
            ]);
        }
        let mut registrations = self.registrations.clone();
        let registration = registrations.entry(token.clone()).or_default();
        registration.service = service;
        registration.description = description;
        let registration = registration.clone();
        if let Err(error) = save(&registrations) {
            log::warn("push", format_args!("saving registration: {error}"));
            return Reply::from([
                ("success", "INTERNAL_ERROR".into()),
                ("reason", error.to_string().into()),
            ]);
        }
        self.registrations = registrations;
        if registration.endpoint.is_empty() && !self.pending.contains_key(&token) {
            self.pending.insert(token.clone(), mint_topic());
        }
        self.changed.try_send(()).ok();
        if !registration.endpoint.is_empty() && !self.pending.contains_key(&token) {
            connector(
                conn,
                &registration.service,
                "NewEndpoint",
                [
                    ("token", token.into()),
                    ("endpoint", registration.endpoint.into()),
                ],
            );
        }
        Reply::from([("success", "OK".into())])
    }

    fn unregister(
        &mut self,
        mut args: HashMap<String, OwnedValue>,
        #[zbus(connection)] conn: &Connection,
    ) -> Reply {
        let token = take(&mut args, "token");
        let mut registrations = self.registrations.clone();
        if let Some(registration) = registrations.remove(&token) {
            if let Err(error) = save(&registrations) {
                log::warn("push", format_args!("removing registration: {error}"));
                return Reply::from([
                    ("success", "INTERNAL_ERROR".into()),
                    ("reason", error.to_string().into()),
                ]);
            }
            self.registrations = registrations;
            self.pending.remove(&token);
            self.changed.try_send(()).ok();
            connector(
                conn,
                &registration.service,
                "Unregistered",
                [("token", token.into())],
            );
        }
        Reply::new()
    }
}

impl Distributor {
    /// Each topic the socket carries, and its token.
    fn topics(&self) -> BTreeMap<String, String> {
        self.registrations
            .iter()
            .map(|(token, r)| {
                let topic = self
                    .pending
                    .get(token)
                    .map_or_else(|| topic_of(&r.endpoint), String::as_str);
                (topic.to_owned(), token.clone())
            })
            .filter(|(topic, _)| !topic.is_empty())
            .collect()
    }
}

fn take(args: &mut HashMap<String, OwnedValue>, key: &str) -> String {
    args.remove(key)
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_default()
}

/// Calls the app's connector without waiting for it.
fn connector<const N: usize>(
    conn: &Connection,
    service: &str,
    method: &'static str,
    args: [(&'static str, Value<'static>); N],
) {
    let (conn, service) = (conn.clone(), service.to_owned());
    io::spawn(async move {
        let args: HashMap<_, _> = args.into_iter().collect();
        let called = conn
            .call_method(
                Some(service.as_str()),
                "/org/unifiedpush/Connector",
                Some("org.unifiedpush.Connector2"),
                method,
                &(args,),
            )
            .await;
        if let Err(e) = called {
            log::warn("push", format_args!("{service} {method}: {e}"));
        }
    });
}

fn server() -> String {
    std::env::var("MARATHON_NTFY_SERVER")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://ntfy.sh".to_owned())
}

/// Whether the server takes TLS, and its host and port.
fn host(server: &str) -> (bool, &str) {
    let (tls, rest) = match server.strip_prefix("http://") {
        Some(rest) => (false, rest),
        None => (true, server.strip_prefix("https://").unwrap_or(server)),
    };
    (tls, rest.split('/').next().unwrap_or_default())
}

/// `up=1` makes ntfy pass a binary payload, such as an encrypted Web Push
/// message, in base64 rather than as an attachment.
fn endpoint_for(server: &str, topic: &str) -> String {
    format!("https://{}/{topic}?up=1", host(server).1)
}

fn topic_of(endpoint: &str) -> &str {
    endpoint
        .split_once("://")
        .map_or(endpoint, |(_, rest)| rest)
        .split_once('/')
        .map_or("", |(_, path)| path)
        .split('?')
        .next()
        .unwrap_or_default()
}

/// ntfy takes `up=1` publishes only on topics shaped like this, `up` and 12
/// letters or digits.
fn is_up_topic(topic: &str) -> bool {
    topic.len() == 14 && topic.starts_with("up") && topic.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    if let Err(e) = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)) {
        log::warn("push", format_args!("/dev/urandom: {e}"));
    }
    bytes
}

/// `up` and 12 letters and digits, about 71 bits: ntfy's topics are global,
/// and the topic is all it takes to read one.
fn mint_topic() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let letters: String = random::<12>()
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
        .collect();
    format!("up{letters}")
}

fn message_id() -> String {
    let hex = format!("{:032x}", u128::from_be_bytes(random()));
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

enum Wake {
    Frame(Option<Result<Message, async_tungstenite::tungstenite::Error>>),
    Changed,
    Network,
    Silent,
    Closed,
}

/// Why a socket ended.
enum End {
    Changed,
    Network,
    Lost(String),
    Closed,
}

/// One socket for every topic, reopened when the topics or the network
/// change, else with a backoff from 1 s to a minute, and resumed after the
/// last message it delivered.
async fn socket(conn: Connection, changes: Receiver<()>) {
    let server = server();
    let (tls, host) = host(&server);
    let (network_tx, networks) = async_channel::bounded(1);
    io::spawn(watch_network(network_tx));
    let mut resume: Resume = stored::load(RESUME).unwrap_or_default();
    let mut retry = Duration::from_secs(1);
    loop {
        let topics = current_topics(&conn).await;
        let end = if topics.is_empty() {
            idle(&conn, &changes, &networks).await
        } else {
            let names: Vec<&str> = topics.keys().map(String::as_str).collect();
            let mut url = format!(
                "{}://{host}/{}/ws?up=1",
                if tls { "wss" } else { "ws" },
                names.join(",")
            );
            if resume.time > 0 {
                write!(url, "&since={}", resume.time).ok();
            }
            let end = session(
                &conn,
                &url,
                &topics,
                &changes,
                &networks,
                &mut resume,
                &mut retry,
            )
            .await;
            if let End::Lost(e) = &end {
                log::warn("push", format_args!("{server}: {e}"));
            }
            end
        };
        match end {
            End::Closed => return,
            End::Changed | End::Network => continue,
            End::Lost(_) => {}
        }
        match wait(&conn, &changes, &networks, Timer::after(retry)).await {
            Some(End::Closed) => return,
            Some(_) => retry = Duration::from_secs(1),
            None => retry = (retry * 2).min(BACKOFF_MAX),
        }
    }
}

async fn current_topics(conn: &Connection) -> BTreeMap<String, String> {
    match conn.object_server().interface::<_, Distributor>(PATH).await {
        Ok(iface) => iface.get().await.topics(),
        Err(_) => BTreeMap::new(),
    }
}

async fn idle(conn: &Connection, changes: &Receiver<()>, networks: &Receiver<()>) -> End {
    wait(conn, changes, networks, future::pending::<()>())
        .await
        .unwrap_or(End::Closed)
}

/// What came first: a change, the bus closing, or `until`, which is `None`.
async fn wait(
    conn: &Connection,
    changes: &Receiver<()>,
    networks: &Receiver<()>,
    until: impl std::future::Future,
) -> Option<End> {
    future::or(
        async {
            Some(match changes.recv().await {
                Ok(()) => End::Changed,
                Err(_) => End::Closed,
            })
        },
        future::or(
            async {
                networks.recv().await.ok();
                Some(End::Network)
            },
            future::or(
                async {
                    conn.closed().await;
                    Some(End::Closed)
                },
                async {
                    until.await;
                    None
                },
            ),
        ),
    )
    .await
}

async fn session(
    conn: &Connection,
    url: &str,
    topics: &BTreeMap<String, String>,
    changes: &Receiver<()>,
    networks: &Receiver<()>,
    resume: &mut Resume,
    retry: &mut Duration,
) -> End {
    let connected = future::or(
        async { Ok(async_tungstenite::smol::connect_async(url).await) },
        async { Err(wait(conn, changes, networks, Timer::after(SILENCE)).await) },
    );
    let mut socket = match connected.await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(e)) => return End::Lost(e.to_string()),
        Err(end) => return end.unwrap_or_else(|| End::Lost("connect timed out".into())),
    };
    *retry = Duration::from_secs(1);
    deliver_pending(conn, topics).await;
    loop {
        // ntfy sends a keepalive every 45 s; a socket silent for longer
        // lost its connection without a close.
        let wake = future::or(async { Wake::Frame(socket.next().await) }, async {
            match wait(conn, changes, networks, Timer::after(SILENCE)).await {
                Some(End::Changed) => Wake::Changed,
                Some(End::Network) => Wake::Network,
                Some(_) => Wake::Closed,
                None => Wake::Silent,
            }
        });
        match wake.await {
            Wake::Frame(None) => return End::Lost("closed by the server".into()),
            Wake::Frame(Some(Err(e))) => return End::Lost(e.to_string()),
            Wake::Frame(Some(Ok(Message::Text(json)))) => {
                deliver_message(conn, topics, json.as_str(), resume).await;
            }
            Wake::Frame(Some(Ok(_))) => {}
            // Apps register again each start, mostly with the same topic.
            Wake::Changed => {
                if current_topics(conn).await != *topics {
                    return End::Changed;
                }
            }
            Wake::Network => return End::Network,
            Wake::Silent => return End::Lost("silent for 2 minutes".into()),
            Wake::Closed => return End::Closed,
        }
    }
}

/// Signals each change of `NetworkManager`'s primary connection: a socket
/// opened on the one before may route nowhere.
async fn watch_network(network: Sender<()>) {
    let Ok(bus) = io::system_bus().await else {
        return;
    };
    let Ok(nm) = NmProxy::new(&bus).await else {
        return;
    };
    let mut changes = nm.receive_primary_connection_changed().await;
    let mut primary = None;
    while let Some(change) = changes.next().await {
        let Ok(path) = change.get().await else {
            continue;
        };
        if primary.replace(path.clone()).is_some_and(|was| was != path) {
            network.try_send(()).ok();
        }
    }
}

/// Hands out the endpoints of the topics the socket now carries.
async fn deliver_pending(conn: &Connection, topics: &BTreeMap<String, String>) {
    let pending: Vec<(String, String)> =
        match conn.object_server().interface::<_, Distributor>(PATH).await {
            Ok(iface) => iface
                .get()
                .await
                .pending
                .iter()
                .filter(|(_, topic)| topics.contains_key(*topic))
                .map(|(token, topic)| (token.clone(), topic.clone()))
                .collect(),
            Err(_) => return,
        };
    let server = server();
    for (token, topic) in pending {
        deliver_endpoint(conn, &token, &topic, endpoint_for(&server, &topic)).await;
    }
}

async fn deliver_endpoint(conn: &Connection, token: &str, topic: &str, endpoint: String) {
    let Ok(iface) = conn.object_server().interface::<_, Distributor>(PATH).await else {
        return;
    };
    let mut distributor = iface.get_mut().await;
    if distributor.pending.get(token).is_none_or(|t| t != topic) {
        return;
    }
    let mut registrations = distributor.registrations.clone();
    let Some(registration) = registrations.get_mut(token) else {
        return;
    };
    registration.endpoint.clone_from(&endpoint);
    let service = registration.service.clone();
    if let Err(error) = save(&registrations) {
        return log::warn("push", format_args!("saving endpoint: {error}"));
    }
    distributor.registrations = registrations;
    distributor.pending.remove(token);
    connector(
        conn,
        &service,
        "NewEndpoint",
        [
            ("token", token.to_owned().into()),
            ("endpoint", endpoint.into()),
        ],
    );
}

/// Where the next socket resumes: ntfy's time of the last event it sent,
/// and the messages already delivered from that second. ntfy reads a
/// `since` message id per topic, so on a socket of several topics it would
/// send the others' whole backlog again.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Resume {
    time: u64,
    seen: Vec<String>,
}

impl Resume {
    /// Notes an event; false for a message already delivered.
    fn note(&mut self, time: u64, message: Option<&str>) -> bool {
        if time > self.time {
            self.time = time;
            self.seen.clear();
        }
        let Some(id) = message else {
            return true;
        };
        if self.seen.iter().any(|seen| seen == id) {
            return false;
        }
        if time == self.time {
            self.seen.push(id.to_owned());
        }
        true
    }
}

/// ntfy's "message" events. A keepalive moves the resume point on; "open"
/// does only on a first socket, as the backlog it asked for comes after it.
async fn deliver_message(
    conn: &Connection,
    topics: &BTreeMap<String, String>,
    json: &str,
    resume: &mut Resume,
) {
    let Ok(event) = serde_json::from_str::<serde_json::Value>(json) else {
        return;
    };
    let time = event["time"].as_u64().unwrap_or_default();
    match event["event"].as_str() {
        Some("message") => {}
        Some("keepalive") => {
            resume.note(time, None);
            return;
        }
        Some("open") if resume.time == 0 => {
            resume.note(time, None);
            return;
        }
        _ => return,
    }
    if !resume.note(time, Some(event["id"].as_str().unwrap_or_default())) {
        return;
    }
    if let Err(e) = stored::save(RESUME, &*resume) {
        log::warn("push", format_args!("saving where pushes resume: {e}"));
    }
    let Some(token) = event["topic"].as_str().and_then(|t| topics.get(t)) else {
        return;
    };
    let Some(payload) = payload(&event) else {
        return log::warn("push", "a message with a payload that is not base64");
    };
    let Ok(iface) = conn.object_server().interface::<_, Distributor>(PATH).await else {
        return;
    };
    let Some(registration) = iface.get().await.registrations.get(token).cloned() else {
        return;
    };
    connector(
        conn,
        &registration.service,
        "Message",
        [
            ("token", token.to_owned().into()),
            ("message", payload.into()),
            ("id", message_id().into()),
        ],
    );
    if FALLBACK.load(Ordering::Relaxed) {
        // Payloads are opaque, often end-to-end encrypted: the app has the keys.
        let title = if registration.description.is_empty() {
            &registration.service
        } else {
            &registration.description
        };
        let hints = HashMap::from([("category", Value::from("push"))]);
        let posted = async {
            NotificationsProxy::new(conn)
                .await?
                .notify(
                    &registration.service,
                    0,
                    "",
                    title,
                    &fl!("push-new"),
                    &[],
                    hints,
                    -1,
                )
                .await
        };
        if let Err(e) = posted.await {
            log::warn("push", format_args!("fallback notification: {e}"));
        }
    }
}

fn payload(event: &serde_json::Value) -> Option<Vec<u8>> {
    let message = event["message"].as_str().unwrap_or_default();
    if event["encoding"] == "base64" {
        base64::engine::general_purpose::STANDARD
            .decode(message)
            .ok()
    } else {
        Some(message.as_bytes().to_vec())
    }
}

fn load() -> HashMap<String, Registration> {
    stored::load("unifiedpush.json").unwrap_or_else(|| {
        from_qsettings(
            &marathon_rt::dirs::config().join("Marathon OS/Marathon Shell/unifiedpush.ini"),
        )
    })
}

fn save(registrations: &HashMap<String, Registration>) -> Result<(), stored::SaveError> {
    stored::save("unifiedpush.json", registrations)
}

/// The registrations the C++ shell kept, a `QSettings` array.
fn from_qsettings(path: &Path) -> HashMap<String, Registration> {
    let mut rows: HashMap<String, (String, Registration)> = HashMap::new();
    for (key, value) in stored::qsettings(path, "unifiedpush") {
        let mut parts = key.split('\\');
        let (Some("registrations"), Some(row), Some(field)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (token, registration) = rows.entry(row.to_owned()).or_default();
        match field {
            "token" => *token = value,
            "service" => registration.service = value,
            "description" => registration.description = value,
            "endpoint" => registration.endpoint = value,
            _ => {}
        }
    }
    rows.into_values()
        .filter(|(token, _)| !token.is_empty())
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn endpoints_and_topics_round_trip() {
        assert_eq!(
            endpoint_for("https://ntfy.sh", "upabc"),
            "https://ntfy.sh/upabc?up=1"
        );
        assert_eq!(
            endpoint_for("http://push.local:8080/", "upabc"),
            "https://push.local:8080/upabc?up=1"
        );
        assert_eq!(host("http://push.local:8080"), (false, "push.local:8080"));
        assert_eq!(topic_of("https://ntfy.sh/upabc?up=1"), "upabc");
        assert_eq!(topic_of("https://ntfy.sh/abc"), "abc");
        assert_eq!(topic_of("https://ntfy.sh"), "");
        let topic = mint_topic();
        assert!(is_up_topic(&topic), "{topic}");
        assert!(!is_up_topic("abcdefghijklmnop"));
        assert_ne!(topic, mint_topic());
    }

    #[test]
    fn binary_payloads_come_in_base64() {
        let event = |json| serde_json::from_str::<serde_json::Value>(json).unwrap();
        assert_eq!(
            payload(&event(r#"{"message":"AAH/","encoding":"base64"}"#)),
            Some(vec![0, 1, 255])
        );
        assert_eq!(payload(&event(r#"{"message":"hi"}"#)), Some(b"hi".to_vec()));
        assert_eq!(
            payload(&event(r#"{"message":"!","encoding":"base64"}"#)),
            None
        );
    }

    #[test]
    fn a_resumed_socket_delivers_each_message_once() {
        let mut resume = Resume::default();
        assert!(resume.note(100, None));
        assert!(resume.note(100, Some("a")));
        assert!(resume.note(101, Some("b")));
        assert!(resume.note(101, Some("c")));
        // since=101 sends b and c again.
        assert!(!resume.note(101, Some("b")));
        assert!(!resume.note(101, Some("c")));
        assert!(resume.note(101, Some("d")));
        assert!(resume.note(130, None));
        assert_eq!(
            resume,
            Resume {
                time: 130,
                seen: Vec::new()
            }
        );
    }

    #[test]
    fn the_socket_carries_every_topic_once_known() {
        let registration = |endpoint: &str| Registration {
            service: "org.example.App".into(),
            description: String::new(),
            endpoint: endpoint.into(),
        };
        let distributor = Distributor {
            registrations: HashMap::from([
                (
                    "a".into(),
                    registration("https://ntfy.sh/upaaaaaaaaaaaa?up=1"),
                ),
                ("b".into(), registration("")),
                ("c".into(), registration("https://ntfy.sh/oldtopic")),
                ("d".into(), registration("")),
            ]),
            pending: HashMap::from([
                ("b".into(), "upbbbbbbbbbbbb".into()),
                ("c".into(), "upcccccccccccc".into()),
            ]),
            changed: async_channel::bounded(1).0,
        };
        assert_eq!(
            distributor.topics(),
            BTreeMap::from([
                ("upaaaaaaaaaaaa".into(), "a".into()),
                ("upbbbbbbbbbbbb".into(), "b".into()),
                ("upcccccccccccc".into(), "c".into()),
            ])
        );
    }

    #[test]
    fn the_qt_settings_carry_over() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("unifiedpush.ini");
        std::fs::write(&ini, "[unifiedpush]\nregistrations\\1\\description=Chat\nregistrations\\1\\endpoint=https://ntfy.sh/abc\nregistrations\\1\\service=org.example.Chat\nregistrations\\1\\token=t1\nregistrations\\2\\service=org.example.Bare\nregistrations\\size=2\n").unwrap();
        let registrations = from_qsettings(&ini);
        assert_eq!(registrations.len(), 1);
        assert_eq!(
            registrations["t1"],
            Registration {
                service: "org.example.Chat".into(),
                description: "Chat".into(),
                endpoint: "https://ntfy.sh/abc".into()
            }
        );
    }
}
