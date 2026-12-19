// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! What the window shows, as the worker's events change it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use marathon_flash::backup::Image;
use marathon_flash::gpt::Partition;
use marathon_flash::image::Plan;
use marathon_flash::mtk::brom::Identity;
use marathon_flash::release::Files;
use marathon_flash::usb::{FirstStart, Mode};

use crate::worker::{Event, Written};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Waiting,
    Connected(Mode),
    StartingAgent,
    /// The agent runs and takes commands.
    Ready,
    Reading,
    /// Installing or restoring.
    Writing,
    /// The session is over; the phone has to leave the bus before the next.
    Ended,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// The whole backup is in PATH.
    Saved {
        path: PathBuf,
        bytes: u64,
    },
    Restarted,
    /// Identified without an agent file: the partitions need one.
    NeedsAgent,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Install,
    Restore,
}

/// The images being saved into DIR, one after another.
#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    pub dir: PathBuf,
    /// Empty until the core has planned the backup.
    pub parts: Vec<Image>,
    pub saved: usize,
    /// Bytes of the image being read.
    pub done: u64,
    /// The core checked every image and gave DIR its final name.
    pub verified: bool,
}

impl Backup {
    pub fn finished(&self) -> bool {
        self.verified
    }

    pub fn current(&self) -> Option<&Image> {
        self.parts.get(self.saved)
    }

    pub fn total(&self) -> u64 {
        self.parts.iter().map(|p| p.size).sum()
    }

    pub fn bytes_done(&self) -> u64 {
        self.parts[..self.saved].iter().map(|p| p.size).sum::<u64>() + self.done
    }

    /// How far the whole backup is, 0 to 1.
    pub fn fraction(&self) -> f32 {
        let total = self.total();
        #[allow(clippy::cast_precision_loss, reason = "a bar's width")]
        if total == 0 {
            1.0
        } else {
            (self.bytes_done() as f32 / total as f32).min(1.0)
        }
    }
}

/// A release on its way: to this computer, or onto the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    pub release: String,
    pub done: u64,
    pub total: u64,
}

/// When a transfer was first seen, and how far it was then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meter {
    pub since: Instant,
    pub from: u64,
}

impl Meter {
    fn start(t: &Transfer) -> Self {
        Self {
            since: Instant::now(),
            from: t.done,
        }
    }

    /// Bytes a second and seconds left, once there is a second to go on.
    pub fn pace(&self, t: &Transfer) -> Option<(f64, u64)> {
        let secs = self.since.elapsed().as_secs_f64();
        #[allow(clippy::cast_precision_loss, reason = "a rate")]
        let rate = t.done.saturating_sub(self.from) as f64 / secs;
        if secs < 1. || rate <= 0. {
            return None;
        }
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "whole seconds"
        )]
        let left = (t.total.saturating_sub(t.done) as f64 / rate).ceil() as u64;
        Some((rate, left))
    }
}

impl Transfer {
    pub fn finished(&self) -> bool {
        self.done >= self.total
    }

    /// 0 to 1.
    pub fn fraction(&self) -> f32 {
        #[allow(clippy::cast_precision_loss, reason = "a bar's width")]
        if self.total == 0 {
            0.0
        } else {
            (self.done as f32 / self.total as f32).min(1.0)
        }
    }
}

#[derive(Debug, Default)]
pub struct Model {
    pub status: Status,
    pub identity: Option<Identity>,
    pub partitions: Vec<Partition>,
    /// The last backup; a finished one outlives the session.
    pub backup: Option<Backup>,
    pub note: Option<Note>,
    pub download: Option<Transfer>,
    pub download_meter: Option<Meter>,
    pub writing: Option<Transfer>,
    pub writing_meter: Option<Meter>,
    /// The release the phone started after the install, and how far its
    /// first start is.
    pub started: Option<String>,
    pub stage: Option<FirstStart>,
    /// The phone's own modem software, once checked: each slot's reason
    /// it can't give Marathon its copy, or none when one slot can.
    pub stock: Option<Vec<String>>,
    /// The release's files downloaded and checked so far, and their sizes.
    pub checked: Vec<(String, u64)>,
    /// The release, checked and read through.
    pub prepared: Option<Arc<(Files, Plan)>>,
    pub download_failed: Option<String>,
    /// The download failed because the release's signature is missing or bad.
    pub unsigned: bool,
    /// The install or restore under way, across sessions.
    pub job: Option<Kind>,
    /// Each partition the job has reached, in order.
    pub written: Vec<(String, Written)>,
    /// The partition the last session wrote; the phone has to come back
    /// in download mode for the next.
    pub between: Option<String>,
    /// Every write of the job is done and read back.
    pub finished: bool,
}

impl Model {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Connected(mode) => {
                self.next_session();
                self.status = Status::Connected(mode);
                self.note = None;
            }
            Event::Identified(id) => self.identity = Some(id),
            Event::StartingAgent => self.status = Status::StartingAgent,
            Event::Partitions(parts) => {
                self.partitions = parts;
                self.status = Status::Ready;
            }
            Event::Progress { done, .. } => {
                if let Some(b) = &mut self.backup {
                    b.done = done;
                }
            }
            Event::BackupStarted { dir, images } => {
                self.backup = Some(Backup {
                    dir,
                    parts: images,
                    saved: 0,
                    done: 0,
                    verified: false,
                });
            }
            Event::Saved => {
                if let Some(b) = &mut self.backup {
                    b.saved += 1;
                    b.done = 0;
                }
            }
            Event::BackedUp { dir } => {
                if let Some(b) = &mut self.backup {
                    b.dir.clone_from(&dir);
                    b.verified = true;
                    self.status = Status::Ready;
                    self.note = Some(Note::Saved {
                        path: dir,
                        bytes: b.total(),
                    });
                }
            }
            Event::Ended { restarted } => {
                self.status = Status::Ended;
                if restarted {
                    self.note = Some(Note::Restarted);
                } else if self.note.is_none() {
                    self.note = Some(Note::NeedsAgent);
                }
            }
            Event::Gone => {
                self.next_session();
                self.status = Status::Waiting;
            }
            Event::Failed(e) => {
                self.status = Status::Ended;
                self.note = Some(Note::Failed(e));
                self.writing = None;
            }
            Event::Downloading(t) => {
                self.download_meter.get_or_insert_with(|| Meter::start(&t));
                self.download = Some(t);
            }
            Event::Started { release, stage } => {
                self.started = Some(release);
                self.stage = Some(stage);
            }
            Event::Release { version, size } => {
                self.download = Some(Transfer {
                    release: version,
                    done: 0,
                    total: size,
                });
                self.download_failed = None;
                self.unsigned = false;
            }
            Event::Checked(f, size) => self.checked.push((f, size)),
            Event::Prepared(p) => self.prepared = Some(p),
            Event::DownloadFailed(e) => self.download_failed = Some(e),
            Event::Unsigned(e) => {
                self.download_failed = Some(e);
                self.unsigned = true;
            }
            Event::Partition { name, state } => self.written(name, state),
            Event::Stock(problems) => self.stock = Some(problems),
            Event::NextSession(name) => self.between = Some(name),
            Event::Refused(e) => {
                self.job = None;
                self.between = None;
                self.note = Some(Note::Failed(e));
            }
            Event::Finished => {
                self.finished = true;
                self.between = None;
            }
        }
    }

    /// What the next session starts from: what the phone said about
    /// itself goes, the job and the files stay.
    fn next_session(&mut self) {
        self.identity = None;
        self.partitions.clear();
        if self.job.is_none() {
            self.stock = None;
        }
        self.backup = self
            .backup
            .take()
            .filter(|b| b.finished() || self.job.is_some());
    }

    fn written(&mut self, name: String, state: Written) {
        self.status = Status::Writing;
        self.between = None;
        if let Written::Writing { done, total } = state {
            let t = Transfer {
                release: name.clone(),
                done,
                total,
            };
            if self.writing.as_ref().is_none_or(|w| w.release != name) {
                self.writing_meter = Some(Meter::start(&t));
            }
            self.writing = Some(t);
        } else {
            self.writing = None;
        }
        match self.written.iter_mut().find(|(n, _)| *n == name) {
            Some((_, s)) => *s = state,
            None => self.written.push((name, state)),
        }
    }

    pub fn state_of(&self, name: &str) -> Option<Written> {
        self.written
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, w)| *w)
    }

    /// Installing or restoring was asked for and confirmed.
    pub fn start_job(&mut self, kind: Kind) {
        self.job = Some(kind);
        self.written.clear();
        self.between = None;
        self.finished = false;
        self.writing = None;
        self.writing_meter = None;
        self.started = None;
        self.stage = None;
        self.note = None;
    }

    /// A backup into a new folder in ROOT was asked for; the worker reports
    /// its plan, each image, then whether it checked out.
    pub fn start_backup(&mut self, root: PathBuf) {
        self.status = Status::Reading;
        self.backup = Some(Backup {
            dir: root,
            parts: Vec::new(),
            saved: 0,
            done: 0,
            verified: false,
        });
        self.note = None;
    }

    pub fn can_back_up(&self) -> bool {
        self.status == Status::Ready
    }

    pub fn connected(&self) -> bool {
        matches!(
            self.status,
            Status::Connected(_)
                | Status::StartingAgent
                | Status::Ready
                | Status::Reading
                | Status::Writing
        )
    }

    /// Ready to install: the release checked and the phone's agent running.
    pub fn can_install(&self) -> bool {
        self.prepared.is_some() && self.status == Status::Ready && self.job.is_none()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use marathon_flash::backup::Region;

    use super::*;

    fn part(name: &str, size: u64) -> Partition {
        Partition {
            name: name.into(),
            offset: 0x8000,
            size,
        }
    }

    fn ready() -> Model {
        let mut m = Model::default();
        m.apply(Event::Connected(Mode::Preloader));
        m.apply(Event::Identified(Identity {
            hwcode: 0x1208,
            ..Identity::default()
        }));
        m.apply(Event::StartingAgent);
        m.apply(Event::Partitions(vec![part("lk_a", 0x40_0000)]));
        m
    }

    #[test]
    fn starts_waiting() {
        assert_eq!(Model::default().status, Status::Waiting);
        assert!(!Model::default().can_back_up());
    }

    #[test]
    fn a_release_without_a_good_signature_fails_until_tried_again() {
        let mut m = Model::default();
        let release = || Event::Release {
            version: "1".into(),
            size: 1,
        };
        m.apply(release());
        m.apply(Event::Unsigned("not signed".into()));
        assert!(m.unsigned);
        assert_eq!(m.download_failed.as_deref(), Some("not signed"));
        m.apply(release());
        assert!(!m.unsigned && m.download_failed.is_none());
    }

    #[test]
    fn a_session_reaches_ready() {
        let m = ready();
        assert_eq!(m.status, Status::Ready);
        assert_eq!(m.identity.as_ref().unwrap().hwcode, 0x1208);
        assert_eq!(m.partitions.len(), 1);
        assert!(m.can_back_up());
    }

    fn image(name: &str, size: u64) -> Image {
        Image {
            name: name.into(),
            size,
            region: Region::Table,
        }
    }

    fn backing_up() -> Model {
        let mut m = ready();
        m.start_backup("backups".into());
        m.apply(Event::BackupStarted {
            dir: "backups/q25-20261217-093005.incomplete".into(),
            images: vec![image("lk_a", 0x40_0000), image("lk_b", 0x40_0000)],
        });
        m
    }

    fn save_both(m: &mut Model) {
        m.apply(Event::Saved);
        m.apply(Event::Saved);
    }

    #[test]
    fn a_backup_counts_images_then_is_backed_up_only_once_verified() {
        let mut m = backing_up();
        assert!(!m.can_back_up());
        m.apply(Event::Progress {
            done: 0x10_0000,
            total: 0x40_0000,
        });
        let b = m.backup.as_ref().unwrap();
        assert_eq!(b.current().unwrap().name, "lk_a");
        assert!((b.fraction() - 0.125).abs() < f32::EPSILON);
        m.apply(Event::Saved);
        assert_eq!(m.backup.as_ref().unwrap().current().unwrap().name, "lk_b");
        m.apply(Event::Saved);
        let b = m.backup.as_ref().unwrap();
        assert!(
            b.current().is_none() && !b.finished(),
            "saved is not verified"
        );
        assert_eq!(m.status, Status::Reading);
        assert_eq!(m.note, None);
        m.apply(Event::BackedUp {
            dir: "backups/q25-20261217-093005".into(),
        });
        assert!(m.backup.as_ref().unwrap().finished());
        assert!(m.can_back_up());
        assert_eq!(
            m.note,
            Some(Note::Saved {
                path: "backups/q25-20261217-093005".into(),
                bytes: 0x80_0000
            })
        );
    }

    #[test]
    fn a_backup_that_fails_its_check_is_not_backed_up() {
        let mut m = backing_up();
        save_both(&mut m);
        m.apply(Event::Failed(
            "the backup failed its check: lk_b (damaged)".into(),
        ));
        assert!(!m.backup.as_ref().unwrap().finished());
        assert!(matches!(m.note, Some(Note::Failed(_))));
        m.apply(Event::Gone);
        assert_eq!(m.backup, None);
    }

    #[test]
    fn a_backup_refused_up_front_keeps_its_reason() {
        let mut m = ready();
        m.start_backup("backups".into());
        m.apply(Event::Failed(
            "the phone has no preloader; nothing was read".into(),
        ));
        let b = m.backup.as_ref().unwrap();
        assert!(b.parts.is_empty() && !b.finished());
        assert_eq!(m.status, Status::Ended);
    }

    #[test]
    fn a_finished_backup_outlives_the_phone_and_an_unfinished_one_does_not() {
        let mut m = backing_up();
        m.apply(Event::Failed("the phone went away".into()));
        m.apply(Event::Gone);
        assert_eq!(m.backup, None);

        let mut m = backing_up();
        save_both(&mut m);
        m.apply(Event::BackedUp {
            dir: "backups/q25-20261217-093005".into(),
        });
        m.apply(Event::Ended { restarted: true });
        m.apply(Event::Gone);
        m.apply(Event::Connected(Mode::Brom));
        assert!(m.backup.as_ref().unwrap().finished());
    }

    #[test]
    fn a_failure_ends_the_session_and_keeps_what_was_learnt() {
        let mut m = backing_up();
        m.apply(Event::Failed("the phone went away".into()));
        assert_eq!(m.status, Status::Ended);
        assert!(m.identity.is_some());
        assert_eq!(m.note, Some(Note::Failed("the phone went away".into())));
    }

    #[test]
    fn identified_without_an_agent_asks_for_one() {
        let mut m = Model::default();
        m.apply(Event::Connected(Mode::Brom));
        m.apply(Event::Identified(Identity::default()));
        m.apply(Event::Ended { restarted: false });
        assert_eq!(m.note, Some(Note::NeedsAgent));
    }

    #[test]
    fn a_new_phone_clears_the_last() {
        let mut m = ready();
        m.apply(Event::Ended { restarted: true });
        m.apply(Event::Connected(Mode::Brom));
        assert_eq!(m.status, Status::Connected(Mode::Brom));
        assert!(m.identity.is_none() && m.partitions.is_empty() && m.note.is_none());
    }

    #[test]
    fn waits_again_once_the_phone_has_gone_and_keeps_the_last_note() {
        let mut m = ready();
        m.apply(Event::Ended { restarted: true });
        m.apply(Event::Gone);
        assert_eq!(m.status, Status::Waiting);
        assert!(m.identity.is_none() && m.partitions.is_empty());
        assert_eq!(m.note, Some(Note::Restarted));
    }

    #[test]
    fn a_release_is_downloaded_written_then_started_and_outlives_the_phone() {
        let t = |done| Transfer {
            release: "26121503".into(),
            done,
            total: 4,
        };
        let mut m = ready();
        m.apply(Event::Downloading(t(1)));
        assert!((m.download.as_ref().unwrap().fraction() - 0.25).abs() < f32::EPSILON);
        m.apply(Event::Downloading(t(4)));
        assert!(m.download.as_ref().unwrap().finished());
        m.start_job(Kind::Install);
        let part = |name: &str, state| Event::Partition {
            name: name.into(),
            state,
        };
        m.apply(part("lk_a", Written::Writing { done: 2, total: 4 }));
        assert_eq!(m.status, Status::Writing);
        assert_eq!(m.writing.as_ref().unwrap().release, "lk_a");
        m.apply(part("lk_a", Written::Verified));
        assert!(m.writing.is_none());
        m.apply(Event::NextSession("lk_a".into()));
        m.apply(Event::Ended { restarted: true });
        m.apply(Event::Gone);
        m.apply(Event::Connected(Mode::Preloader));
        assert_eq!(m.between.as_deref(), Some("lk_a"), "until the next write");
        m.apply(part("lk_a", Written::Holds));
        m.apply(part("lk_b", Written::Verified));
        m.apply(part("userdata", Written::Verified));
        m.apply(Event::Finished);
        m.apply(Event::Ended { restarted: true });
        m.apply(Event::Gone);
        m.apply(Event::Started {
            release: "26121503".into(),
            stage: FirstStart::Started,
        });
        assert_eq!(m.stage, Some(FirstStart::Started));
        m.apply(Event::Started {
            release: "26121503".into(),
            stage: FirstStart::Ready,
        });
        assert_eq!(m.stage, Some(FirstStart::Ready));
        assert!(m.finished && m.between.is_none());
        assert_eq!(m.state_of("lk_a"), Some(Written::Holds));
        assert_eq!(m.written.len(), 3);
        assert!(m.download.is_some());
        assert_eq!(m.started.as_deref(), Some("26121503"));
    }

    #[test]
    fn a_meter_waits_a_second_then_tells_the_pace() {
        let t = |done| Transfer {
            release: String::new(),
            done,
            total: 1000,
        };
        let m = Meter::start(&t(100));
        assert_eq!(m.pace(&t(200)), None, "under a second");
        let m = Meter {
            since: Instant::now()
                .checked_sub(std::time::Duration::from_secs(10))
                .unwrap(),
            from: 100,
        };
        let (rate, left) = m.pace(&t(600)).unwrap();
        assert!((rate - 50.).abs() < 1.);
        assert!((8..=9).contains(&left), "400 bytes at 50 a second");
        assert_eq!(m.pace(&t(100)), None, "nothing moved");
    }
}
