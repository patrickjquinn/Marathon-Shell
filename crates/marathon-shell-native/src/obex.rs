//! Files over Bluetooth (OBEX Object Push), through the session's obexd. The
//! share sheet's Bluetooth target sends them; an `Agent1` asks the person
//! before each incoming file and saves the ones they accept by type. Both
//! show as notifications from "Bluetooth", with progress, Cancel and the
//! result.

use std::collections::HashMap;
use std::fs::File;
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use async_channel::{Receiver, Sender};
use cxx_qt_lib::QString;
use futures_lite::{stream, StreamExt as _};
use zbus::message::{Header, Type as MessageType};
use zbus::proxy::MethodFlags;
use zbus::{fdo, MatchRule, MessageStream};
use zbus::{OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value};

use crate::i18n::fl;
use crate::notifications::NotificationsProxy;
use crate::{io, log};

const OBEX: &str = "org.bluez.obex";
const TRANSFER: &str = "org.bluez.obex.Transfer1";
const AGENT: &str = "/org/marathonos/Shell/ObexAgent";
const ICON: &str = "bluetooth";
/// obexd takes no answer within 60 s as a yes, into its root folder.
const ANSWER_WITHIN: std::time::Duration = std::time::Duration::from_secs(50);
/// Received rows that still open their file when tapped.
const KEEP_OPENABLE: usize = 32;

type Props = HashMap<String, OwnedValue>;

/// What a tap on one of the notifications does.
enum Tap {
    /// Hands the action to the transfer that posted it.
    Job(Sender<String>),
    Open(PathBuf),
}

static TAPS: Mutex<Vec<(u32, Tap)>> = Mutex::new(Vec::new());
/// The incoming push waiting for an answer: obexd's `Cancel` ends it.
static ASKING: Mutex<Option<Sender<String>>> = Mutex::new(None);
static SENDS: AtomicU32 = AtomicU32::new(0);

fn taps() -> std::sync::MutexGuard<'static, Vec<(u32, Tap)>> {
    TAPS.lock().unwrap_or_else(|_| std::process::abort())
}

/// One transfer's row in the Hub, replaced as it goes on.
struct Notice {
    id: u32,
    actions: Receiver<String>,
    tx: Sender<String>,
}

impl Notice {
    fn new() -> Self {
        let (tx, actions) = async_channel::unbounded();
        Self { id: 0, actions, tx }
    }

    async fn show(&mut self, summary: &str, body: &str, actions: &[&str], percent: Option<u32>) {
        let mut hints = HashMap::new();
        if let Some(p) = percent {
            hints.insert("value", Value::from(p.min(100)));
        }
        let sent = async {
            NotificationsProxy::new(&io::session_bus().await?)
                .await?
                .notify(
                    &fl!("bluetooth-app"),
                    self.id,
                    ICON,
                    summary,
                    body,
                    actions,
                    hints,
                    -1,
                )
                .await
        };
        match sent.await {
            Ok(id) if id != self.id => {
                let mut taps = taps();
                taps.retain(|(t, _)| *t != self.id);
                taps.push((id, Tap::Job(self.tx.clone())));
                self.id = id;
            }
            Ok(_) => {}
            Err(e) => log::warn("obex", format_args!("notifying: {e}")),
        }
    }

    /// The last row: it stays, and a tap on it opens `opens`.
    async fn finish(mut self, summary: &str, body: &str, opens: Option<PathBuf>) {
        let open = fl!("bluetooth-open");
        let actions: &[&str] = if opens.is_some() {
            &["default", &open]
        } else {
            &[]
        };
        self.show(summary, body, actions, None).await;
        let mut taps = taps();
        taps.retain(|(t, _)| *t != self.id);
        if let Some(path) = opens {
            taps.push((self.id, Tap::Open(path)));
            let opens = taps
                .iter()
                .filter(|(_, t)| matches!(t, Tap::Open(_)))
                .count();
            if opens > KEEP_OPENABLE {
                if let Some(i) = taps.iter().position(|(_, t)| matches!(t, Tap::Open(_))) {
                    taps.remove(i);
                }
            }
        }
        self.id = 0;
    }

    async fn close(&mut self) {
        let closed = async {
            NotificationsProxy::new(&io::session_bus().await?)
                .await?
                .close_notification(self.id)
                .await
        };
        if let Err(e) = closed.await {
            log::warn("obex", format_args!("closing a notification: {e}"));
        }
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        if self.id != 0 {
            taps().retain(|(t, _)| *t != self.id);
        }
    }
}

/// The device's name and whether it is paired, by its address.
async fn device(address: &str) -> (String, bool) {
    let found = async {
        let bus = io::system_bus().await?;
        let objects = fdo::ObjectManagerProxy::builder(&bus)
            .destination("org.bluez")
            .path("/")
            .build()
            .await?
            .get_managed_objects()
            .await?;
        zbus::Result::Ok(objects.into_values().find_map(|interfaces| {
            let (_, props) = interfaces
                .into_iter()
                .find(|(i, _)| i.as_str() == "org.bluez.Device1")?;
            (text(&props, "Address").eq_ignore_ascii_case(address)).then(|| {
                let alias = text(&props, "Alias");
                let paired = props
                    .get("Paired")
                    .and_then(|v| bool::try_from(&**v).ok())
                    .unwrap_or(false);
                (alias, paired)
            })
        }))
    };
    match found.await {
        Ok(Some((name, paired))) if !name.is_empty() => (name, paired),
        Ok(Some((_, paired))) => (address.to_owned(), paired),
        _ => (address.to_owned(), false),
    }
}

fn text(props: &Props, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| <&str>::try_from(&**v).ok())
        .unwrap_or_default()
        .to_owned()
}

fn number(props: &Props, key: &str) -> u64 {
    props
        .get(key)
        .and_then(|v| u64::try_from(&**v).ok())
        .unwrap_or(0)
}

/// obexd's `member` signals of `interface`, by path: zbus can't match a
/// well-known sender.
async fn from_obexd(
    bus: &zbus::Connection,
    interface: &'static str,
    member: &'static str,
) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(OBEX)
        .interface(interface)
        .member(member);
    let rule = if interface == "org.freedesktop.DBus.ObjectManager" {
        rule.path("/")
    } else {
        rule.path_namespace("/org/bluez/obex")
    }
    .build()?;
    MessageStream::for_match_rule(rule, bus, std::num::NonZeroUsize::new(64)).await
}

/// A transfer's changed properties, or `None` when it went away.
type Change = (String, Option<Props>);

/// What happened to a transfer, as its changes and the person's actions
/// tell it.
enum Step {
    Progress(u64),
    Done,
    Failed,
    Cancel,
    Gone,
}

/// The next step of the transfer at `path`.
async fn step(signals: &mut stream::Boxed<Change>, actions: &Receiver<String>, path: &str) -> Step {
    let signal = async {
        while let Some((at, changed)) = signals.next().await {
            if at != path {
                continue;
            }
            let Some(changed) = changed else {
                return Step::Gone;
            };
            match changed
                .get("Status")
                .and_then(|v| <&str>::try_from(&**v).ok())
            {
                Some("complete") => return Step::Done,
                Some("error") => return Step::Failed,
                _ => {}
            }
            if changed.contains_key("Transferred") {
                return Step::Progress(number(&changed, "Transferred"));
            }
        }
        Step::Gone
    };
    let action = async {
        loop {
            match actions.recv().await {
                Ok(a) if a == "cancel" => return Step::Cancel,
                Ok(_) => {}
                Err(_) => return futures_lite::future::pending().await,
            }
        }
    };
    futures_lite::future::or(signal, action).await
}

/// obexd's transfers as they change and go (one that fails before it
/// starts only goes), ending when obexd does.
async fn transfer_signals(bus: &zbus::Connection) -> zbus::Result<stream::Boxed<Change>> {
    let changed = from_obexd(bus, "org.freedesktop.DBus.Properties", "PropertiesChanged")
        .await?
        .filter_map(|m| {
            let m = m.ok()?;
            let path = m.header().path()?.to_string();
            let (interface, changed, _): (String, Props, Vec<String>) =
                m.body().deserialize().ok()?;
            (interface == TRANSFER).then_some((path, Some(changed)))
        });
    let removed = from_obexd(
        bus,
        "org.freedesktop.DBus.ObjectManager",
        "InterfacesRemoved",
    )
    .await?
    .filter_map(|m| {
        let (path, interfaces): (OwnedObjectPath, Vec<String>) =
            m.ok()?.body().deserialize().ok()?;
        interfaces
            .iter()
            .any(|i| i == TRANSFER)
            .then(|| (path.to_string(), None))
    });
    let gone = fdo::DBusProxy::new(bus)
        .await?
        .receive_name_owner_changed_with_args(&[(0, OBEX)])
        .await?;
    // A change of owner is obexd going: the stream ends with it.
    Ok(changed
        .or(removed)
        .or(gone.map(|_| (String::new(), None)))
        .take_while(|(path, _)| !path.is_empty())
        .boxed())
}

async fn cancel(bus: &zbus::Connection, transfer: &str) {
    let cancelled = bus
        .call_method(Some(OBEX), transfer, Some(TRANSFER), "Cancel", &())
        .await;
    if let Err(e) = cancelled {
        log::warn("obex", format_args!("cancelling {transfer}: {e}"));
    }
}

fn percent(done: u64, total: u64) -> u32 {
    (done.min(total) * 100)
        .checked_div(total)
        .map_or(0, |p| u32::try_from(p).unwrap_or(100))
}

/// Sends `files` (name, descriptor) to the device at `address`. obexd reads
/// each through a link named as the file, to this process's descriptor: the
/// file the share sheet checked, whatever its path now holds.
pub(crate) fn send(address: String, files: Vec<(String, OwnedFd)>) {
    io::spawn(async move {
        let (device, _) = device(&address).await;
        let stage = std::env::var_os("XDG_RUNTIME_DIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join(format!(
                "marathon-obex/{}-{}",
                std::process::id(),
                SENDS.fetch_add(1, Ordering::Relaxed)
            ));
        push(&address, &device, &files, &stage).await;
        if let Err(e) = std::fs::remove_dir_all(&stage) {
            log::warn("obex", format_args!("{}: {e}", stage.display()));
        }
    });
}

async fn push(address: &str, device: &str, files: &[(String, OwnedFd)], stage: &Path) {
    let mut notice = Notice::new();
    let what = match files {
        [(name, _)] => name.clone(),
        _ => fl!("bluetooth-files", count = files.len()),
    };
    let sending = fl!("bluetooth-sending", device = device);
    let failed = fl!("bluetooth-send-failed", device = device);
    notice
        .show(
            &sending,
            &what,
            &["cancel", &fl!("bluetooth-cancel")],
            Some(0),
        )
        .await;
    let mut links = Vec::new();
    for (i, (name, fd)) in files.iter().enumerate() {
        let link = stage.join(i.to_string()).join(name);
        let linked = std::fs::create_dir_all(link.parent().unwrap_or(stage)).and_then(|()| {
            std::os::unix::fs::symlink(
                format!("/proc/{}/fd/{}", std::process::id(), fd.as_raw_fd()),
                &link,
            )
        });
        if let Err(e) = linked {
            log::warn("obex", format_args!("{}: {e}", link.display()));
            return notice.finish(&failed, &what, None).await;
        }
        let size = fd
            .try_clone()
            .map(File::from)
            .and_then(|f| f.metadata())
            .map_or(0, |m| m.len());
        links.push((link, size));
    }
    match transfer_all(address, &links, &mut notice, &sending, &what).await {
        Ok(()) => {
            notice
                .finish(&fl!("bluetooth-sent", device = device), &what, None)
                .await;
        }
        Err(None) => notice.close().await,
        Err(Some(reason)) => notice.finish(&failed, &reason, None).await,
    }
}

/// Every file over one session. `Err(None)` when the person cancelled,
/// else why it failed.
async fn transfer_all(
    address: &str,
    links: &[(PathBuf, u64)],
    notice: &mut Notice,
    sending: &str,
    what: &str,
) -> Result<(), Option<String>> {
    let bus = io::session_bus().await.map_err(|e| Some(e.to_string()))?;
    let client = zbus::Proxy::new(&bus, OBEX, "/org/bluez/obex", "org.bluez.obex.Client1")
        .await
        .map_err(|e| Some(e.to_string()))?;
    // Only the session's obexd, which takes no other profile (packaging).
    let session: OwnedObjectPath = client
        .call_with_flags(
            "CreateSession",
            MethodFlags::NO_AUTO_START,
            &(address, HashMap::from([("Target", Value::from("opp"))])),
        )
        .await
        .map_err(|e| {
            log::warn("obex", format_args!("connecting to {address}: {e}"));
            Some(fl!("bluetooth-unreachable"))
        })?
        .ok_or(None)?;
    let result = transfer_each(&bus, &session, links, notice, sending, what).await;
    let removed: zbus::Result<()> = client.call("RemoveSession", &(&session,)).await;
    if let Err(e) = removed {
        log::warn("obex", format_args!("closing {}: {e}", session.as_str()));
    }
    result
}

async fn transfer_each(
    bus: &zbus::Connection,
    session: &OwnedObjectPath,
    links: &[(PathBuf, u64)],
    notice: &mut Notice,
    sending: &str,
    what: &str,
) -> Result<(), Option<String>> {
    let total: u64 = links.iter().map(|(_, size)| size).sum();
    let mut signals = transfer_signals(bus)
        .await
        .map_err(|e| Some(e.to_string()))?;
    let cancel_label = fl!("bluetooth-cancel");
    let mut before = 0;
    let mut shown = 0;
    for (link, size) in links {
        let reply = bus
            .call_method(
                Some(OBEX),
                session.as_str(),
                Some("org.bluez.obex.ObjectPush1"),
                "SendFile",
                &(link.to_string_lossy().as_ref(),),
            )
            .await
            .map_err(|e| Some(e.to_string()))?;
        let (transfer, _): (OwnedObjectPath, Props) = reply
            .body()
            .deserialize()
            .map_err(|e| Some(e.to_string()))?;
        loop {
            match step(&mut signals, &notice.actions, transfer.as_str()).await {
                Step::Progress(done) => {
                    let now = percent(before + done, total);
                    if now != shown {
                        shown = now;
                        notice
                            .show(sending, what, &["cancel", &cancel_label], Some(now))
                            .await;
                    }
                }
                Step::Done => break,
                Step::Failed => return Err(Some(fl!("bluetooth-declined"))),
                Step::Gone => return Err(Some(fl!("bluetooth-unreachable"))),
                Step::Cancel => {
                    cancel(bus, transfer.as_str()).await;
                    return Err(None);
                }
            }
        }
        before += size;
    }
    Ok(())
}

/// Where an incoming file goes: its type's folder, under a name nothing
/// there has yet.
fn destination(name: &str) -> PathBuf {
    let base = Path::new(name)
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let base: String = base
        .trim_start_matches('.')
        .trim()
        .chars()
        .take(200)
        .collect();
    let base = if base.is_empty() {
        "file".to_owned()
    } else {
        base
    };
    let home = marathon_rt::dirs::home();
    let mime = mime_guess::from_path(&base).first_or_octet_stream();
    let folder = match mime.type_().as_str() {
        "image" => dirs::picture_dir().unwrap_or_else(|| home.join("Pictures")),
        "video" => dirs::video_dir().unwrap_or_else(|| home.join("Videos")),
        "audio" => dirs::audio_dir().unwrap_or_else(|| home.join("Music")),
        _ => dirs::download_dir().unwrap_or_else(|| home.join("Downloads")),
    };
    unique(&folder, &base)
}

fn unique(folder: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    std::iter::once(name.to_owned())
        .chain((2..1000).map(|n| format!("{stem} ({n}){ext}")))
        .map(|n| folder.join(n))
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .unwrap_or_else(|| folder.join(name))
}

fn size_text(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss, reason = "a size to read")]
    let b = bytes as f64;
    if bytes < 1 << 20 {
        format!("{:.0} kB", (b / 1024.0).max(1.0))
    } else if bytes < 1 << 30 {
        format!("{:.1} MB", b / f64::from(1 << 20))
    } else {
        format!("{:.1} GB", b / f64::from(1 << 30))
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.obex.Error")]
enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

struct Agent;

#[zbus::interface(name = "org.bluez.obex.Agent1")]
impl Agent {
    #[allow(clippy::unused_self, reason = "a D-Bus method")]
    fn release(&self) {}

    /// Every push is asked about, from a paired device or not; the answer
    /// names where the file goes. Only `Rejected` refuses it: obexd takes
    /// any other error as a yes.
    async fn authorize_push(
        &self,
        transfer: OwnedObjectPath,
        #[zbus(header)] h: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<String, AgentError> {
        let from_obexd = async {
            let owner = fdo::DBusProxy::new(bus)
                .await?
                .get_name_owner(OBEX.try_into()?)
                .await?;
            zbus::Result::Ok(h.sender().is_some_and(|s| s.as_str() == owner.as_str()))
        };
        if !from_obexd.await.unwrap_or(false) {
            return Err(AgentError::Rejected("Not obexd".into()));
        }
        match ask(bus, &transfer).await {
            Ok(Some(path)) => Ok(path),
            Ok(None) => Err(AgentError::Rejected("Declined".into())),
            Err(e) => {
                log::warn("obex", format_args!("{}: {e}", transfer.as_str()));
                Err(AgentError::Rejected("Declined".into()))
            }
        }
    }

    #[allow(clippy::unused_self, reason = "a D-Bus method")]
    fn cancel(&self) {
        if let Some(asking) = ASKING
            .lock()
            .unwrap_or_else(|_| std::process::abort())
            .take()
        {
            asking.try_send(String::new()).ok();
        }
    }
}

/// The person's answer to the push at `transfer`: where it goes, or `None`.
async fn ask(bus: &zbus::Connection, transfer: &OwnedObjectPath) -> zbus::Result<Option<String>> {
    let props = |path: String, interface: &'static str| async move {
        let props = fdo::PropertiesProxy::builder(bus)
            .destination(OBEX)
            .path(path)
            .build()
            .await?;
        zbus::Result::Ok(props.get_all(interface.try_into()?).await?)
    };
    let file = props(transfer.to_string(), TRANSFER).await?;
    let session = props(text_path(&file, "Session"), "org.bluez.obex.Session1").await?;
    let (device, paired) = device(&text(&session, "Destination")).await;
    let name = text(&file, "Name");
    // Object Push always names the object; the rest of a cancelled push
    // comes as one that does not.
    if name.is_empty() {
        return Ok(None);
    }
    let save = destination(&name);
    let shown = save
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let size = number(&file, "Size");
    // Followed from before the answer: a small file can be done before
    // `receive` starts.
    let signals = transfer_signals(bus).await?;

    let (tx, cancelled) = async_channel::bounded(1);
    *ASKING.lock().unwrap_or_else(|_| std::process::abort()) = Some(tx);
    let mut notice = Notice::new();
    let title = fl!("bluetooth-accept", device = device.as_str());
    let mut body = vec![shown.clone()];
    if size > 0 {
        body.push(size_text(size));
    }
    if !paired {
        body.insert(0, fl!("bluetooth-not-paired"));
    }
    let body = body.join(" · ");
    notice
        .show(
            &title,
            &body,
            &[
                "decline",
                &fl!("bluetooth-decline"),
                "accept",
                &fl!("bluetooth-accept-action"),
            ],
            None,
        )
        .await;
    // Closing the question (a tap on it, a swipe) declines it.
    let asked = futures_lite::future::or(
        async { notice.actions.recv().await.as_deref() == Ok("accept") },
        async {
            cancelled.recv().await.ok();
            false
        },
    );
    let answer = io::timeout(ANSWER_WITHIN, asked).await.unwrap_or(false);
    ASKING
        .lock()
        .unwrap_or_else(|_| std::process::abort())
        .take();
    if !answer {
        notice.close().await;
        return Ok(None);
    }
    if let Some(folder) = save.parent() {
        if let Err(e) = std::fs::create_dir_all(folder) {
            log::warn("obex", format_args!("{}: {e}", folder.display()));
        }
    }
    io::spawn(receive(
        bus.clone(),
        signals,
        notice,
        transfer.to_string(),
        device,
        shown,
        size,
        save.clone(),
    ));
    Ok(Some(save.to_string_lossy().into_owned()))
}

fn text_path(props: &Props, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| v.downcast_ref::<zbus::ObjectPath<'_>>().ok())
        .map_or_default(|p| p.to_string())
}

#[allow(clippy::too_many_arguments, reason = "one transfer's facts")]
async fn receive(
    bus: zbus::Connection,
    mut signals: stream::Boxed<Change>,
    mut notice: Notice,
    transfer: String,
    device: String,
    name: String,
    size: u64,
    save: PathBuf,
) {
    let receiving = fl!("bluetooth-receiving", device = device.as_str());
    let cancel_label = fl!("bluetooth-cancel");
    notice
        .show(&receiving, &name, &["cancel", &cancel_label], Some(0))
        .await;
    let mut shown = 0;
    loop {
        match step(&mut signals, &notice.actions, &transfer).await {
            Step::Progress(done) => {
                let now = percent(done, size);
                if now != shown {
                    shown = now;
                    notice
                        .show(&receiving, &name, &["cancel", &cancel_label], Some(now))
                        .await;
                }
            }
            Step::Done => {
                let folder = save
                    .parent()
                    .and_then(Path::file_name)
                    .map_or_default(|f| f.to_string_lossy().into_owned());
                let body = fl!(
                    "bluetooth-received-body",
                    device = device.as_str(),
                    folder = folder
                );
                return notice
                    .finish(
                        &fl!("bluetooth-received", name = name.as_str()),
                        &body,
                        Some(save),
                    )
                    .await;
            }
            Step::Cancel => {
                cancel(&bus, &transfer).await;
                discard(&save);
                return notice.close().await;
            }
            Step::Failed | Step::Gone => {
                discard(&save);
                return notice
                    .finish(
                        &fl!("bluetooth-receive-failed", name = name.as_str()),
                        &device,
                        None,
                    )
                    .await;
            }
        }
    }
}

/// What an unfinished push left: the name was free when it was asked for.
fn discard(save: &Path) {
    match std::fs::remove_file(save) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            log::warn("obex", format_args!("{}: {e}", save.display()));
        }
        _ => {}
    }
}

/// Opens a received file: a picture in Gallery, as a screenshot's
/// notification does; anything else in the app that takes its type (the
/// portal asks "Open with" when more than one does).
async fn open(path: PathBuf) {
    if mime_guess::from_path(&path)
        .first()
        .is_some_and(|m| m.type_() == mime_guess::mime::IMAGE)
    {
        let params = QString::from(&serde_json::json!({ "path": path }).to_string());
        return crate::tasks::with(move |t| {
            t.launch_app_with_route(&QString::from("gallery"), &QString::from("/image"), &params);
        });
    }
    let opened = async {
        let file = File::open(&path).map_err(|e| zbus::Error::Failure(e.to_string()))?;
        io::session_bus()
            .await?
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.OpenURI"),
                "OpenFile",
                &(
                    "",
                    zbus::Fd::from(OwnedFd::from(file)),
                    HashMap::<&str, Value<'_>>::new(),
                ),
            )
            .await
    };
    if let Err(e) = opened.await {
        log::warn("obex", format_args!("opening {}: {e}", path.display()));
    }
}

/// Serves the agent to each obexd that comes, and follows the taps on the
/// notifications. Nothing here starts obexd: its unit does.
pub(crate) fn start() {
    io::each_session_bus(|bus| async move {
        if let Err(e) = bus.object_server().at(AGENT, Agent).await {
            return log::warn("obex", format_args!("no agent: {e}"));
        }
        io::spawn(follow_taps(bus.clone()));
        let owners = async {
            let dbus = fdo::DBusProxy::new(&bus).await?;
            let changes = dbus
                .receive_name_owner_changed_with_args(&[(0, OBEX)])
                .await?;
            zbus::Result::Ok((dbus.name_has_owner(OBEX.try_into()?).await?, changes))
        };
        let (running, mut changes) = match owners.await {
            Ok(found) => found,
            Err(e) => return log::warn("obex", format_args!("cannot follow obexd: {e}")),
        };
        if running {
            register(&bus).await;
        }
        while let Some(change) = changes.next().await {
            if change.args().is_ok_and(|a| a.new_owner().is_some()) {
                register(&bus).await;
            }
        }
    });
}

async fn register(bus: &zbus::Connection) {
    let path = zbus::ObjectPath::from_static_str_unchecked(AGENT);
    let registered = bus
        .call_method(
            Some(OBEX),
            "/org/bluez/obex",
            Some("org.bluez.obex.AgentManager1"),
            "RegisterAgent",
            &(path,),
        )
        .await;
    match registered {
        Err(zbus::Error::MethodError(name, ..))
            if name.as_str() == "org.bluez.obex.Error.AlreadyExists" => {}
        Err(e) => log::warn("obex", format_args!("agent not registered: {e}")),
        Ok(_) => {}
    }
}

/// A row's actions, and its closing as "closed", in the order the server
/// sent them: a tap on Accept also closes the row.
async fn follow_taps(bus: zbus::Connection) {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender("org.freedesktop.Notifications")
        .interface("org.freedesktop.Notifications")
        .build();
    let signals = match rule {
        Ok(rule) => {
            MessageStream::for_match_rule(rule, &bus, std::num::NonZeroUsize::new(64)).await
        }
        Err(e) => Err(e),
    };
    let mut signals = match signals {
        Ok(signals) => signals,
        Err(e) => return log::warn("obex", format_args!("no notification actions: {e}")),
    };
    while let Some(Ok(m)) = signals.next().await {
        let body = m.body();
        let (id, action) = match m.header().member().map(zbus::names::MemberName::as_str) {
            Some("ActionInvoked") => match body.deserialize::<(u32, String)>() {
                Ok(tap) => tap,
                Err(_) => continue,
            },
            Some("NotificationClosed") => match body.deserialize::<(u32, u32)>() {
                Ok((id, _)) => (id, "closed".to_owned()),
                Err(_) => continue,
            },
            _ => continue,
        };
        let mut taps = taps();
        let Some(i) = taps.iter().position(|(t, _)| *t == id) else {
            continue;
        };
        match &taps[i].1 {
            Tap::Job(job) => {
                job.try_send(action).ok();
            }
            Tap::Open(_) if action == "default" || action == "closed" => {
                if let (_, Tap::Open(path)) = taps.remove(i) {
                    if action == "default" {
                        io::spawn(open(path));
                    }
                }
            }
            Tap::Open(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{percent, size_text, unique};

    #[test]
    fn a_name_taken_gets_a_number() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("obex-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        assert_eq!(unique(&dir, "a.jpg"), dir.join("a.jpg"));
        std::fs::write(dir.join("a.jpg"), b"")?;
        std::fs::write(dir.join("a (2).jpg"), b"")?;
        assert_eq!(unique(&dir, "a.jpg"), dir.join("a (3).jpg"));
        std::fs::write(dir.join("notes"), b"")?;
        assert_eq!(unique(&dir, "notes"), dir.join("notes (2)"));
        std::fs::remove_dir_all(&dir)
    }

    #[test]
    fn progress_and_sizes_read_plainly() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(50, 200), 25);
        assert_eq!(percent(300, 200), 100);
        assert_eq!(size_text(10), "1 kB");
        assert_eq!(size_text(3 << 20), "3.0 MB");
    }
}
