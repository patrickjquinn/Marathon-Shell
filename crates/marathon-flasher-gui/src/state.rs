// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! What the window shows, as the worker's events change it.

use std::path::PathBuf;

use marathon_flasher::device::Manifest;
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
    Saved {
        path: PathBuf,
        bytes: u64,
    },
    Restarted,
    /// Identified without an agent file: the partitions need one.
    NeedsAgent,
    Failed(String),
}

#[derive(Debug, Default)]
pub struct Model {
    pub status: Status,
    pub identity: Option<Identity>,
    pub partitions: Vec<Partition>,
    /// The partition being read, and how far.
    pub reading: Option<(String, u64, u64)>,
    pub note: Option<Note>,
}

impl Model {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Connected(mode) => {
                *self = Self {
                    status: Status::Connected(mode),
                    ..Self::default()
                };
            }
            Event::Identified(id) => self.identity = Some(id),
            Event::StartingAgent => self.status = Status::StartingAgent,
            Event::Partitions(parts) => {
                self.partitions = parts;
                self.status = Status::Ready;
            }
            Event::Progress { done, total } => {
                if let Some(r) = &mut self.reading {
                    (r.1, r.2) = (done, total);
                }
            }
            Event::Saved { path, bytes } => {
                self.reading = None;
                self.status = Status::Ready;
                self.note = Some(Note::Saved { path, bytes });
            }
            Event::Ended { restarted } => {
                self.status = Status::Ended;
                self.reading = None;
                if restarted {
                    self.note = Some(Note::Restarted);
                } else if self.note.is_none() {
                    self.note = Some(Note::NeedsAgent);
                }
            }
            Event::Gone => {
                *self = Self {
                    note: self.note.take(),
                    ..Self::default()
                };
            }
            Event::Failed(e) => {
                self.status = Status::Ended;
                self.reading = None;
                self.note = Some(Note::Failed(e));
            }
        }
    }

    /// A backup was asked for; the worker reports its progress.
    pub fn start_reading(&mut self, p: &Partition) {
        self.status = Status::Reading;
        self.reading = Some((p.name.clone(), 0, p.size));
        self.note = None;
    }

    pub fn can_back_up(&self) -> bool {
        self.status == Status::Ready
    }

    /// How far the current read is, 0 to 1.
    pub fn fraction(&self) -> Option<f32> {
        self.reading.as_ref().map(|&(_, done, total)| {
            #[allow(clippy::cast_precision_loss, reason = "a bar's width")]
            if total == 0 {
                0.0
            } else {
                (done as f32 / total as f32).min(1.0)
            }
        })
    }
}

/// The manifest that installs the chip with HWCODE.
pub fn manifest_for(manifests: &[Manifest], hwcode: u16) -> Option<usize> {
    manifests
        .iter()
        .position(|m| m.install.hwcode == Some(hwcode))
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

    #[test]
    fn a_backup_shows_progress_then_its_file() {
        let mut m = ready();
        let p = m.partitions[0].clone();
        m.start_reading(&p);
        assert!(!m.can_back_up());
        assert_eq!(m.fraction(), Some(0.0));
        m.apply(Event::Progress {
            done: 0x10_0000,
            total: 0x40_0000,
        });
        assert_eq!(m.fraction(), Some(0.25));
        m.apply(Event::Saved {
            path: "lk_a.bin".into(),
            bytes: 0x40_0000,
        });
        assert_eq!(m.fraction(), None);
        assert!(m.can_back_up());
        assert!(matches!(m.note, Some(Note::Saved { .. })));
    }

    #[test]
    fn a_failure_ends_the_session_and_keeps_what_was_learnt() {
        let mut m = ready();
        m.start_reading(&m.partitions[0].clone());
        m.apply(Event::Failed("the phone went away".into()));
        assert_eq!(m.status, Status::Ended);
        assert_eq!(m.reading, None);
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
    fn finds_the_q25_by_its_chip() {
        let manifests = marathon_flasher::device::manifests().unwrap();
        let i = manifest_for(&manifests, 0x1208).unwrap();
        assert_eq!(manifests[i].id, "zinwa-q25");
        assert_eq!(manifest_for(&manifests, 0xffff), None);
    }
}
