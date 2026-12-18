// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! What the window shows, as the worker's events change it.

use std::path::PathBuf;
use std::time::Instant;

use marathon_flasher::gpt::Partition;
use marathon_flasher::mtk::brom::Identity;
use marathon_flasher::usb::Mode;

use crate::worker::Event;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Waiting,
    Connected(Mode),
    StartingAgent,
    /// The agent runs and takes commands.
    Ready,
    Reading,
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

/// The partitions being saved into DIR, one after another.
#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    pub dir: PathBuf,
    pub parts: Vec<Partition>,
    pub saved: usize,
    /// Bytes of the partition being read.
    pub done: u64,
}

impl Backup {
    pub fn finished(&self) -> bool {
        self.saved == self.parts.len()
    }

    pub fn current(&self) -> Option<&Partition> {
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
    /// The release the phone started after the install.
    pub started: Option<String>,
}

impl Model {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Connected(mode) => {
                *self = Self {
                    status: Status::Connected(mode),
                    backup: self.finished_backup(),
                    download: self.download.take(),
                    download_meter: self.download_meter.take(),
                    writing: self.writing.take(),
                    writing_meter: self.writing_meter.take(),
                    started: self.started.take(),
                    ..Self::default()
                };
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
            Event::Saved { .. } => {
                if let Some(b) = &mut self.backup {
                    b.saved += 1;
                    b.done = 0;
                    if b.finished() {
                        self.status = Status::Ready;
                        self.note = Some(Note::Saved {
                            path: b.dir.clone(),
                            bytes: b.total(),
                        });
                    }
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
                *self = Self {
                    note: self.note.take(),
                    backup: self.finished_backup(),
                    download: self.download.take(),
                    download_meter: self.download_meter.take(),
                    writing: self.writing.take(),
                    writing_meter: self.writing_meter.take(),
                    started: self.started.take(),
                    ..Self::default()
                };
            }
            Event::Failed(e) => {
                self.status = Status::Ended;
                self.note = Some(Note::Failed(e));
            }
            Event::Downloading(t) => {
                self.download_meter.get_or_insert_with(|| Meter::start(&t));
                self.download = Some(t);
            }
            Event::Writing(t) => {
                self.writing_meter.get_or_insert_with(|| Meter::start(&t));
                self.writing = Some(t);
            }
            Event::Started(release) => self.started = Some(release),
        }
    }

    fn finished_backup(&mut self) -> Option<Backup> {
        self.backup.take().filter(Backup::finished)
    }

    /// The partitions NAMES names, in that order, as far as the phone has
    /// them.
    pub fn named(&self, names: &[String]) -> Vec<Partition> {
        names
            .iter()
            .filter_map(|n| self.partitions.iter().find(|p| &p.name == n))
            .cloned()
            .collect()
    }

    /// A backup of PARTS into DIR was asked for; the worker reports each.
    pub fn start_backup(&mut self, dir: PathBuf, parts: Vec<Partition>) {
        self.status = Status::Reading;
        self.backup = Some(Backup {
            dir,
            parts,
            saved: 0,
            done: 0,
        });
        self.note = None;
    }

    pub fn can_back_up(&self) -> bool {
        self.status == Status::Ready
    }

    pub fn connected(&self) -> bool {
        matches!(
            self.status,
            Status::Connected(_) | Status::StartingAgent | Status::Ready | Status::Reading
        )
    }
}

/// Today's date as YYYYMMDD, in UTC.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = civil(i64::try_from(secs / 86_400).unwrap_or_default());
    format!("{y:04}{m:02}{d:02}")
}

/// The calendar date DAYS after 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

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
    fn a_session_reaches_ready() {
        let m = ready();
        assert_eq!(m.status, Status::Ready);
        assert_eq!(m.identity.as_ref().unwrap().hwcode, 0x1208);
        assert_eq!(m.partitions.len(), 1);
        assert!(m.can_back_up());
    }

    fn backing_up() -> Model {
        let mut m = ready();
        m.apply(Event::Partitions(vec![
            part("lk_a", 0x40_0000),
            part("lk_b", 0x40_0000),
        ]));
        let parts = m.named(&["lk_a".into(), "gpt".into(), "lk_b".into()]);
        assert_eq!(parts.len(), 2, "names the phone lacks are left out");
        m.start_backup("q25-20261217".into(), parts);
        m
    }

    #[test]
    fn a_backup_counts_partitions_then_names_its_folder() {
        let mut m = backing_up();
        assert!(!m.can_back_up());
        m.apply(Event::Progress {
            done: 0x10_0000,
            total: 0x40_0000,
        });
        let b = m.backup.as_ref().unwrap();
        assert_eq!(b.current().unwrap().name, "lk_a");
        assert!((b.fraction() - 0.125).abs() < f32::EPSILON);
        m.apply(Event::Saved {
            path: "lk_a.img".into(),
            bytes: 0x40_0000,
        });
        assert_eq!(m.backup.as_ref().unwrap().current().unwrap().name, "lk_b");
        assert_eq!(m.status, Status::Reading);
        m.apply(Event::Saved {
            path: "lk_b.img".into(),
            bytes: 0x40_0000,
        });
        assert!(m.can_back_up());
        assert_eq!(
            m.note,
            Some(Note::Saved {
                path: "q25-20261217".into(),
                bytes: 0x80_0000
            })
        );
    }

    #[test]
    fn a_finished_backup_outlives_the_phone_and_an_unfinished_one_does_not() {
        let mut m = backing_up();
        m.apply(Event::Failed("the phone went away".into()));
        m.apply(Event::Gone);
        assert_eq!(m.backup, None);

        let mut m = backing_up();
        for p in ["lk_a.img", "lk_b.img"] {
            m.apply(Event::Saved {
                path: p.into(),
                bytes: 0x40_0000,
            });
        }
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
        m.apply(Event::Writing(t(2)));
        m.apply(Event::Ended { restarted: true });
        m.apply(Event::Gone);
        m.apply(Event::Started("26121503".into()));
        m.apply(Event::Connected(Mode::Brom));
        assert!(m.download.is_some() && m.writing.is_some());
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

    #[test]
    fn dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_804), (2026, 12, 17));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }
}
