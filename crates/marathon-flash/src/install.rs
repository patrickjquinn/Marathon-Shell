// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Installing Marathon on a MediaTek phone, and putting Android back, one
//! session at a time. Each session first checks what the phone already
//! holds, so a cut cable or a phone that stops answering costs only the
//! write it was on: the next session reads it back and carries on.
//!
//! The order keeps the phone safe: U-Boot goes into both lk slots before
//! userdata, so Android can never start on Marathon's storage, and userdata
//! is written only once both slots read back as written.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::backup::{self, Attempt, Image, Reader};
use crate::device::{Install, Splice};
use crate::image::{self, Disk, Extent, Plan};
use crate::lk;
use crate::mtk::brom::Identity;
use crate::mtk::xml::{Area, Da};
use crate::release::Files;
use crate::usb::{hex, Pipe};
use crate::{read, stock, Error, Table};

/// The head of userdata a restore wipes, so that Android sets it up again.
const WIPE_HEAD: u64 = 64 << 20;
const SAMPLE: u64 = 64 << 10;
const PIECE: u64 = 1 << 20;
/// The partition the system image goes to.
pub const SYSTEM: &str = "userdata";

/// The phone's storage, as the download agent reads and writes it.
pub trait Phone: Reader {
    fn write_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        src: &mut dyn Read,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), Error>;
}

impl<P: Pipe> Phone for Da<P> {
    fn write_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        src: &mut dyn Read,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), Error> {
        Da::write_flash(self, area, offset, len, src, progress)
    }
}

/// What a session reports as it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// No finished backup of this phone yet: one starts into DIR.
    BackupStarted {
        dir: PathBuf,
        images: Vec<Image>,
    },
    Backup(backup::Step),
    /// The backup in DIR is finished and checked.
    BackedUp(PathBuf),
    /// The phone's own modem software was checked: each slot's reason it
    /// can't give Marathon its copy, or none when one slot can.
    Stock(Vec<String>),
    /// PARTITION already holds what it should.
    Holds(String),
    Writing {
        partition: String,
        done: u64,
        total: u64,
    },
    /// PARTITION was written and read back as written.
    Verified(String),
}

/// How a session ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// PARTITION was written; the phone takes its next write in a new
    /// session.
    Next(String),
    /// Every partition holds what it should.
    Done,
}

/// The phone, the device it is and where its backups go.
pub struct Target<'a> {
    pub install: &'a Install,
    /// The backup folders' prefix, e.g. "q25".
    pub tag: &'a str,
    pub backups: &'a Path,
}

/// What was last written to the system partition, so that the next session
/// can tell it is there.
#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    /// The image's SHA-256.
    image: Option<String>,
    sample: Vec<Sample>,
    /// The phone's own modem software was checked, and found or allowed
    /// to be missing.
    #[serde(default)]
    stock_checked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Sample {
    offset: u64,
    len: u64,
    sha256: String,
}

impl Target<'_> {
    fn state_path(&self, meid: &str) -> PathBuf {
        self.backups
            .join(format!(".{}-{meid}.install.toml", self.tag))
    }
}

fn load_state(path: &Path) -> State {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, state: &State) -> Result<(), Error> {
    let at = |source| Error::File {
        path: path.into(),
        source,
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(at)?;
    }
    let text =
        toml::to_string(state).map_err(|e| Error::Protocol(format!("the install state: {e}")))?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(at)?;
    fs::rename(&tmp, path).map_err(at)
}

fn meid(id: &Identity) -> Result<String, Error> {
    id.meid.as_deref().map(hex).ok_or_else(|| {
        Error::Refused(
            "the phone gave no ME ID, so its backup cannot be told from another phone's".into(),
        )
    })
}

enum Payload {
    Bytes(Vec<u8>),
    System { image: PathBuf, plan: Plan },
}

struct Write {
    partition: String,
    payload: Payload,
}

/// Checks that the phone is the device T installs and has room for the
/// system image of NEED bytes.
fn check(t: &Target, table: &Table, id: &Identity, need: u64) -> Result<(), Error> {
    if t.install.hwcode.is_some_and(|c| c != id.hwcode) {
        return Err(Error::Refused(format!(
            "this phone's chip is {:#06x}, not the {:#06x} of the phone it was meant for",
            id.hwcode,
            t.install.hwcode.unwrap_or_default()
        )));
    }
    for w in &t.install.write {
        let Some(p) = table.get(&w.partition) else {
            return Err(Error::Refused(format!(
                "the phone has no {} partition; is it the right phone?",
                w.partition
            )));
        };
        if w.splice == Some(Splice::Lk) && p.size != lk::LK_SIZE {
            return Err(Error::Refused(format!(
                "{} is not 4 MiB; is it the right phone?",
                w.partition
            )));
        }
    }
    if table.get(SYSTEM).is_some_and(|p| need > p.size) {
        return Err(Error::Refused(
            "the image is bigger than the phone's userdata partition".into(),
        ));
    }
    Ok(())
}

/// The newest finished backup of the phone, or a new one.
fn backup_dir<P: Phone>(
    phone: &mut P,
    t: &Target,
    table: &Table,
    id: &Identity,
    boot: u64,
    on: &mut dyn FnMut(Step),
) -> Result<PathBuf, Error> {
    if let Some(dir) = backup::find(t.backups, t.tag, &meid(id)?, |_| true) {
        return Ok(dir);
    }
    let images = backup::plan(&t.install.backup, table, boot)?;
    let attempt = Attempt::create(t.backups, t.tag, jiff::Timestamp::now())?;
    on(Step::BackupStarted {
        dir: attempt.dir().into(),
        images: images.clone(),
    });
    let dir = backup::run(attempt, phone, table, &images, id, &mut |s| {
        on(Step::Backup(s));
    })?;
    on(Step::BackedUp(dir.clone()));
    Ok(dir)
}

/// One session of installing FILES, whose system image is PLAN: backs the
/// phone up first if it has no finished backup, checks the phone's own
/// modem software once, then makes the next writes. BOOT is the size of
/// the phone's first boot area. When neither slot holds the modem
/// software, ACCEPT is asked whether to install anyway; no refuses the
/// install before anything is written.
#[allow(clippy::too_many_arguments, reason = "one session's inputs")]
pub fn install<P: Phone>(
    phone: &mut P,
    t: &Target,
    table: &Table,
    id: &Identity,
    boot: u64,
    files: &Files,
    plan: &Plan,
    accept: &mut dyn FnMut(&[String]) -> bool,
    on: &mut dyn FnMut(Step),
) -> Result<Outcome, Error> {
    check(t, table, id, plan.size)?;
    let state = t.state_path(&meid(id)?);
    let dir = backup_dir(phone, t, table, id, boot, on)?;
    if t.install.check_stock && !load_state(&state).stock_checked {
        let problems = stock::problems(phone, table)?;
        on(Step::Stock(problems.clone()));
        if !problems.is_empty() && !accept(&problems) {
            return Err(Error::Refused(
                "nothing was changed. Put Android back with its own firmware, then install again"
                    .into(),
            ));
        }
        save_state(
            &state,
            &State {
                stock_checked: true,
                ..load_state(&state)
            },
        )?;
    }
    let mut writes = Vec::new();
    for w in &t.install.write {
        let file = files
            .get(&w.file)
            .ok_or_else(|| Error::Refused(format!("the release has no {}", w.file)))?;
        let payload = if w.partition == SYSTEM {
            Payload::System {
                image: file.into(),
                plan: plan.clone(),
            }
        } else {
            let data = fs::read(file).map_err(|source| Error::File {
                path: file.into(),
                source,
            })?;
            match w.splice {
                Some(Splice::Lk) => {
                    Payload::Bytes(lk::splice(&backup::load(&dir, "lk_a")?, &data)?)
                }
                None => Payload::Bytes(data),
            }
        };
        writes.push(Write {
            partition: w.partition.clone(),
            payload,
        });
    }
    run(phone, t, table, &writes, &state, on)
}

/// One session of putting Android back from the newest backup of the phone
/// that holds its own bootloader: wipes the head of userdata, then writes
/// each lk slot back.
pub fn restore<P: Phone>(
    phone: &mut P,
    t: &Target,
    table: &Table,
    id: &Identity,
    on: &mut dyn FnMut(Step),
) -> Result<Outcome, Error> {
    check(t, table, id, 0)?;
    let meid = meid(id)?;
    let stock =
        |d: &Path| backup::load(d, "lk_a").is_ok_and(|lk| lk::is_marathon(&lk).is_ok_and(|m| !m));
    let dir = backup::find(t.backups, t.tag, &meid, stock).ok_or_else(|| {
        Error::Refused(format!(
            "there is no backup of this phone with its own bootloader in {}",
            t.backups.display()
        ))
    })?;
    if backup::load(&dir, "gpt")? != table.raw {
        return Err(Error::Refused(format!(
            "the partitions in {} are not the ones on this phone",
            dir.display()
        )));
    }
    let state = t.state_path(&meid);
    save_state(&state, &State::default())?;
    let wipe = table.get(SYSTEM).map_or(0, |p| p.size.min(WIPE_HEAD));
    let mut writes = vec![Write {
        partition: SYSTEM.into(),
        payload: Payload::Bytes(vec![0; usize::try_from(wipe)?]),
    }];
    for w in t
        .install
        .write
        .iter()
        .filter(|w| w.splice == Some(Splice::Lk))
    {
        writes.push(Write {
            partition: w.partition.clone(),
            payload: Payload::Bytes(backup::load(&dir, &w.partition)?),
        });
    }
    run(phone, t, table, &writes, &state, on)
}

fn run<P: Phone>(
    phone: &mut P,
    t: &Target,
    table: &Table,
    writes: &[Write],
    state: &Path,
    on: &mut dyn FnMut(Step),
) -> Result<Outcome, Error> {
    let per = t.install.writes_per_session.unwrap_or(writes.len()).max(1);
    let mut written: Vec<&str> = Vec::new();
    for w in writes {
        let offset = table
            .get(&w.partition)
            .ok_or_else(|| Error::Refused(format!("the phone has no {}", w.partition)))?
            .offset;
        if holds(phone, offset, w, state)? {
            on(Step::Holds(w.partition.clone()));
            continue;
        }
        if written.len() >= per {
            return Ok(Outcome::Next(
                written.last().copied().unwrap_or_default().into(),
            ));
        }
        let progress = &mut |done, total| {
            on(Step::Writing {
                partition: w.partition.clone(),
                done,
                total,
            });
        };
        match &w.payload {
            Payload::Bytes(data) => {
                let len = data.len() as u64;
                phone.write_flash(Area::User, offset, len, &mut &data[..], &mut |d| {
                    progress(d, len);
                })?;
            }
            Payload::System { image, plan } => {
                write_system(phone, offset, image, plan, state, progress)?;
            }
        }
        if !holds(phone, offset, w, state)? {
            return Err(Error::Protocol(format!(
                "{} did not read back as written; connect the phone again to write it again",
                w.partition
            )));
        }
        on(Step::Verified(w.partition.clone()));
        written.push(&w.partition);
    }
    Ok(Outcome::Done)
}

fn holds<P: Phone>(phone: &mut P, offset: u64, w: &Write, state: &Path) -> Result<bool, Error> {
    match &w.payload {
        Payload::Bytes(data) => Ok(read(phone, Area::User, offset, data.len() as u64)? == *data),
        Payload::System { plan, .. } => {
            let s = load_state(state);
            if s.image.as_deref() != Some(&plan.sha256) || s.sample.is_empty() {
                return Ok(false);
            }
            for x in &s.sample {
                let got = read(phone, Area::User, offset + x.offset, x.len)?;
                if hex(&Sha256::digest(&got)) != x.sha256 {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }
}

/// Where to read the system image back: the nested GPT, the end of the
/// last data and a spread of the data between.
fn samples(extents: &[Extent]) -> Vec<(u64, u64)> {
    let (Some(first), Some(last)) = (extents.first(), extents.last()) else {
        return Vec::new();
    };
    let mut picks = vec![
        (first.start, first.len.min(PIECE)),
        (last.end() - last.len.min(SAMPLE), last.len.min(SAMPLE)),
    ];
    let middle = &extents[1..extents.len().saturating_sub(1).max(1)];
    let step = (middle.len() / 6).max(1);
    picks.extend(
        middle
            .iter()
            .step_by(step)
            .take(6)
            .map(|e| (e.start, e.len.min(SAMPLE))),
    );
    picks.sort_unstable();
    picks.dedup();
    picks
}

/// The bytes passing through, hashed where they fall in the samples.
struct Capture<R> {
    inner: R,
    pos: u64,
    windows: Vec<(u64, u64, Sha256)>,
}

impl<R: Read> Read for Capture<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let end = self.pos + n as u64;
        for (start, len, hash) in &mut self.windows {
            let (lo, hi) = ((*start).max(self.pos), (*start + *len).min(end));
            if lo < hi {
                #[allow(clippy::cast_possible_truncation, reason = "within BUF")]
                hash.update(&buf[(lo - self.pos) as usize..(hi - self.pos) as usize]);
            }
        }
        self.pos = end;
        Ok(n)
    }
}

/// The image as one write from its first data to the end of its last, the
/// gaps zeroed. The state is saved however the write ends: a sample the
/// write never reached does not match, so the next session writes it again.
fn write_system<P: Phone>(
    phone: &mut P,
    offset: u64,
    image: &Path,
    plan: &Plan,
    state: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), Error> {
    let stock_checked = load_state(state).stock_checked;
    save_state(
        state,
        &State {
            stock_checked,
            ..State::default()
        },
    )?;
    let span = plan.span();
    let mut src = Capture {
        inner: Disk::open(image, span)?,
        pos: span.start,
        windows: samples(&plan.extents)
            .into_iter()
            .map(|(s, l)| (s, l, Sha256::new()))
            .collect(),
    };
    let result = phone.write_flash(
        Area::User,
        offset + span.start,
        span.len,
        &mut src,
        &mut |d| {
            progress(d, span.len);
        },
    );
    let sample = src
        .windows
        .into_iter()
        .map(|(offset, len, h)| Sample {
            offset,
            len,
            sha256: hex(&h.finalize()),
        })
        .collect();
    save_state(
        state,
        &State {
            image: Some(plan.sha256.clone()),
            sample,
            stock_checked,
        },
    )?;
    result
}

/// The system image in FILES, read once to learn its layout and check it.
pub fn scan(install: &Install, files: &Files) -> Result<(PathBuf, Plan), Error> {
    let w = install
        .write
        .iter()
        .find(|w| w.partition == SYSTEM)
        .ok_or_else(|| Error::Protocol("this device writes no system image".into()))?;
    let path = files
        .get(&w.file)
        .ok_or_else(|| Error::Protocol(format!("the release has no {}", w.file)))?;
    let plan = image::scan(path, files.decompressed.get(path).map(String::as_str))?;
    Ok((path.into(), plan))
}

#[cfg(test)]
mod tests;
