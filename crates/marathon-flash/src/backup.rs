// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Backups of a phone's own partitions. Each attempt gets a new folder,
//! `<tag>-<YYYYMMDD-HHMMSS>.incomplete`, and loses the suffix only once every
//! image re-reads from disk with the size and SHA-256 its manifest records.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::mtk::brom::Identity;
use crate::mtk::xml::{Area, Da};
use crate::usb::{hex, Pipe};
use crate::{Error, Table};

pub const MANIFEST: &str = "manifest.toml";
const INCOMPLETE: &str = ".incomplete";

/// The phone's storage, as read by the download agent.
pub trait Reader {
    fn read_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        sink: &mut dyn Write,
    ) -> Result<(), Error>;
}

impl<P: Pipe> Reader for Da<P> {
    fn read_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        sink: &mut dyn Write,
    ) -> Result<(), Error> {
        Da::read_flash(self, area, offset, len, sink)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    /// The partition table as already read: sector 0 through its entries.
    Table,
    Flash {
        area: Area,
        offset: u64,
    },
}

/// One file of a backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub name: String,
    pub size: u64,
    pub region: Region,
}

/// Where each of NAMES lives: "gpt" is the table, "preloader" the first
/// boot area of BOOT bytes, anything else a partition. Fails, naming them,
/// if the phone lacks any.
pub fn plan(names: &[String], table: &Table, boot: u64) -> Result<Vec<Image>, Error> {
    let mut missing = Vec::new();
    let mut images = Vec::new();
    for name in names {
        let found = match name.as_str() {
            "gpt" if !table.raw.is_empty() => Some((Region::Table, table.raw.len() as u64)),
            "preloader" if boot > 0 => Some((
                Region::Flash {
                    area: Area::Boot1,
                    offset: 0,
                },
                boot,
            )),
            _ => table.partitions.iter().find(|p| &p.name == name).map(|p| {
                (
                    Region::Flash {
                        area: Area::User,
                        offset: p.offset,
                    },
                    p.size,
                )
            }),
        };
        match found {
            Some((region, size)) => images.push(Image {
                name: name.clone(),
                size,
                region,
            }),
            None => missing.push(name.as_str()),
        }
    }
    if !missing.is_empty() {
        return Err(Error::Protocol(format!(
            "the phone has no {}; nothing was read",
            missing.join(", ")
        )));
    }
    Ok(images)
}

/// IMAGE into FILE through FILE.part; never over an existing file. Returns
/// the SHA-256 of what was written. PROGRESS gets the bytes so far.
pub fn read_image<R: Reader>(
    reader: &mut R,
    table: &Table,
    image: &Image,
    file: &Path,
    progress: &mut dyn FnMut(u64),
) -> Result<String, Error> {
    if file.try_exists().map_err(at(file))? {
        return Err(Error::Protocol(format!(
            "{} already exists",
            file.display()
        )));
    }
    let part = file.with_extension("part");
    let out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .map_err(at(&part))?;
    let mut sink = Sink {
        out: BufWriter::new(out),
        hash: Sha256::new(),
        done: 0,
        progress,
    };
    match image.region {
        Region::Table => sink.write_all(&table.raw).map_err(at(&part))?,
        Region::Flash { area, offset } => reader.read_flash(area, offset, image.size, &mut sink)?,
    }
    if sink.done != image.size {
        return Err(Error::Protocol(format!(
            "the phone sent {} of {} bytes of {}",
            sink.done, image.size, image.name
        )));
    }
    let Sink { out, hash, .. } = sink;
    out.into_inner()
        .map_err(io::IntoInnerError::into_error)
        .and_then(|f| f.sync_all())
        .map_err(at(&part))?;
    fs::rename(&part, file).map_err(at(file))?;
    Ok(hex(&hash.finalize()))
}

struct Sink<'a> {
    out: BufWriter<File>,
    hash: Sha256,
    done: u64,
    progress: &'a mut dyn FnMut(u64),
}

impl Write for Sink<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.out.write(buf)?;
        self.hash.update(&buf[..n]);
        self.done += n as u64;
        (self.progress)(self.done);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    time: String,
    hwcode: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    meid: Option<String>,
    image: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    file: String,
    size: u64,
    sha256: String,
}

/// What a backup reports as it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Bytes of image number IMAGE so far.
    Reading {
        image: usize,
        done: u64,
    },
    Saved {
        image: usize,
    },
}

/// One backup attempt, in its own new `.incomplete` folder.
pub struct Attempt {
    root: PathBuf,
    name: String,
    dir: PathBuf,
    time: Timestamp,
    saved: Vec<Entry>,
}

impl Attempt {
    /// A new folder in ROOT for a backup of the phone TAG started at TIME.
    pub fn create(root: &Path, tag: &str, time: Timestamp) -> Result<Self, Error> {
        fs::create_dir_all(root).map_err(at(root))?;
        let stamp = time.strftime("%Y%m%d-%H%M%S");
        let mut n = 1;
        loop {
            let name = if n == 1 {
                format!("{tag}-{stamp}")
            } else {
                format!("{tag}-{stamp}-{n}")
            };
            n += 1;
            if root.join(&name).try_exists().map_err(at(root))? {
                continue;
            }
            let dir = root.join(format!("{name}{INCOMPLETE}"));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    return Ok(Self {
                        root: root.into(),
                        name,
                        dir,
                        time,
                        saved: Vec::new(),
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(at(&dir)(e)),
            }
        }
    }

    /// The `.incomplete` folder being written.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn save<R: Reader>(
        &mut self,
        reader: &mut R,
        table: &Table,
        image: &Image,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), Error> {
        let file = format!("{}.img", image.name);
        let sha256 = read_image(reader, table, image, &self.dir.join(&file), progress)?;
        self.saved.push(Entry {
            name: image.name.clone(),
            file,
            size: image.size,
            sha256,
        });
        Ok(())
    }

    /// Writes the manifest, checks every one of IMAGES against it and the
    /// disk, then gives the folder its final name, which it returns.
    pub fn finish(self, id: &Identity, images: &[Image]) -> Result<PathBuf, Error> {
        let manifest = Manifest {
            time: self.time.to_string(),
            hwcode: id.hwcode,
            meid: id.meid.as_deref().map(hex),
            image: self.saved,
        };
        let text = toml::to_string(&manifest)
            .map_err(|e| Error::Protocol(format!("the backup manifest: {e}")))?;
        let path = self.dir.join(MANIFEST);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| {
                f.write_all(text.as_bytes())?;
                f.sync_all()
            })
            .map_err(at(&path))?;
        verify(&self.dir, images)?;
        let done = self.root.join(&self.name);
        if done.try_exists().map_err(at(&done))? {
            return Err(Error::Protocol(format!(
                "{} already exists",
                done.display()
            )));
        }
        fs::rename(&self.dir, &done).map_err(at(&done))?;
        File::open(&self.root)
            .and_then(|d| d.sync_all())
            .map_err(at(&self.root))?;
        Ok(done)
    }
}

/// Reads IMAGES into a new attempt and finishes it.
pub fn run<R: Reader>(
    mut attempt: Attempt,
    reader: &mut R,
    table: &Table,
    images: &[Image],
    id: &Identity,
    on: &mut dyn FnMut(Step),
) -> Result<PathBuf, Error> {
    for (i, image) in images.iter().enumerate() {
        attempt.save(reader, table, image, &mut |done| {
            on(Step::Reading { image: i, done });
        })?;
        on(Step::Saved { image: i });
    }
    attempt.finish(id, images)
}

fn manifest(dir: &Path) -> Result<Manifest, Error> {
    let path = dir.join(MANIFEST);
    let text = fs::read_to_string(&path).map_err(at(&path))?;
    toml::from_str(&text).map_err(|e| Error::Protocol(format!("{}: {e}", path.display())))
}

/// The newest finished backup in ROOT of the phone TAG with ME ID MEID
/// (hex) that ACCEPT takes.
pub fn find(root: &Path, tag: &str, meid: &str, accept: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n.starts_with(&format!("{tag}-")) && !n.ends_with(INCOMPLETE)
            })
        })
        .collect();
    dirs.sort();
    dirs.into_iter()
        .rev()
        .find(|d| manifest(d).is_ok_and(|m| m.meid.as_deref() == Some(meid)) && accept(d))
}

/// Image NAME of the backup in DIR, once it checks out against the manifest.
pub fn load(dir: &Path, name: &str) -> Result<Vec<u8>, Error> {
    let m = manifest(dir)?;
    let e = m
        .image
        .iter()
        .find(|e| e.name == name)
        .ok_or_else(|| Error::Protocol(format!("{} holds no {name}", dir.display())))?;
    let path = dir.join(&e.file);
    let data = fs::read(&path).map_err(at(&path))?;
    if data.len() as u64 != e.size || hex(&Sha256::digest(&data)) != e.sha256 {
        return Err(Error::Protocol(format!(
            "{} does not match the backup's manifest",
            path.display()
        )));
    }
    Ok(data)
}

/// Checks that DIR's manifest lists every one of IMAGES, and that each file
/// has the size and SHA-256 it records. Names every image that does not.
pub fn verify(dir: &Path, images: &[Image]) -> Result<(), Error> {
    let manifest = manifest(dir)?;
    let mut bad = Vec::new();
    for image in images {
        let Some(e) = manifest.image.iter().find(|e| e.name == image.name) else {
            bad.push(format!("{} (not saved)", image.name));
            continue;
        };
        match sha256_of(&dir.join(&e.file)) {
            Ok((size, sha256)) if size == image.size && e.size == image.size => {
                if sha256 != e.sha256 {
                    bad.push(format!("{} (damaged)", image.name));
                }
            }
            Ok((size, _)) => bad.push(format!("{} ({size} of {} bytes)", image.name, image.size)),
            Err(err) => bad.push(format!("{} ({err})", image.name)),
        }
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(Error::Protocol(format!(
            "the backup failed its check: {}",
            bad.join(", ")
        )))
    }
}

/// The size and SHA-256 of the file at PATH.
pub fn sha256_of(path: &Path) -> io::Result<(u64, String)> {
    let mut f = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    let mut len = 0;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok((len, hex(&hash.finalize())));
        }
        hash.update(&buf[..n]);
        len += n as u64;
    }
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |source| Error::File {
        path: path.into(),
        source,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use crate::gpt::Partition;

    /// User and boot areas in memory; a read past CUT stops with an error.
    struct Disk {
        user: Vec<u8>,
        boot: Vec<u8>,
        cut: Option<u64>,
        reads: usize,
    }

    impl Reader for Disk {
        fn read_flash(
            &mut self,
            area: Area,
            offset: u64,
            len: u64,
            sink: &mut dyn Write,
        ) -> Result<(), Error> {
            self.reads += 1;
            let from = match area {
                Area::User => &self.user,
                Area::Boot1 => &self.boot,
            };
            let start = usize::try_from(offset)?;
            let end = start + usize::try_from(len)?;
            let end = self
                .cut
                .map_or(end, |c| end.min(usize::try_from(c).unwrap()));
            sink.write_all(&from[start..end])?;
            if self.cut.is_some() {
                return Err(Error::Protocol("the phone went away".into()));
            }
            Ok(())
        }
    }

    fn disk() -> Disk {
        Disk {
            user: (0..0x4000u32).map(|i| (i % 251) as u8).collect(),
            boot: vec![0xb0; 0x800],
            cut: None,
            reads: 0,
        }
    }

    fn table() -> Table {
        let part = |name: &str, offset, size| Partition {
            name: name.into(),
            offset,
            size,
        };
        Table {
            raw: vec![0x9a; 0x600],
            partitions: vec![part("lk_a", 0x1000, 0x1000), part("nvram", 0x2000, 0x2000)],
        }
    }

    fn names() -> Vec<String> {
        ["gpt", "preloader", "lk_a", "nvram"]
            .map(String::from)
            .to_vec()
    }

    fn id() -> Identity {
        Identity {
            hwcode: 0x1208,
            meid: Some(vec![0xde, 0xad]),
            ..Identity::default()
        }
    }

    fn time(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn back_up(root: &Path, d: &mut Disk, at: &str) -> Result<PathBuf, Error> {
        let t = table();
        let images = plan(&names(), &t, d.boot.len() as u64)?;
        let attempt = Attempt::create(root, "q25", time(at))?;
        run(attempt, d, &t, &images, &id(), &mut |_| {})
    }

    fn listing(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
        listing(dir)
            .into_iter()
            .map(|n| (n.clone(), fs::read(dir.join(n)).unwrap()))
            .collect()
    }

    #[test]
    fn success_writes_the_manifest_and_renames() {
        let root = tempfile::tempdir().unwrap();
        let dir = back_up(root.path(), &mut disk(), "2026-12-18T09:30:05Z").unwrap();
        assert_eq!(dir, root.path().join("q25-20261218-093005"));
        assert_eq!(listing(root.path()), ["q25-20261218-093005"]);
        assert_eq!(
            listing(&dir),
            [
                "gpt.img",
                "lk_a.img",
                "manifest.toml",
                "nvram.img",
                "preloader.img"
            ]
        );
        assert_eq!(fs::read(dir.join("gpt.img")).unwrap(), table().raw);
        assert_eq!(fs::read(dir.join("preloader.img")).unwrap(), disk().boot);
        assert_eq!(
            fs::read(dir.join("lk_a.img")).unwrap(),
            disk().user[0x1000..0x2000]
        );
        let m = fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert!(
            m.contains("hwcode = 4616") && m.contains("meid = \"dead\""),
            "{m}"
        );
        assert!(m.contains("time = \"2026-12-18T09:30:05Z\""), "{m}");
        let images = plan(&names(), &table(), 0x800).unwrap();
        verify(&dir, &images).unwrap();
    }

    #[test]
    fn two_attempts_the_same_day_get_two_folders() {
        let root = tempfile::tempdir().unwrap();
        let first = back_up(root.path(), &mut disk(), "2026-12-18T09:30:05Z").unwrap();
        let before = snapshot(&first);
        let mut changed = disk();
        changed.user.iter_mut().for_each(|b| *b ^= 0xff);
        let second = back_up(root.path(), &mut changed, "2026-12-18T15:00:00Z").unwrap();
        let third = back_up(root.path(), &mut changed, "2026-12-18T15:00:00Z").unwrap();
        assert_eq!(
            listing(root.path()),
            [
                "q25-20261218-093005",
                "q25-20261218-150000",
                "q25-20261218-150000-2"
            ]
        );
        assert_ne!(second, third);
        assert_eq!(snapshot(&first), before, "the first backup is untouched");
    }

    #[test]
    fn an_attempt_stopped_halfway_stays_incomplete() {
        let root = tempfile::tempdir().unwrap();
        let first = back_up(root.path(), &mut disk(), "2026-12-18T09:30:05Z").unwrap();
        let before = snapshot(&first);
        let mut d = disk();
        d.user.iter_mut().for_each(|b| *b ^= 0xff);
        d.cut = Some(0x1800);
        let e = back_up(root.path(), &mut d, "2026-12-18T09:31:00Z").unwrap_err();
        assert!(e.to_string().contains("went away"), "{e}");
        assert_eq!(
            listing(root.path()),
            ["q25-20261218-093005", "q25-20261218-093100.incomplete"]
        );
        let partial = root.path().join("q25-20261218-093100.incomplete");
        assert!(!partial.join(MANIFEST).exists());
        assert!(
            !partial.join("lk_a.img").exists(),
            "a cut-short image keeps .part"
        );
        assert_eq!(snapshot(&first), before);
    }

    #[test]
    fn a_missing_partition_fails_before_anything_is_read() {
        let mut want = names();
        want.extend(["boot_a".into(), "persist".into()]);
        let e = plan(&want, &table(), 0x800).unwrap_err();
        assert_eq!(
            e.to_string(),
            "the phone has no boot_a, persist; nothing was read"
        );
        let e = plan(&names(), &table(), 0).unwrap_err();
        assert!(e.to_string().contains("no preloader"), "{e}");
        let e = plan(&names(), &Table::default(), 0x800).unwrap_err();
        assert!(e.to_string().contains("no gpt, lk_a, nvram"), "{e}");
    }

    #[test]
    fn a_short_read_fails() {
        struct Short;
        impl Reader for Short {
            fn read_flash(
                &mut self,
                _: Area,
                _: u64,
                len: u64,
                sink: &mut dyn Write,
            ) -> Result<(), Error> {
                sink.write_all(&vec![0; usize::try_from(len / 2)?])?;
                Ok(())
            }
        }
        let root = tempfile::tempdir().unwrap();
        let t = table();
        let images = plan(&["lk_a".into()], &t, 0).unwrap();
        let attempt = Attempt::create(root.path(), "q25", time("2026-12-18T09:30:05Z")).unwrap();
        let e = run(attempt, &mut Short, &t, &images, &id(), &mut |_| {}).unwrap_err();
        assert_eq!(e.to_string(), "the phone sent 2048 of 4096 bytes of lk_a");
        assert_eq!(listing(root.path()), ["q25-20261218-093005.incomplete"]);
    }

    #[test]
    fn a_damaged_or_truncated_image_fails_verification() {
        let damages: [fn(&Path); 3] = [
            |p: &Path| {
                let mut b = fs::read(p).unwrap();
                b[7] ^= 1;
                fs::write(p, b).unwrap();
            },
            |p: &Path| {
                let b = fs::read(p).unwrap();
                fs::write(p, &b[..b.len() - 1]).unwrap();
            },
            |p: &Path| fs::remove_file(p).unwrap(),
        ];
        for damage in damages {
            let root = tempfile::tempdir().unwrap();
            let t = table();
            let images = plan(&names(), &t, 0x800).unwrap();
            let mut a = Attempt::create(root.path(), "q25", time("2026-12-18T09:30:05Z")).unwrap();
            let mut d = disk();
            for i in &images {
                a.save(&mut d, &t, i, &mut |_| {}).unwrap();
            }
            damage(&a.dir().join("nvram.img"));
            let e = a.finish(&id(), &images).unwrap_err().to_string();
            assert!(e.starts_with("the backup failed its check: nvram ("), "{e}");
            assert_eq!(listing(root.path()), ["q25-20261218-093005.incomplete"]);
        }
    }

    #[test]
    fn an_image_left_out_fails_verification() {
        let root = tempfile::tempdir().unwrap();
        let t = table();
        let images = plan(&names(), &t, 0x800).unwrap();
        let mut a = Attempt::create(root.path(), "q25", time("2026-12-18T09:30:05Z")).unwrap();
        a.save(&mut disk(), &t, &images[0], &mut |_| {}).unwrap();
        let e = a.finish(&id(), &images).unwrap_err().to_string();
        assert_eq!(
            e,
            "the backup failed its check: preloader (not saved), lk_a (not saved), nvram (not saved)"
        );
    }

    #[test]
    fn reports_each_image() {
        let root = tempfile::tempdir().unwrap();
        let t = table();
        let images = plan(&names(), &t, 0x800).unwrap();
        let attempt = Attempt::create(root.path(), "q25", time("2026-12-18T09:30:05Z")).unwrap();
        let mut steps = Vec::new();
        let mut d = disk();
        run(attempt, &mut d, &t, &images, &id(), &mut |s| steps.push(s)).unwrap();
        assert_eq!(d.reads, 3, "the table is not read again");
        let saved: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Saved { image } => Some(*image),
                Step::Reading { .. } => None,
            })
            .collect();
        assert_eq!(saved, [0, 1, 2, 3]);
        assert!(steps.contains(&Step::Reading {
            image: 3,
            done: 0x2000
        }));
    }

    #[test]
    fn never_writes_over_a_file() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("lk_a.img");
        fs::write(&file, b"mine").unwrap();
        let t = table();
        let image = &plan(&["lk_a".into()], &t, 0).unwrap()[0];
        let e = read_image(&mut disk(), &t, image, &file, &mut |_| {}).unwrap_err();
        assert!(e.to_string().ends_with("already exists"), "{e}");
        assert_eq!(fs::read(&file).unwrap(), b"mine");
    }
}
