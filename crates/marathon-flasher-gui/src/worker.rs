// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The USB and protocol work, on its own thread: waits for a phone, identifies
//! it, starts the download agent, reads the partition table, then takes
//! commands until the phone restarts or leaves.

use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use async_channel::{Receiver, Sender};
use marathon_flasher::backup::{self, Attempt, Image, Step};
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
    /// A backup's new `.incomplete` folder, and the images it will hold.
    BackupStarted {
        dir: PathBuf,
        images: Vec<Image>,
    },
    /// One more image of the backup is on disk.
    Saved,
    /// Every image re-read with its manifest's size and hash, and the folder
    /// has its final name, DIR.
    BackedUp {
        dir: PathBuf,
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
    /// Back up the manifest's NAMES into a new folder for TAG in ROOT.
    Backup {
        names: Vec<String>,
        root: PathBuf,
        tag: String,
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
    da.restart_after(|da| serve(da, &id, agent, events, commands))?;
    send(events, Event::Ended { restarted: true });
    Ok(())
}

/// Takes commands until the phone is to restart, or the window has gone.
fn serve(
    da: &mut Da<UsbPipe>,
    id: &Identity,
    agent: &mut Option<PathBuf>,
    events: &Sender<Event>,
    commands: &Receiver<Command>,
) -> Result<(), marathon_flasher::Error> {
    let table = marathon_flasher::table(da)?;
    send(events, Event::Partitions(table.partitions.clone()));
    while let Ok(command) = commands.recv_blocking() {
        match command {
            Command::Agent(path) => *agent = Some(path),
            Command::Backup { names, root, tag } => {
                let images = backup::plan(&names, &table, da.storage.area(Area::Boot1).1)?;
                let attempt = Attempt::create(&root, &tag, jiff::Timestamp::now())?;
                send(
                    events,
                    Event::BackupStarted {
                        dir: attempt.dir().into(),
                        images: images.clone(),
                    },
                );
                let mut last: Option<Instant> = None;
                let dir = backup::run(attempt, da, &table, &images, id, &mut |step| match step {
                    Step::Reading { image, done } => {
                        let total = images[image].size;
                        if done >= total || last.is_none_or(|t| t.elapsed() >= PROGRESS_EVERY) {
                            last = Some(Instant::now());
                            send(events, Event::Progress { done, total });
                        }
                    }
                    Step::Saved { .. } => send(events, Event::Saved),
                })?;
                send(events, Event::BackedUp { dir });
            }
            Command::Restart => break,
        }
    }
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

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
