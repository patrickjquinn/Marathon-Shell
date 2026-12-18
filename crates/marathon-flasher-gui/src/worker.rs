// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The USB and protocol work, on its own thread: waits for a phone, identifies
//! it, starts the download agent, reads the partition table, then takes
//! commands until the phone restarts or leaves.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _, Result};
use async_channel::{Receiver, Sender};
use marathon_flasher::gpt::Partition;
use marathon_flasher::mtk::brom::{Brom, Identity};
use marathon_flasher::mtk::loader::Loader;
use marathon_flasher::mtk::xml::{Area, Da};
use marathon_flasher::usb::{self, Mode, UsbPipe};

use crate::state::Transfer;

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connected(Mode),
    Identified(Identity),
    StartingAgent,
    Partitions(Vec<Partition>),
    Progress {
        done: u64,
        total: u64,
    },
    Saved {
        path: PathBuf,
        bytes: u64,
    },
    /// The session is over; RESTARTED when the phone was told to restart.
    Ended {
        restarted: bool,
    },
    /// The phone has left the bus; the next session can start.
    Gone,
    Failed(String),
    /// How far the release download is.
    #[cfg_attr(not(test), expect(dead_code, reason = "the core cannot download yet"))]
    Downloading(Transfer),
    /// How far writing the phone is.
    #[cfg_attr(not(test), expect(dead_code, reason = "the core cannot write yet"))]
    Writing(Transfer),
    /// The phone started the release it was given.
    #[cfg_attr(not(test), expect(dead_code, reason = "the core cannot write yet"))]
    Started(String),
}

#[derive(Debug)]
pub enum Command {
    /// The download agent file for the next session.
    Agent(PathBuf),
    Backup {
        partition: Partition,
        path: PathBuf,
    },
    Restart,
}

pub fn spawn(agent: Option<PathBuf>) -> (Sender<Command>, Receiver<Event>) {
    let (commands, commands_rx) = async_channel::unbounded();
    let (events_tx, events) = async_channel::unbounded();
    thread::spawn(move || listen(agent, &events_tx, &commands_rx));
    (commands, events)
}

fn listen(mut agent: Option<PathBuf>, events: &Sender<Event>, commands: &Receiver<Command>) {
    let mut watch = match usb::Watch::new() {
        Ok(w) => w,
        Err(e) => return send(events, Event::Failed(format!("watching USB: {e}"))),
    };
    while !events.is_closed() {
        take_agent(commands, &mut agent);
        match usb::phones() {
            Ok(found) if found.is_empty() => {
                watch.wait();
                continue;
            }
            Ok(mut found) if found.len() == 1 => {
                let phone = found.remove(0);
                if let Err(e) = session(&phone, &mut agent, events, commands) {
                    send(events, Event::Failed(format!("{e:#}")));
                }
            }
            Ok(_) => send(
                events,
                Event::Failed("more than one phone is in download mode; connect one".into()),
            ),
            Err(e) => send(events, Event::Failed(e.to_string())),
        }
        wait_until_gone(&mut watch, events, commands, &mut agent);
    }
}

fn session(
    phone: &usb::Phone,
    agent: &mut Option<PathBuf>,
    events: &Sender<Event>,
    commands: &Receiver<Command>,
) -> Result<()> {
    send(events, Event::Connected(phone.mode));
    let pipe = UsbPipe::open(phone, None).context(
        "opening the phone over USB; this user may need a udev rule for 0e8d (docs/install/ZINWA_Q25.md)",
    )?;
    let mut brom = Brom::handshake(pipe, phone.mode)?;
    let id = brom.identify()?;
    send(events, Event::Identified(id.clone()));
    let Some(path) = agent.clone() else {
        send(events, Event::Ended { restarted: false });
        return Ok(());
    };
    let loader =
        Loader::parse(fs::read(&path).with_context(|| format!("reading {}", path.display()))?)?;
    send(events, Event::StartingAgent);
    let mut da = Da::start(brom, &id, &loader)?;
    let parts = marathon_flasher::partitions(&mut da)?;
    send(events, Event::Partitions(parts));
    while let Ok(command) = commands.recv_blocking() {
        match command {
            Command::Agent(path) => *agent = Some(path),
            Command::Backup { partition, path } => {
                read_to(&mut da, &partition, &path, events)?;
                send(
                    events,
                    Event::Saved {
                        path,
                        bytes: partition.size,
                    },
                );
            }
            Command::Restart => break,
        }
    }
    da.reboot()?;
    send(events, Event::Ended { restarted: true });
    Ok(())
}

/// The partition into FILE, through FILE.part so a cut-short read leaves no FILE.
fn read_to(da: &mut Da<UsbPipe>, p: &Partition, file: &Path, events: &Sender<Event>) -> Result<()> {
    let part = file.with_extension("part");
    if let Some(dir) = part.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let out = File::create(&part).with_context(|| format!("creating {}", part.display()))?;
    let mut sink = Progress::new(BufWriter::new(out), p.size, |done, total| {
        send(events, Event::Progress { done, total });
    });
    da.read_flash(Area::User, p.offset, p.size, &mut sink)?;
    sink.flush()?;
    if sink.done != p.size {
        bail!("the phone sent {} of {} bytes", sink.done, p.size);
    }
    drop(sink);
    fs::rename(&part, file).with_context(|| format!("renaming {}", part.display()))?;
    Ok(())
}

fn wait_until_gone(
    watch: &mut usb::Watch,
    events: &Sender<Event>,
    commands: &Receiver<Command>,
    agent: &mut Option<PathBuf>,
) {
    while !events.is_closed() && usb::phones().is_ok_and(|p| !p.is_empty()) {
        watch.wait();
        take_agent(commands, agent);
    }
    send(events, Event::Gone);
}

/// Keeps the newest agent file sent while no session runs; other commands
/// need a session and are dropped.
fn take_agent(commands: &Receiver<Command>, agent: &mut Option<PathBuf>) {
    while let Ok(command) = commands.try_recv() {
        if let Command::Agent(path) = command {
            *agent = Some(path);
        }
    }
}

fn send(events: &Sender<Event>, event: Event) {
    // Closed only when the window has gone; listen() then stops.
    events.send_blocking(event).ok();
}

/// A writer that counts what passes through and reports it at most every
/// `PROGRESS_EVERY`, and always at the end.
pub struct Progress<W, F> {
    inner: W,
    pub done: u64,
    total: u64,
    last: Option<Instant>,
    report: F,
}

impl<W: Write, F: FnMut(u64, u64)> Progress<W, F> {
    pub fn new(inner: W, total: u64, report: F) -> Self {
        Self {
            inner,
            done: 0,
            total,
            last: None,
            report,
        }
    }
}

impl<W: Write, F: FnMut(u64, u64)> Write for Progress<W, F> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.done += n as u64;
        if self.done >= self.total || self.last.is_none_or(|t| t.elapsed() >= PROGRESS_EVERY) {
            self.last = Some(Instant::now());
            (self.report)(self.done, self.total);
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    #[test]
    fn progress_counts_and_reports_the_end() {
        let mut seen = Vec::new();
        let mut out = Vec::new();
        {
            let mut p = Progress::new(&mut out, 6, |done, total| seen.push((done, total)));
            p.write_all(b"abc").unwrap();
            p.write_all(b"def").unwrap();
            assert_eq!(p.done, 6);
        }
        assert_eq!(out, b"abcdef");
        assert_eq!(seen.first(), Some(&(3, 6)), "the first write reports");
        assert_eq!(seen.last(), Some(&(6, 6)), "the end always reports");
    }

    #[test]
    fn progress_is_throttled() {
        let mut seen = 0;
        {
            let mut p = Progress::new(io::sink(), 1000, |_, _| seen += 1);
            for _ in 0..999 {
                p.write_all(b"x").unwrap();
            }
        }
        assert_eq!(seen, 1, "999 quick writes report once");
    }

    #[test]
    fn agent_commands_wait_for_the_next_session() {
        let (tx, rx) = async_channel::unbounded();
        tx.send_blocking(Command::Agent("a.bin".into())).unwrap();
        tx.send_blocking(Command::Restart).unwrap();
        tx.send_blocking(Command::Agent("b.bin".into())).unwrap();
        let mut agent = None;
        take_agent(&rx, &mut agent);
        assert_eq!(agent, Some(PathBuf::from("b.bin")));
        assert!(rx.is_empty());
    }
}
