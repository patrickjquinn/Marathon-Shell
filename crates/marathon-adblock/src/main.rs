//! marathon-adblockd: optional system-wide ad blocking
//! (`org.marathonos.AdBlock1`). Off, it answers Settings and exits when idle.
//! On, it answers systemd-resolved's lookup hook from a downloaded list,
//! refreshed every few days on an unmetered network. A failed download keeps
//! the last good list; with no list nothing is blocked.

mod hook;
mod list;

use std::collections::{HashMap, VecDeque};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

use async_io::Timer;
use zbus::message::Header;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface, Variant};

use list::Blocklist;

const BUS_NAME: &str = "org.marathonos.AdBlock";
const PATH: &str = "/org/marathonos/AdBlock";
const ACTION: &str = "org.marathonos.adblock.configure";
const HOOK: &str = "/run/systemd/resolve.hook/org.marathonos.AdBlock";
const MODES: [&str; 3] = ["off", "standard", "strict"];
const REFRESH: Duration = Duration::from_hours(3 * 24);
const IDLE: Duration = Duration::from_secs(60);
const RECENT: usize = 30;

/// `HaGeZi`'s wildcard domain lists (GPL-3.0): Multi NORMAL and Multi PRO.
fn sources(mode: &str) -> [String; 2] {
    let file = if mode == "strict" { "pro" } else { "multi" };
    [
        format!("https://raw.githubusercontent.com/hagezi/dns-blocklists/main/wildcard/{file}-onlydomains.txt"),
        format!("https://codeberg.org/hagezi/mirror2/raw/branch/main/dns-blocklists/wildcard/{file}-onlydomains.txt"),
    ]
}

#[allow(clippy::print_stderr, reason = "journald collects stderr")]
fn log(message: &str) {
    eprintln!("marathon-adblockd: {message}");
}

#[derive(Default)]
pub struct Rules {
    pub on: bool,
    pub list: Arc<Blocklist>,
    pub allowed: Vec<String>,
}

impl Rules {
    fn blocks(&self, name: &str) -> bool {
        self.on
            && !list::suffixes(name).any(|s| self.allowed.iter().any(|a| a == s))
            && self.list.blocks(name)
    }
}

pub struct Shared {
    rules: RwLock<Arc<Rules>>,
    recent: Mutex<VecDeque<String>>,
    filters: Mutex<Vec<UnixStream>>,
    touched: Mutex<Instant>,
    noticed: (async_channel::Sender<()>, async_channel::Receiver<()>),
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            rules: RwLock::default(),
            recent: Mutex::default(),
            filters: Mutex::default(),
            touched: Mutex::new(Instant::now()),
            noticed: async_channel::bounded(1),
        }
    }
}

impl Shared {
    pub fn rules(&self) -> Arc<Rules> {
        Arc::clone(&self.rules.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn set_rules(&self, rules: Rules) {
        *self.rules.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(rules);
    }

    pub fn on(&self) -> bool {
        self.rules().on
    }

    /// Any of a lookup's names is blocked; the first is kept as recently blocked.
    pub fn blocks<'a>(&self, names: impl Iterator<Item = &'a str>) -> bool {
        let rules = self.rules();
        let Some(name) = names.filter_map(list::domain).find(|n| rules.blocks(n)) else {
            return false;
        };
        let mut recent = self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        recent.retain(|r| *r != name);
        recent.push_front(name);
        recent.truncate(RECENT);
        self.noticed.0.try_send(()).ok();
        true
    }

    pub fn recent(&self) -> Vec<String> {
        let recent = self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        recent.iter().cloned().collect()
    }

    fn touch(&self) {
        *self.touched.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    fn idle(&self) -> bool {
        self.touched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .elapsed()
            >= IDLE
    }
}

struct AdBlock {
    shared: Arc<Shared>,
    state: PathBuf,
    mode: String,
    allowed: Vec<String>,
    updated: i64,
    updating: bool,
    problem: String,
    listening: bool,
}

impl AdBlock {
    fn list_file(&self, mode: &str) -> PathBuf {
        self.state.join(format!("{mode}.list"))
    }

    fn save(&self) {
        let allowed = self.allowed.join("\n");
        for (name, text) in [("mode", self.mode.as_str()), ("allowed", allowed.as_str())] {
            if let Err(e) = write_atomic(&self.state.join(name), text) {
                log(&format!("cannot save {name}: {e}"));
            }
        }
    }

    /// Loads the mode's saved list into the rules and opens the hook.
    fn apply(&mut self) {
        let on = self.mode != "off";
        let file = self.list_file(&self.mode);
        let list = if on {
            fs::read_to_string(&file)
                .ok()
                .and_then(Blocklist::load)
                .map(Arc::new)
        } else {
            None
        };
        self.updated = list.as_ref().map_or(0, |_| modified(&file));
        self.shared.set_rules(Rules {
            on,
            list: list.unwrap_or_default(),
            allowed: self.allowed.clone(),
        });
        if on && !self.listening {
            match hook::listen(Path::new(HOOK), &self.shared) {
                Ok(()) => self.listening = true,
                Err(e) => log(&format!("cannot open {HOOK}: {e}")),
            }
        }
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || hook::announce(&shared));
    }

    fn due(&self) -> bool {
        self.mode != "off" && !self.updating && age(self.updated) >= REFRESH
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn modified(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn age(updated: i64) -> Duration {
    Duration::from_secs(u64::try_from(now() - updated).unwrap_or(0))
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let tmp = path.with_extension("new");
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)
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

/// Answers cached before a change are dropped, so it applies at once.
async fn flush(conn: &zbus::Connection) {
    let flushed = conn
        .call_method(
            Some("org.freedesktop.resolve1"),
            "/org/freedesktop/resolve1",
            Some("org.freedesktop.resolve1.Manager"),
            "FlushCaches",
            &(),
        )
        .await;
    if let Err(e) = flushed {
        log(&format!("cannot flush resolved's cache: {e}"));
    }
}

enum Failure {
    Offline,
    Invalid,
}

fn download(mode: &str) -> Result<Blocklist, Failure> {
    let agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        .user_agent("MarathonAdBlock/1.0 (+https://github.com/patrickjquinn/Marathon-Shell)")
        .build()
        .new_agent();
    let mut failure = Failure::Offline;
    for url in sources(mode) {
        let body = agent
            .get(&url)
            .call()
            .and_then(|mut r| r.body_mut().with_config().limit(64 << 20).read_to_string());
        match body {
            Ok(text) => {
                if let Some(list) = Blocklist::parse(&text) {
                    return Ok(list);
                }
                log(&format!("{url}: not a list"));
                failure = Failure::Invalid;
            }
            Err(e) => {
                log(&format!("{url}: {e}"));
                if matches!(e, ureq::Error::StatusCode(_)) {
                    failure = Failure::Invalid;
                }
            }
        }
    }
    Err(failure)
}

/// Downloads the current mode's list and, when it is good, swaps it in.
async fn update(iface: InterfaceRef<AdBlock>) {
    let mode = {
        let mut a = iface.get_mut().await;
        if a.updating || a.mode == "off" {
            return;
        }
        a.updating = true;
        a.updating_changed(iface.signal_emitter()).await.ok();
        a.mode.clone()
    };
    let fetched = blocking::unblock({
        let mode = mode.clone();
        move || download(&mode)
    })
    .await;
    let mut a = iface.get_mut().await;
    a.updating = false;
    a.problem = match fetched {
        Ok(list) => {
            let file = a.list_file(&mode);
            match write_atomic(&file, list.text()) {
                Ok(()) => String::new(),
                Err(e) => {
                    log(&format!("cannot save {}: {e}", file.display()));
                    "failed".into()
                }
            }
        }
        Err(Failure::Offline) => "offline".into(),
        Err(Failure::Invalid) => "failed".into(),
    };
    if a.problem.is_empty() && a.mode == mode {
        a.apply();
        flush(iface.signal_emitter().connection()).await;
    }
    let e = iface.signal_emitter();
    a.updating_changed(e).await.ok();
    a.problem_changed(e).await.ok();
    a.updated_changed(e).await.ok();
    a.domains_changed(e).await.ok();
}

/// Starts `update` once the calling method has returned: the interface is
/// held while a method runs.
fn spawn_update(conn: &zbus::Connection) {
    let conn = conn.clone();
    marathon_rt::io::spawn(async move {
        if let Ok(iface) = conn.object_server().interface::<_, AdBlock>(PATH).await {
            update(iface).await;
        }
    });
}

/// Online without a metered link: refreshing never spends mobile data.
async fn unmetered(conn: &zbus::Connection) -> bool {
    let Ok(nm) = zbus::Proxy::new(
        conn,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )
    .await
    else {
        return false;
    };
    let connectivity: u32 = nm.get_property("Connectivity").await.unwrap_or(0);
    let metered: u32 = nm.get_property("Metered").await.unwrap_or(1);
    connectivity == 4 && !matches!(metered, 1 | 3)
}

#[interface(name = "org.marathonos.AdBlock1")]
impl AdBlock {
    /// "off", "standard" or "strict".
    #[zbus(property)]
    fn mode(&self) -> String {
        self.shared.touch();
        self.mode.clone()
    }

    /// How many domains the list in use blocks.
    #[zbus(property)]
    fn domains(&self) -> u32 {
        u32::try_from(self.shared.rules().list.len()).unwrap_or(u32::MAX)
    }

    /// When the list in use was downloaded, in seconds since 1970; 0 for none.
    #[zbus(property)]
    fn updated(&self) -> i64 {
        self.updated
    }

    #[zbus(property)]
    fn updating(&self) -> bool {
        self.updating
    }

    /// Why the last download failed: "offline", "failed", or "".
    #[zbus(property)]
    fn problem(&self) -> String {
        self.problem.clone()
    }

    /// Sites never blocked, with what is under them.
    #[zbus(property)]
    fn allowed(&self) -> Vec<String> {
        self.allowed.clone()
    }

    /// Names blocked since the service started, newest first.
    #[zbus(property)]
    fn recent(&self) -> Vec<String> {
        self.shared.touch();
        self.shared.recent()
    }

    async fn set_mode(
        &mut self,
        mode: &str,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.shared.touch();
        if !MODES.contains(&mode) {
            return Err(fdo::Error::InvalidArgs(format!("no mode {mode}")));
        }
        authorized(conn, &header).await?;
        if self.mode == mode {
            return Ok(());
        }
        mode.clone_into(&mut self.mode);
        self.problem.clear();
        self.save();
        self.apply();
        flush(conn).await;
        self.mode_changed(&emitter).await?;
        self.domains_changed(&emitter).await?;
        self.updated_changed(&emitter).await?;
        self.problem_changed(&emitter).await?;
        if self.due() {
            spawn_update(conn);
        }
        Ok(())
    }

    /// Never blocks `site` (a domain or a link) or what is under it; returns
    /// the domain it keeps.
    async fn allow(
        &mut self,
        site: &str,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<String> {
        self.shared.touch();
        let domain = list::site(site)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("not a site: {site}")))?;
        authorized(conn, &header).await?;
        if !self.allowed.contains(&domain) {
            self.allowed.push(domain.clone());
            self.allowed.sort();
            self.save();
            self.apply();
            flush(conn).await;
            self.allowed_changed(&emitter).await?;
        }
        Ok(domain)
    }

    async fn disallow(
        &mut self,
        domain: &str,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.shared.touch();
        authorized(conn, &header).await?;
        let before = self.allowed.len();
        self.allowed.retain(|a| a != domain);
        if self.allowed.len() != before {
            self.save();
            self.apply();
            flush(conn).await;
            self.allowed_changed(&emitter).await?;
        }
        Ok(())
    }

    /// Downloads the list now, on any network.
    async fn update(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        self.shared.touch();
        authorized(conn, &header).await?;
        if self.mode == "off" {
            return Err(fdo::Error::Failed("ad blocking is off".into()));
        }
        spawn_update(conn);
        Ok(())
    }
}

fn read_state(state: &Path) -> (String, Vec<String>) {
    let mode = fs::read_to_string(state.join("mode")).unwrap_or_default();
    let mode = MODES
        .into_iter()
        .find(|m| *m == mode.trim())
        .unwrap_or("off")
        .to_owned();
    let allowed = fs::read_to_string(state.join("allowed"))
        .unwrap_or_default()
        .lines()
        .filter_map(list::domain)
        .collect();
    (mode, allowed)
}

async fn run(state: PathBuf) -> zbus::Result<()> {
    let shared = Arc::new(Shared::default());
    let (mode, allowed) = read_state(&state);
    let mut adblock = AdBlock {
        shared: Arc::clone(&shared),
        state,
        mode,
        allowed,
        updated: 0,
        updating: false,
        problem: String::new(),
        listening: false,
    };
    adblock.apply();
    let conn = zbus::connection::Builder::system()
        .serve_at(PATH, adblock)
        .name(BUS_NAME)
        .build()
        .await?;
    let iface = conn.object_server().interface::<_, AdBlock>(PATH).await?;

    let noticed = shared.noticed.1.clone();
    let recent = iface.clone();
    marathon_rt::io::spawn(async move {
        while noticed.recv().await.is_ok() {
            let a = recent.get().await;
            a.recent_changed(recent.signal_emitter()).await.ok();
            drop(a);
            Timer::after(Duration::from_secs(1)).await;
        }
    });

    let mut checked: Option<Instant> = None;
    loop {
        Timer::after(Duration::from_secs(15)).await;
        let (off, due) = {
            let a = iface.get().await;
            (a.mode == "off" && !a.updating, a.due())
        };
        if off && shared.idle() {
            hook::announce(&shared);
            fs::remove_file(HOOK).ok();
            return Ok(());
        }
        if due && checked.is_none_or(|c| c.elapsed() >= Duration::from_hours(1)) {
            checked = Some(Instant::now());
            if unmetered(&conn).await {
                update(iface.clone()).await;
            }
        }
    }
}

fn main() -> ExitCode {
    let Some(state) = env::var_os("STATE_DIRECTORY").map(PathBuf::from) else {
        log("no STATE_DIRECTORY");
        return ExitCode::FAILURE;
    };
    match zbus::block_on(run(state)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log(&format!("cannot serve {BUS_NAME}: {e}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn a_broken_state_starts_off() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_state(dir.path()), ("off".into(), vec![]));
        fs::write(dir.path().join("mode"), "loud\n").unwrap();
        fs::write(dir.path().join("allowed"), "Example.com\nnot a site\n").unwrap();
        assert_eq!(
            read_state(dir.path()),
            ("off".into(), vec!["example.com".into()])
        );
        fs::write(dir.path().join("mode"), "strict\n").unwrap();
        assert_eq!(read_state(dir.path()).0, "strict");
    }

    #[test]
    fn standard_and_strict_have_their_own_lists() {
        assert!(sources("standard")[0].ends_with("/multi-onlydomains.txt"));
        assert!(sources("strict")[0].ends_with("/pro-onlydomains.txt"));
        assert!(sources("strict")[1].contains("codeberg.org"));
    }

    #[test]
    fn off_blocks_nothing() {
        let mut source: Vec<String> = (0..list::MIN_DOMAINS)
            .map(|i| format!("f{i}.example"))
            .collect();
        source.push("ads.example.com".into());
        let list = Arc::new(Blocklist::parse(&source.join("\n")).unwrap());
        let rules = Rules {
            on: false,
            list,
            allowed: vec![],
        };
        assert!(!rules.blocks("ads.example.com"));
    }
}
