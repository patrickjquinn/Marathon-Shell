// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Install releases on the marathon-updates feed: `<device>/<version>`
//! with the files its manifest writes, a `.SHA256SUMS` and its detached
//! signature `.SHA256SUMS.gpg`. The list must be signed by the release key,
//! and each file is checked against it and against the SHA-256 GitHub
//! recorded when it was uploaded.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use pgp::composed::{Deserializable, DetachedSignature, SignedPublicKey};
use serde::Deserialize;

use crate::device::Install;
use crate::Error;

pub const RELEASES: &str =
    "https://api.github.com/repos/patrickjquinn/marathon-updates/releases?per_page=100";
const USER_AGENT: &str = "marathon-flash";
/// The key Marathon's updates are signed with, which phones trust too.
pub const RELEASE_KEY: &str = include_str!("../../../packaging/ota/marathon-ota.asc");

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    /// `sha256:<hex>`, as GitHub recorded it.
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Listed {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// A release with every file the manifest writes, and its checksums.
#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub sums: Asset,
    /// `<sums>.gpg`, when the release has one.
    pub signature: Option<Asset>,
    /// One per distinct file the manifest writes, in its order.
    pub files: Vec<Asset>,
}

impl Release {
    /// The version: the tag after the device.
    pub fn version(&self) -> &str {
        self.tag.rsplit('/').next().unwrap_or(&self.tag)
    }

    pub fn size(&self) -> u64 {
        self.sums.size
            + self.signature.as_ref().map_or(0, |a| a.size)
            + self.files.iter().map(|a| a.size).sum::<u64>()
    }
}

/// Whether NAME matches PATTERN, which may hold one `*`.
pub fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((head, tail)) => {
            name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(tail)
        }
        None => pattern == name,
    }
}

/// The distinct file patterns INSTALL writes, in order.
pub fn patterns(install: &Install) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for w in &install.write {
        if !out.contains(&w.file.as_str()) {
            out.push(&w.file);
        }
    }
    out
}

/// From the feed's release list JSON, the newest full release of DEVICE
/// (or its release TAG, pre-release or not) that has every file INSTALL
/// writes and a checksum list.
pub fn pick(
    json: &str,
    device: &str,
    install: &Install,
    tag: Option<&str>,
) -> Result<Release, Error> {
    let mut list: Vec<Listed> = serde_json::from_str(json)
        .map_err(|e| Error::Protocol(format!("the release list: {e}")))?;
    list.sort_by(|a, b| b.published_at.cmp(&a.published_at));
    let prefix = format!("{device}/");
    for r in list {
        if r.draft || !r.tag_name.starts_with(&prefix) || tag.is_some_and(|t| t != r.tag_name) {
            continue;
        }
        if r.prerelease && tag.is_none() {
            continue;
        }
        let newest = |want: &dyn Fn(&str) -> bool| {
            r.assets
                .iter()
                .filter(|a| want(&a.name))
                .max_by(|a, b| a.name.cmp(&b.name))
                .cloned()
        };
        let sums = newest(&|n| n.ends_with("SHA256SUMS"));
        let files: Option<Vec<Asset>> = patterns(install)
            .into_iter()
            .map(|p| newest(&|n| matches(p, n)))
            .collect();
        if let (Some(sums), Some(files)) = (sums, files) {
            let sig = format!("{}.gpg", sums.name);
            return Ok(Release {
                tag: r.tag_name,
                signature: r.assets.iter().find(|a| a.name == sig).cloned(),
                sums,
                files,
            });
        }
    }
    Err(Error::Protocol(format!(
        "no {} release with every file to install and its checksums",
        tag.unwrap_or(device)
    )))
}

#[allow(clippy::needless_pass_by_value, reason = "map_err")]
fn http(e: ureq::Error) -> Error {
    Error::Protocol(format!("the download: {e}"))
}

/// The feed's release list.
pub fn list(url: &str) -> Result<String, Error> {
    ureq::get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(http)?
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_string()
        .map_err(http)
}

/// ASSET into DIR, continuing a `.part` left by an earlier attempt.
/// PROGRESS gets the bytes on disk so far; STOP set ends it early, with an
/// error, leaving the `.part` to continue from.
pub fn fetch(
    asset: &Asset,
    dir: &Path,
    progress: &mut dyn FnMut(u64),
    stop: &AtomicBool,
) -> Result<PathBuf, Error> {
    let at = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::File { path, source }
    };
    if asset.name.contains('/') || asset.name.starts_with('.') {
        return Err(Error::Protocol(format!(
            "a release file named {:?}",
            asset.name
        )));
    }
    fs::create_dir_all(dir).map_err(at(dir))?;
    let dest = dir.join(&asset.name);
    if fs::metadata(&dest).is_ok_and(|m| m.len() == asset.size) {
        progress(asset.size);
        return Ok(dest);
    }
    let part = dir.join(format!("{}.part", asset.name));
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    if have > asset.size {
        fs::remove_file(&part).map_err(at(&part))?;
        have = 0;
    }
    if have < asset.size {
        let mut req = ureq::get(&asset.browser_download_url).header("User-Agent", USER_AGENT);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let res = req.call().map_err(http)?;
        if res.status() != 206 {
            have = 0;
        }
        let mut out = OpenOptions::new()
            .create(true)
            .write(true)
            .append(have > 0)
            .truncate(have == 0)
            .open(&part)
            .map_err(at(&part))?;
        let mut body = res
            .into_body()
            .into_with_config()
            .limit(asset.size + 1)
            .reader();
        let mut buf = vec![0; 1 << 20];
        progress(have);
        loop {
            if stop.load(Ordering::Relaxed) {
                out.sync_all().map_err(at(&part))?;
                return Err(Error::Protocol("the download was paused".into()));
            }
            let n = body.read(&mut buf).map_err(Error::Usb)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(at(&part))?;
            have += n as u64;
            progress(have);
        }
        out.sync_all().map_err(at(&part))?;
    }
    if have != asset.size {
        return Err(Error::Protocol(format!(
            "the download of {} stopped early; it carries on from there next time",
            asset.name
        )));
    }
    fs::rename(&part, &dest).map_err(at(&dest))?;
    Ok(dest)
}

/// Whether SIGNATURE is the signature of armored KEY over SUMS.
pub fn check_signature(sums: &[u8], signature: &[u8], key: &str) -> Result<(), Error> {
    let bad = |e: pgp::errors::Error| {
        Error::Signature(format!(
            "the release's checksums are not signed by Marathon's release key ({e}); do not install it"
        ))
    };
    let (key, _) = SignedPublicKey::from_string(key).map_err(bad)?;
    DetachedSignature::from_bytes(signature)
        .and_then(|sig| sig.verify(&key, sums))
        .map_err(bad)
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|source| Error::File {
        path: path.into(),
        source,
    })
}

/// `sha256sum`'s lines: file name to hash.
pub fn parse_sums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            let (sum, name) = (parts.next()?, parts.next()?);
            (sum.len() == 64 && parts.next().is_none())
                .then(|| (name.trim_start_matches('*').to_owned(), sum.to_lowercase()))
        })
        .collect()
}

pub fn sha256_file(path: &Path) -> Result<String, Error> {
    crate::backup::sha256_of(path)
        .map(|(_, sha)| sha)
        .map_err(|source| Error::File {
            path: path.into(),
            source,
        })
}

/// A release's files, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub version: String,
    /// Pattern from the manifest to the file on disk.
    pub files: Vec<(String, PathBuf)>,
    /// The SHA-256 each compressed file must have once decompressed.
    pub decompressed: HashMap<PathBuf, String>,
}

impl Files {
    pub fn get(&self, pattern: &str) -> Option<&Path> {
        self.files
            .iter()
            .find(|(p, _)| p == pattern)
            .map(|(_, f)| f.as_path())
    }
}

/// Checks each of FILES (pattern and path) against the checksum list SUMS
/// and, when given, GitHub's DIGESTS. Every file must be listed.
#[allow(clippy::implicit_hasher, reason = "the maps parse_sums makes")]
pub fn check(
    version: &str,
    sums: &HashMap<String, String>,
    files: Vec<(String, PathBuf)>,
    digests: &HashMap<String, String>,
) -> Result<Files, Error> {
    let mut decompressed = HashMap::new();
    for (_, path) in &files {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let Some(want) = sums.get(&name) else {
            return Err(Error::Protocol(format!(
                "{name} is not in the release's checksum list"
            )));
        };
        let got = sha256_file(path)?;
        if &got != want || digests.get(&name).is_some_and(|d| d != &got) {
            return Err(Error::Protocol(format!(
                "{name} does not match its checksum: the file is damaged. Delete {} and download it again.",
                path.display()
            )));
        }
        if let Some(inner) = name.strip_suffix(".zst").and_then(|n| sums.get(n)) {
            decompressed.insert(path.clone(), inner.clone());
        }
    }
    Ok(Files {
        version: version.into(),
        files,
        decompressed,
    })
}

/// What `download` reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The release to download, with its total size.
    Found { version: String, size: u64 },
    /// Bytes of the whole release on disk so far.
    Progress(u64),
    /// FILE (a name from the manifest, or "SHA256SUMS", whose signature
    /// is good) is downloaded and checked; SIZE bytes.
    Checked { file: String, size: u64 },
}

/// Downloads DEVICE's newest release (or TAG) from the feed at URL into
/// CACHE/<tag> and checks it.
pub fn download(
    url: &str,
    device: &str,
    install: &Install,
    tag: Option<&str>,
    cache: &Path,
    on: &mut dyn FnMut(Step),
    stop: &AtomicBool,
) -> Result<Files, Error> {
    let release = pick(&list(url)?, device, install, tag)?;
    on(Step::Found {
        version: release.version().into(),
        size: release.size(),
    });
    let dir = cache.join(release.tag.replace('/', "-"));
    let mut before = 0;
    let mut get = |asset: &Asset, on: &mut dyn FnMut(Step)| {
        let path = fetch(asset, &dir, &mut |n| on(Step::Progress(before + n)), stop)?;
        before += asset.size;
        Ok::<_, Error>(path)
    };
    let sums_path = get(&release.sums, on)?;
    let Some(signature) = &release.signature else {
        return Err(Error::Signature(format!(
            "{} has no signature for its checksums; do not install it",
            release.tag
        )));
    };
    let sig_path = get(signature, on)?;
    let text = read(&sums_path)?;
    check_signature(&text, &read(&sig_path)?, RELEASE_KEY)?;
    let sums = parse_sums(&String::from_utf8_lossy(&text));
    let digests: HashMap<String, String> = std::iter::once(&release.sums)
        .chain(&release.files)
        .filter_map(|a| {
            let d = a.digest.as_deref()?.strip_prefix("sha256:")?;
            Some((a.name.clone(), d.to_owned()))
        })
        .collect();
    if digests
        .get(&release.sums.name)
        .is_some_and(|d| d != &sha256_file(&sums_path).unwrap_or_default())
    {
        return Err(Error::Protocol(format!(
            "{} does not match what GitHub recorded",
            release.sums.name
        )));
    }
    on(Step::Checked {
        file: "SHA256SUMS".into(),
        size: release.sums.size,
    });
    let mut out = Files {
        version: release.version().into(),
        files: Vec::new(),
        decompressed: HashMap::new(),
    };
    for (pattern, asset) in patterns(install).into_iter().zip(&release.files) {
        let path = get(asset, on)?;
        let one = check(
            release.version(),
            &sums,
            vec![(pattern.to_owned(), path)],
            &digests,
        )?;
        out.files.extend(one.files);
        out.decompressed.extend(one.decompressed);
        on(Step::Checked {
            file: pattern.into(),
            size: asset.size,
        });
    }
    Ok(out)
}

/// Local files for INSTALL: an image built here, with the `.SHA256SUMS`
/// and the other files beside it. A local build is unsigned; a signature
/// beside the list is still checked.
pub fn local(image: &Path, install: &Install) -> Result<Files, Error> {
    let dir = image.parent().unwrap_or_else(|| Path::new("."));
    let name = image
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let stem = name.split(".userdata.img").next().unwrap_or(&name);
    let sums_path = [
        dir.join(format!("{stem}.SHA256SUMS")),
        dir.join("SHA256SUMS"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .ok_or_else(|| Error::Protocol(format!("no checksum list beside {}", image.display())))?;
    let text = read(&sums_path)?;
    let mut sig_path = sums_path.into_os_string();
    sig_path.push(".gpg");
    let sig_path = PathBuf::from(sig_path);
    if sig_path.is_file() {
        check_signature(&text, &read(&sig_path)?, RELEASE_KEY)?;
    }
    let files = patterns(install)
        .into_iter()
        .map(|p| {
            let path = if matches(p, &name) {
                image.to_path_buf()
            } else {
                dir.join(p)
            };
            (p.to_owned(), path)
        })
        .collect();
    check(
        stem,
        &parse_sums(&String::from_utf8_lossy(&text)),
        files,
        &HashMap::new(),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use crate::device;
    use crate::usb::hex;
    use sha2::{Digest, Sha256};

    fn q25() -> Install {
        device::find("zinwa-q25").unwrap().install
    }

    fn asset(name: &str) -> String {
        format!(
            r#"{{"name":"{name}","size":10,"browser_download_url":"https://x/{name}","digest":"sha256:00"}}"#
        )
    }

    fn rel(tag: &str, pre: bool, when: &str, names: &[&str]) -> String {
        let assets: Vec<String> = names.iter().map(|n| asset(n)).collect();
        format!(
            r#"{{"tag_name":"{tag}","draft":false,"prerelease":{pre},"published_at":"{when}","assets":[{}]}}"#,
            assets.join(",")
        )
    }

    const FULL: [&str; 5] = [
        "q.userdata.img.zst",
        "u-boot-q25.bin",
        "q.SHA256SUMS",
        "q.SHA256SUMS.gpg",
        "gimme-uboot.py",
    ];

    #[test]
    fn picks_the_newest_full_release_with_every_file() {
        let json = format!(
            "[{},{},{},{}]",
            rel("zinwa-q25/3", true, "2026-12-15", &FULL),
            rel("zinwa-q25/2", false, "2026-12-11", &FULL),
            rel("zinwa-q25/1", false, "2026-12-01", &FULL[..2]),
            rel("jolla-jp2601/9", false, "2026-12-16", &FULL),
        );
        let r = pick(&json, "zinwa-q25", &q25(), None).unwrap();
        assert_eq!((r.tag.as_str(), r.version()), ("zinwa-q25/2", "2"));
        let names: Vec<_> = r.files.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["u-boot-q25.bin", "q.userdata.img.zst"]);
        assert_eq!(r.sums.name, "q.SHA256SUMS");
        assert_eq!(r.signature.as_ref().unwrap().name, "q.SHA256SUMS.gpg");
        assert_eq!(r.size(), 40);
        let r = pick(&json, "zinwa-q25", &q25(), Some("zinwa-q25/3")).unwrap();
        assert_eq!(r.tag, "zinwa-q25/3", "a pre-release by name");
        assert!(pick(&json, "zinwa-q25", &q25(), Some("zinwa-q25/1")).is_err());
        assert!(pick("[]", "zinwa-q25", &q25(), None).is_err());
    }

    #[test]
    fn patterns_and_sums() {
        assert!(matches("*.userdata.img.zst", "a.userdata.img.zst"));
        assert!(!matches("*.userdata.img.zst", "a.userdata.img"));
        assert!(matches("u-boot-q25.bin", "u-boot-q25.bin"));
        assert_eq!(patterns(&q25()), ["u-boot-q25.bin", "*.userdata.img.zst"]);
        let s = parse_sums(&format!(
            "{}  a.bin\n{} *b.img\nnonsense\n",
            "A".repeat(64),
            "b".repeat(64)
        ));
        assert_eq!(s["a.bin"], "a".repeat(64));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn checks_files_against_the_list_and_githubs_digest() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("u-boot-q25.bin");
        fs::write(&p, b"uboot").unwrap();
        let good = hex(&Sha256::digest(b"uboot"));
        let sums: HashMap<_, _> = [("u-boot-q25.bin".to_owned(), good.clone())].into();
        let files = || vec![("u-boot-q25.bin".to_owned(), p.clone())];
        check("1", &sums, files(), &HashMap::new()).unwrap();
        let github: HashMap<_, _> = [("u-boot-q25.bin".to_owned(), good)].into();
        check("1", &sums, files(), &github).unwrap();
        let wrong: HashMap<_, _> = [("u-boot-q25.bin".to_owned(), "0".repeat(64))].into();
        assert!(check("1", &wrong, files(), &HashMap::new()).is_err());
        assert!(
            check("1", &sums, files(), &wrong).is_err(),
            "GitHub disagrees"
        );
        assert!(
            check("1", &HashMap::new(), files(), &HashMap::new()).is_err(),
            "not listed"
        );
    }

    const TEST_KEY: &str = include_str!("../tests/fixtures/test-key.asc");
    const TEST_SUMS: &[u8] = include_bytes!("../tests/fixtures/test.SHA256SUMS");
    const TEST_SIG: &[u8] = include_bytes!("../tests/fixtures/test.SHA256SUMS.gpg");
    const REAL_SUMS: &[u8] = include_bytes!("../tests/fixtures/release.SHA256SUMS");
    const REAL_SIG: &[u8] = include_bytes!("../tests/fixtures/release.SHA256SUMS.gpg");

    #[test]
    fn checks_the_signature_of_the_checksums() {
        check_signature(TEST_SUMS, TEST_SIG, TEST_KEY).unwrap();
        check_signature(REAL_SUMS, REAL_SIG, RELEASE_KEY).unwrap();
        let mut tampered = TEST_SUMS.to_vec();
        tampered[0] = b'c';
        let refused = |r: Result<(), Error>| matches!(r, Err(Error::Signature(_)));
        assert!(
            refused(check_signature(&tampered, TEST_SIG, TEST_KEY)),
            "tampered"
        );
        assert!(
            refused(check_signature(TEST_SUMS, TEST_SIG, RELEASE_KEY)),
            "another key"
        );
        assert!(refused(check_signature(TEST_SUMS, b"", TEST_KEY)), "empty");
    }

    /// Serves FILES (path to body) over HTTP on a free port; returns its base URL.
    fn serve(files: HashMap<String, Vec<u8>>) -> String {
        use std::io::{BufRead, BufReader};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut conn in listener.incoming().map_while(Result::ok) {
                let mut line = String::new();
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                reader.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap_or("").to_owned();
                while reader.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                let (status, body) = files
                    .get(&path)
                    .map_or(("404 Not Found", &[][..]), |b| ("200 OK", b.as_slice()));
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                conn.write_all(head.as_bytes()).unwrap();
                conn.write_all(body).unwrap();
            }
        });
        base
    }

    /// Downloads a release holding SUMS, and SIG when given, into a fresh cache.
    fn download_with(sums: &[u8], sig: Option<&[u8]>) -> (Result<Files, Error>, Vec<Step>) {
        let mut files: HashMap<String, Vec<u8>> = [
            ("/q.SHA256SUMS".to_owned(), sums.to_vec()),
            ("/u-boot-q25.bin".to_owned(), b"uboot".to_vec()),
            ("/q.userdata.img.zst".to_owned(), b"image".to_vec()),
        ]
        .into();
        if let Some(sig) = sig {
            files.insert("/q.SHA256SUMS.gpg".into(), sig.to_vec());
        }
        let names: Vec<(String, usize)> = files
            .iter()
            .map(|(p, b)| (p[1..].to_owned(), b.len()))
            .collect();
        let base = serve(files);
        let assets: Vec<String> = names
            .iter()
            .map(|(n, size)| {
                format!(r#"{{"name":"{n}","size":{size},"browser_download_url":"{base}/{n}"}}"#)
            })
            .collect();
        let list = format!(
            r#"[{{"tag_name":"zinwa-q25/1","published_at":"2026-12-19","assets":[{}]}}]"#,
            assets.join(",")
        );
        let list_url = format!(
            "{}/list",
            serve([("/list".into(), list.into_bytes())].into())
        );
        let cache = tempfile::tempdir().unwrap();
        let mut steps = Vec::new();
        let r = download(
            &list_url,
            "zinwa-q25",
            &q25(),
            None,
            cache.path(),
            &mut |s| steps.push(s),
            &AtomicBool::new(false),
        );
        (r, steps)
    }

    #[test]
    fn a_release_without_a_good_signature_is_refused() {
        let sums_checked = |steps: &[Step]| {
            steps
                .iter()
                .any(|s| matches!(s, Step::Checked { file, .. } if file == "SHA256SUMS"))
        };
        for (what, sums, sig) in [
            ("missing", REAL_SUMS.to_vec(), None),
            ("another key", TEST_SUMS.to_vec(), Some(TEST_SIG)),
            ("tampered", [REAL_SUMS, b"\n"].concat(), Some(REAL_SIG)),
        ] {
            let (r, steps) = download_with(&sums, sig);
            assert!(matches!(r, Err(Error::Signature(_))), "{what}: {r:?}");
            assert!(!sums_checked(&steps), "{what}");
        }
        // The real list is signed, but these stand-in files are not in it.
        let (r, steps) = download_with(REAL_SUMS, Some(REAL_SIG));
        assert!(sums_checked(&steps));
        assert!(matches!(r, Err(Error::Protocol(_))), "{r:?}");
    }

    #[test]
    fn a_paused_download_carries_on() {
        let dir = tempfile::tempdir().unwrap();
        let a = Asset {
            name: "x.bin".into(),
            size: 4,
            browser_download_url: "http://127.0.0.1:9/never".into(),
            digest: None,
        };
        fs::write(dir.path().join("x.bin"), b"done").unwrap();
        let mut seen = 0;
        let p = fetch(&a, dir.path(), &mut |n| seen = n, &AtomicBool::new(true)).unwrap();
        assert_eq!(
            (fs::read(p).unwrap(), seen),
            (b"done".to_vec(), 4),
            "already there"
        );
        let bad = Asset {
            name: "../x".into(),
            ..a
        };
        assert!(fetch(&bad, dir.path(), &mut |_| {}, &AtomicBool::new(false)).is_err());
    }
}
