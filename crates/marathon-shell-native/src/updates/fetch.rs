//! Downloads an update's payloads into a local copy of the feed, resuming
//! with HTTP ranges, and sysupdate then installs from that copy.
//!
//! systemd-pull starts again from zero after any transfer error, and GitHub's
//! asset store ends every open download at its hourly key rotation, so on a
//! slow link a full image never arrived (#483). Each attempt here asks the
//! feed URL again, which redirects to a freshly signed store URL.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering as Atomic};
use std::sync::Mutex;
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Where sysupdate reads transfers, in order of precedence.
pub(super) const TRANSFER_DIRS: [&str; 4] = [
    "/etc/sysupdate.d",
    "/run/sysupdate.d",
    "/usr/local/lib/sysupdate.d",
    "/usr/lib/sysupdate.d",
];
/// Attempts in a row that bring nothing before the download gives up.
const ATTEMPTS: u32 = 30;
const MAX_BACKOFF: Duration = Duration::from_mins(5);

/// One cancelled download may still be unwinding when the next starts.
static FETCHING: Mutex<()> = Mutex::new(());

/// The feed directory the transfers download from, and the payload name
/// patterns they match there.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Feed {
    pub url: String,
    patterns: Vec<String>,
}

/// The feed of the `url-file` transfers in `dirs`, when they all share one
/// http(s) directory; anything else sysupdate downloads itself.
pub(super) fn feed(dirs: &[&Path], os_release: &str) -> Option<Feed> {
    let os = os_fields(os_release);
    let mut names = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().ends_with(".transfer") && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let mut feed: Option<Feed> = None;
    for name in names {
        let text = dirs
            .iter()
            .find_map(|dir| fs::read_to_string(dir.join(&name)).ok())?;
        let (url, patterns) = source(&text, &os)?;
        match &mut feed {
            Some(f) if f.url == url => f.patterns.extend(patterns),
            Some(_) => return None,
            None => feed = Some(Feed { url, patterns }),
        }
    }
    feed
}

/// A transfer's `[Source]`: its directory URL and patterns, specifiers
/// resolved.
fn source(transfer: &str, os: &HashMap<String, String>) -> Option<(String, Vec<String>)> {
    let (mut section, mut kind, mut path, mut patterns) = ("", "", "", "");
    for line in transfer.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        } else if section == "[Source]" {
            match line.split_once('=') {
                Some(("Type", v)) => kind = v.trim(),
                Some(("Path", v)) => path = v.trim(),
                Some(("MatchPattern", v)) => patterns = v.trim(),
                _ => {}
            }
        }
    }
    let url = specifiers(path, os)?;
    if kind != "url-file" || !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let patterns = patterns
        .split_whitespace()
        .map(|p| specifiers(p, os))
        .collect::<Option<Vec<_>>>()?;
    let url = if url.ends_with('/') { url } else { url + "/" };
    Some((url, patterns))
}

fn os_fields(os_release: &str) -> HashMap<String, String> {
    os_release
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| {
            (
                k.trim().to_owned(),
                v.trim().trim_matches(['"', '\'']).to_owned(),
            )
        })
        .collect()
}

/// The systemd specifiers Marathon's transfers use; None for any other.
fn specifiers(s: &str, os: &HashMap<String, String>) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let key = match chars.next()? {
            '%' => {
                out.push('%');
                continue;
            }
            'a' => {
                out.push_str(match std::env::consts::ARCH {
                    "aarch64" => "arm64",
                    "x86_64" => "x86-64",
                    arch => arch,
                });
                continue;
            }
            'A' => "IMAGE_VERSION",
            'B' => "BUILD_ID",
            'M' => "IMAGE_ID",
            'o' => "ID",
            'w' => "VERSION_ID",
            'W' => "VARIANT_ID",
            _ => return None,
        };
        out.push_str(os.get(key).map_or("", String::as_str));
    }
    Some(out)
}

/// The version `pattern` gives `name`: `@v` is the version and any other
/// `@x` matches anything.
fn version_of<'a>(pattern: &str, name: &'a str) -> Option<&'a str> {
    fn walk<'a>(p: &[u8], n: &'a [u8], v: &mut Option<&'a [u8]>) -> bool {
        match p {
            [] => n.is_empty(),
            [b'@', key, rest @ ..] => (1..=n.len()).any(|i| {
                let (head, tail) = n.split_at(i);
                let found = !head.contains(&b'/') && walk(rest, tail, v);
                if found && *key == b'v' {
                    *v = Some(head);
                }
                found
            }),
            [c, rest @ ..] => n.first() == Some(c) && walk(rest, &n[1..], v),
        }
    }
    let mut v = None;
    walk(pattern.as_bytes(), name.as_bytes(), &mut v).then_some(())?;
    std::str::from_utf8(v?).ok()
}

/// Versions as sysupdate orders them: digit runs by value, the rest by byte.
fn compare_versions(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a.first(), b.first()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let digits = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
                let (da, db) = (digits(a), digits(b));
                let trim = |s: &[u8]| -> Vec<u8> {
                    s.iter().copied().skip_while(|c| *c == b'0').collect()
                };
                let (na, nb) = (trim(&a[..da]), trim(&b[..db]));
                let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
                if order != Ordering::Equal {
                    return order;
                }
                (a, b) = (&a[da..], &b[db..]);
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(y);
                }
                (a, b) = (&a[1..], &b[1..]);
            }
        }
    }
}

/// `SHA256SUMS` lines: the hash and the file name.
fn sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once(char::is_whitespace))
        .map(|(hash, name)| {
            let name = name.trim_start().trim_start_matches('*');
            (hash.to_ascii_lowercase(), name.to_owned())
        })
        .collect()
}

/// The newest version's payloads in the manifest.
fn wanted(feed: &Feed, sums: &[(String, String)]) -> Vec<(String, String)> {
    let version = |name| feed.patterns.iter().find_map(|p| version_of(p, name));
    let Some(newest) = sums
        .iter()
        .filter_map(|(_, name)| version(name))
        .max_by(|a, b| compare_versions(a, b))
    else {
        return Vec::new();
    };
    sums.iter()
        .filter(|(_, name)| version(name) == Some(newest))
        .cloned()
        .collect()
}

/// Fetches the newest version's payloads, with the manifest and its
/// signature, into `dir`, which then serves as the feed. `progress` takes a
/// percentage of the whole.
pub(super) fn fetch(
    feed: &Feed,
    dir: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(i32),
) -> Result<(), String> {
    let _one = FETCHING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into();
    for name in ["SHA256SUMS", "SHA256SUMS.gpg"] {
        let path = dir.join(name);
        fs::remove_file(&path).ok();
        download(
            &agent,
            &format!("{}{name}", feed.url),
            &path,
            cancel,
            &|_, _| {},
        )?;
    }
    let sums = sums(&fs::read_to_string(dir.join("SHA256SUMS")).map_err(|e| e.to_string())?);
    let wanted = wanted(feed, &sums);
    if wanted.is_empty() {
        return Err("The update server lists no update".to_owned());
    }
    // Payloads of other versions are left from earlier downloads.
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("SHA256SUMS") && !wanted.iter().any(|(_, w)| *w == name) {
            fs::remove_file(entry.path()).ok();
        }
    }
    let count = i32::try_from(wanted.len()).unwrap_or(1);
    for (index, (hash, name)) in (0..).zip(&wanted) {
        let path = dir.join(name);
        let report = |have: u64, total: u64| {
            let part = have.saturating_mul(100).checked_div(total).unwrap_or(0);
            progress((index * 100 + i32::try_from(part).unwrap_or(100)) / count);
        };
        let mut tries = 0;
        while sha256(&path).as_deref() != Some(hash.as_str()) {
            tries += 1;
            if tries > 2 {
                return Err(format!("{name} does not match its checksum"));
            }
            if tries == 2 {
                fs::remove_file(&path).ok();
            }
            download(
                &agent,
                &format!("{}{name}", feed.url),
                &path,
                cancel,
                &report,
            )?;
        }
    }
    progress(100);
    Ok(())
}

fn sha256(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match file.read(&mut buf).ok()? {
            0 => break,
            n => hasher.update(&buf[..n]),
        }
    }
    Some(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|b| [DIGITS[usize::from(b >> 4)], DIGITS[usize::from(b & 15)]])
        .map(char::from)
        .collect()
}

/// Downloads `url` to `path`, carrying on from what `path` already holds.
/// An attempt that ends early is resumed at once; attempts that bring
/// nothing back off, and `ATTEMPTS` of them in a row give up.
fn download(
    agent: &ureq::Agent,
    url: &str,
    path: &Path,
    cancel: &AtomicBool,
    report: &dyn Fn(u64, u64),
) -> Result<(), String> {
    let mut idle = 0;
    loop {
        let before = fs::metadata(path).map_or(0, |m| m.len());
        match attempt(agent, url, path, before, cancel, report) {
            Ok(()) => return Ok(()),
            Err(Stop::Cancelled) => return Err("Cancelled".to_owned()),
            Err(Stop::Failed(e)) => {
                let after = fs::metadata(path).map_or(0, |m| m.len());
                idle = if after > before { 0 } else { idle + 1 };
                crate::log::warn(
                    "updates",
                    format_args!("{url}: {e}, {after} bytes in, attempt {idle}"),
                );
                if idle >= ATTEMPTS {
                    return Err(e);
                }
                let wait = Duration::from_secs(5 << idle.min(6)).min(MAX_BACKOFF);
                let mut waited = Duration::ZERO;
                while idle > 0 && waited < wait {
                    if cancel.load(Atomic::Relaxed) {
                        return Err("Cancelled".to_owned());
                    }
                    std::thread::sleep(Duration::from_secs(1));
                    waited += Duration::from_secs(1);
                }
            }
        }
    }
}

enum Stop {
    Cancelled,
    Failed(String),
}

fn attempt(
    agent: &ureq::Agent,
    url: &str,
    path: &Path,
    have: u64,
    cancel: &AtomicBool,
    report: &dyn Fn(u64, u64),
) -> Result<(), Stop> {
    let failed = |e: &dyn std::fmt::Display| Stop::Failed(e.to_string());
    let mut request = agent.get(url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let mut response = request.call().map_err(|e| failed(&e))?;
    let (mut file, mut have, total) = match response.status().as_u16() {
        // Asked from past the end: it is all here.
        416 if have > 0 => return Ok(()),
        206 => {
            let total = response
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit_once('/'))
                .and_then(|(_, t)| t.parse().ok())
                .unwrap_or(0);
            let file = OpenOptions::new()
                .append(true)
                .open(path)
                .map_err(|e| failed(&e))?;
            (file, have, total)
        }
        200 => {
            let total = response.body().content_length().unwrap_or(0);
            (File::create(path).map_err(|e| failed(&e))?, 0, total)
        }
        status => return Err(Stop::Failed(format!("HTTP {status}"))),
    };
    let mut body = response.body_mut().as_reader();
    let mut buf = vec![0; 256 << 10];
    loop {
        if cancel.load(Atomic::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let n = body.read(&mut buf).map_err(|e| failed(&e))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| failed(&e))?;
        have += n as u64;
        report(have, total);
    }
    file.sync_all().map_err(|e| failed(&e))?;
    if total > 0 && have < total {
        return Err(Stop::Failed(format!("ended at {have} of {total} bytes")));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::AtomicU32;
    use std::sync::Arc;

    fn os() -> HashMap<String, String> {
        os_fields(
            "IMAGE_ID=zinwa-q25\nVARIANT_ID=\"marathon\"\nVERSION_ID=edge\nIMAGE_VERSION=26121304\n",
        )
    }

    const Q25: &str = "[Transfer]\nProtectVersion=%A\nAppStream=https://x/test/%M_%W_%w/m.xml\n\n\
        [Source]\nType=url-file\nPath=https://github.com/o/r/releases/download/test/%M_%W_%w/\n\
        MatchPattern=%M_%W_%w_@v.ext4.zst\n\n[Target]\nType=regular-file\nPath=/images\n\
        MatchPattern=%M_%W_%w_@v.ext4\n";

    #[test]
    fn reads_the_source_of_a_transfer() {
        let (url, patterns) = source(Q25, &os()).unwrap();
        assert_eq!(
            url,
            "https://github.com/o/r/releases/download/test/zinwa-q25_marathon_edge/"
        );
        assert_eq!(patterns, ["zinwa-q25_marathon_edge_@v.ext4.zst"]);
        assert_eq!(
            source(&Q25.replace("https://github.com", "file://"), &os()),
            None
        );
        assert_eq!(source(&Q25.replace("%M_%W", "%Q"), &os()), None);
    }

    #[test]
    fn transfers_sharing_a_feed_make_one() {
        let dir = tempfile::tempdir().unwrap();
        let (run, usr) = (dir.path().join("run"), dir.path().join("usr"));
        fs::create_dir_all(&run).unwrap();
        fs::create_dir_all(&usr).unwrap();
        fs::write(usr.join("10-root.transfer"), Q25).unwrap();
        fs::write(
            usr.join("20-boot.transfer"),
            Q25.replace(".ext4", ".boot.raw"),
        )
        .unwrap();
        fs::write(
            run.join("10-root.transfer"),
            Q25.replace("/test/", "/stable/"),
        )
        .unwrap();
        let os_release = "IMAGE_ID=zinwa-q25\nVARIANT_ID=marathon\nVERSION_ID=edge\n";
        assert_eq!(feed(&[&run, &usr], os_release), None);
        fs::write(
            usr.join("10-root.transfer"),
            Q25.replace("/test/", "/stable/"),
        )
        .unwrap();
        fs::write(
            usr.join("20-boot.transfer"),
            Q25.replace("/test/", "/stable/")
                .replace(".ext4", ".boot.raw"),
        )
        .unwrap();
        let feed = feed(&[&run, &usr], os_release).unwrap();
        assert!(feed.url.contains("/stable/zinwa-q25_marathon_edge/"));
        assert_eq!(feed.patterns.len(), 2);
    }

    #[test]
    fn matches_versions() {
        assert_eq!(
            version_of("img_@v.ext4.zst", "img_26121304.ext4.zst"),
            Some("26121304")
        );
        assert_eq!(
            version_of("img_@v.ext4.zst", "img_1.2.ext4.zst"),
            Some("1.2")
        );
        assert_eq!(
            version_of("img_@v.usr-@u.raw.zst", "img_7.usr-ab-cd.raw.zst"),
            Some("7")
        );
        assert_eq!(version_of("img_@v.ext4.zst", "img_7.ext4"), None);
        assert_eq!(version_of("img_@v.ext4.zst", "other_7.ext4.zst"), None);
        assert_eq!(compare_versions("26121304", "26121301"), Ordering::Greater);
        assert_eq!(compare_versions("9", "10"), Ordering::Less);
        assert_eq!(compare_versions("1.10", "1.9"), Ordering::Greater);
    }

    #[test]
    fn wants_the_newest_versions_payloads() {
        let feed = Feed {
            url: String::new(),
            patterns: vec!["q_@v.root.zst".into(), "q_@v.boot.zst".into()],
        };
        let sums = sums("aa  q_9.root.zst\nbb *q_10.root.zst\ncc  q_10.boot.zst\ndd  q.xml\n");
        assert_eq!(
            wanted(&feed, &sums),
            [
                ("bb".to_owned(), "q_10.root.zst".to_owned()),
                ("cc".to_owned(), "q_10.boot.zst".to_owned())
            ]
        );
    }

    /// GitHub, roughly: the feed URL redirects to a store URL signed with
    /// the current key, the key rotates after every request, and the store
    /// drops each download a third of the way through.
    struct Store {
        payload: Vec<u8>,
        key: AtomicU32,
        payload_gets: AtomicU32,
    }

    fn serve(store: &Store, mut stream: TcpStream) {
        let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
        let mut request = String::new();
        reader.read_line(&mut request).unwrap();
        let target = request
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .to_owned();
        let mut range = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                range = v.trim().trim_end_matches('-').parse().unwrap();
            }
        }
        let sums = format!("{}  img_2.ext4.zst\n", hex(&Sha256::digest(&store.payload)));
        let reply = |stream: &mut TcpStream, head: &str, body: &[u8]| {
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(body).ok();
        };
        match target.as_str() {
            "/feed/SHA256SUMS" | "/feed/SHA256SUMS.gpg" => reply(
                &mut stream,
                &format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    sums.len()
                ),
                sums.as_bytes(),
            ),
            "/feed/img_2.ext4.zst" => {
                let key = store.key.load(Atomic::SeqCst);
                reply(
                    &mut stream,
                    &format!(
                        "HTTP/1.1 302 Found\r\nLocation: /store/img?key={key}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    ),
                    b"",
                );
            }
            t if t.starts_with("/store/img?key=") => {
                let key: u32 = t["/store/img?key=".len()..].parse().unwrap();
                if store.key.fetch_add(1, Atomic::SeqCst) != key {
                    reply(
                        &mut stream,
                        "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        b"",
                    );
                    return;
                }
                store.payload_gets.fetch_add(1, Atomic::SeqCst);
                let len = store.payload.len();
                let head = if range > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {range}-{}/{len}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        len - 1,
                        len - range
                    )
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n")
                };
                let end = (range + len / 3 + 1).min(len);
                reply(&mut stream, &head, &store.payload[range..end]);
            }
            _ => reply(
                &mut stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                b"",
            ),
        }
    }

    #[test]
    fn resumes_a_download_the_store_keeps_dropping() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let store = Arc::new(Store {
            payload: (0..3_000_000_u32).map(|i| (i * 7 % 251) as u8).collect(),
            key: AtomicU32::new(0),
            payload_gets: AtomicU32::new(0),
        });
        let server = Arc::clone(&store);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serve(&server, stream);
            }
        });
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("img_1.ext4.zst"), b"an older download").unwrap();
        let feed = Feed {
            url: format!("http://127.0.0.1:{port}/feed/"),
            patterns: vec!["img_@v.ext4.zst".into()],
        };
        let seen = Mutex::new(Vec::new());
        fetch(&feed, dir.path(), &AtomicBool::new(false), &|p| {
            seen.lock().unwrap().push(p);
        })
        .unwrap();

        assert_eq!(
            fs::read(dir.path().join("img_2.ext4.zst")).unwrap(),
            store.payload
        );
        assert!(!dir.path().join("img_1.ext4.zst").exists());
        assert!(dir.path().join("SHA256SUMS.gpg").exists());
        assert_eq!(store.payload_gets.load(Atomic::SeqCst), 3);
        let seen = seen.into_inner().unwrap();
        assert!(seen.is_sorted() && seen.last() == Some(&100), "{seen:?}");

        // All of it is here: nothing is downloaded again.
        fetch(&feed, dir.path(), &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!(store.payload_gets.load(Atomic::SeqCst), 3);
    }
}
