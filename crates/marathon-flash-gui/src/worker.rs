// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The USB and protocol work, on its own thread: waits for a phone, identifies
//! it, starts the download agent, reads the partition table, then takes
//! commands until the phone restarts or leaves. An install or a restore runs
//! one session after another, as the phone comes back each time.
//!
//! With `MARATHON_FLASH_SIMULATE` set, a simulated Q25 stands in for the
//! phone and nothing touches USB: `1` for a phone that does what it should,
//! `cut` for a cable pulled mid-write, `mismatch` for a write that does not
//! read back, `one-write` for an agent that stops answering after a write,
//! `no-modem` for a phone whose Android slots lost their modem software.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use async_channel::{Receiver, Sender};
use marathon_flash::backup::{self, Attempt, Image, Step};
use marathon_flash::device;
use marathon_flash::gpt::Partition;
use marathon_flash::image::Plan;
use marathon_flash::install::{self, Outcome, Phone, Target};
use marathon_flash::mtk::brom::{Brom, Identity};
use marathon_flash::mtk::loader::Loader;
use marathon_flash::mtk::xml::{Area, Da};
use marathon_flash::release::{self, Files};
use marathon_flash::sim::{Faults, Sim, BOOT_SIZE};
use marathon_flash::usb::{self, FirstStart, Mode, UsbPipe};
use marathon_flash::{stock, Table};

use crate::state::Transfer;

const PROGRESS_EVERY: Duration = Duration::from_millis(100);
/// How long the first start may take before the app stops watching for it:
/// the phone says setup is up only once its boot check has held for a while
/// (q25-boot-check, at least 60 s after the kernel started).
const FIRST_START: Duration = Duration::from_secs(600);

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
    /// The phone's own modem software was checked: each slot's reason it
    /// can't give Marathon its copy, or none when one slot can.
    Stock(Vec<String>),
    /// The session is over; RESTARTED when the phone was told to restart.
    Ended {
        restarted: bool,
    },
    /// The phone has left the bus; the next session can start.
    Gone,
    Failed(String),
    /// The release to download: its version and size.
    Release {
        version: String,
        size: u64,
    },
    /// How far the release download is.
    Downloading(Transfer),
    /// A file of the release (a manifest pattern, or "SHA256SUMS") and its
    /// size: downloaded and checked.
    Checked(String, u64),
    /// The release is downloaded, checked and its system image read through.
    Prepared(Arc<(Files, Plan)>),
    DownloadFailed(String),
    /// The release's checksums have no signature, or not the release key's.
    Unsigned(String),
    /// A partition holds what it should, is being written, or was written
    /// and read back.
    Partition {
        name: String,
        state: Written,
    },
    /// This session's write is done; the phone has to come back for the next.
    NextSession(String),
    /// Every write is done and read back; the phone restarts.
    Finished,
    /// The job was refused before anything was written, and is dropped.
    Refused(String),
    /// The phone started the release it was given, and got this far.
    Started {
        release: String,
        stage: FirstStart,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    Holds,
    Writing { done: u64, total: u64 },
    Verified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    Install {
        device: String,
        prepared: Arc<(Files, Plan)>,
        /// Install even if neither Android slot holds the modem software.
        anyway: bool,
    },
    Restore {
        device: String,
    },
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
    /// Run JOB, now or in the next session, and in each session after
    /// until it is done, in place of any other. Backups go to ROOT as TAG.
    Start {
        job: Job,
        root: PathBuf,
        tag: String,
    },
    Restart,
}

fn simulated() -> Option<Sim> {
    let how = std::env::var("MARATHON_FLASH_SIMULATE").ok()?;
    let mut sim = Sim::q25();
    sim.pace = Duration::from_millis(400);
    sim.faults = match how.as_str() {
        "cut" => Faults {
            cut_after: Some(3 << 20),
            ..Faults::default()
        },
        "mismatch" => Faults {
            corrupt: true,
            ..Faults::default()
        },
        "one-write" => Faults {
            one_write: true,
            ..Faults::default()
        },
        _ => Faults::default(),
    };
    if how == "no-modem" {
        sim.wipe_modem().ok()?;
    }
    Some(sim)
}

pub fn spawn(agent: Option<PathBuf>) -> (Sender<Command>, Receiver<Event>) {
    let (commands, commands_rx) = async_channel::unbounded();
    let (events_tx, events) = async_channel::unbounded();
    thread::spawn(move || match simulated() {
        Some(sim) => listen_simulated(sim, &events_tx, &commands_rx),
        None => listen(agent, &events_tx, &commands_rx),
    });
    (commands, events)
}

/// A job and where it keeps its backups, carried from session to session.
struct Pending {
    job: Job,
    root: PathBuf,
    tag: String,
}

fn listen(mut agent: Option<PathBuf>, events: &Sender<Event>, commands: &Receiver<Command>) {
    let mut watch = match usb::Watch::new() {
        Ok(w) => w,
        Err(e) => return send(events, Event::Failed(format!("watching USB: {e}"))),
    };
    let mut pending = None;
    while !events.is_closed() {
        take_agent(commands, &mut agent, &mut pending);
        match usb::phones() {
            Ok(found) if found.is_empty() => {
                watch.wait();
                continue;
            }
            Ok(mut found) if found.len() == 1 => {
                let phone = found.remove(0);
                match session(&phone, &mut agent, &mut pending, events, commands) {
                    Ok(Some(version)) => await_marathon(&version, events),
                    Ok(None) => {}
                    Err(e) => send(events, Event::Failed(format!("{e:#}"))),
                }
            }
            Ok(_) => send(
                events,
                Event::Failed("more than one phone is in download mode; connect one".into()),
            ),
            Err(e) => send(events, Event::Failed(e.to_string())),
        }
        wait_until_gone(&mut watch, events, commands, &mut agent, &mut pending);
    }
}

/// One session; the version installed, when an install finished in it.
fn session(
    phone: &usb::Phone,
    agent: &mut Option<PathBuf>,
    pending: &mut Option<Pending>,
    events: &Sender<Event>,
    commands: &Receiver<Command>,
) -> Result<Option<String>> {
    send(events, Event::Connected(phone.mode));
    let pipe = UsbPipe::open(phone, None).context(
        "opening the phone over USB; this user may need a udev rule for 0e8d (docs/install/ZINWA_Q25.md)",
    )?;
    let mut brom = Brom::handshake(pipe, phone.mode)?;
    let id = brom.identify()?;
    send(events, Event::Identified(id.clone()));
    let Some(path) = agent.clone() else {
        send(events, Event::Ended { restarted: false });
        return Ok(None);
    };
    let loader =
        Loader::parse(fs::read(&path).with_context(|| format!("reading {}", path.display()))?)?;
    send(events, Event::StartingAgent);
    let mut da = Da::start(brom, &id, &loader)?;
    let boot = da.storage.area(Area::Boot1).1;
    let sector = da.storage.page_size();
    let done = da.restart_after(|da| {
        let table = marathon_flash::read_table(da, sector)?;
        serve(da, &table, &id, boot, agent, pending, events, commands)
    })?;
    send(events, Event::Ended { restarted: true });
    Ok(done)
}

/// Runs the pending job, or takes commands until the phone is to restart
/// or the window has gone. The version installed, when an install finished.
#[allow(clippy::too_many_arguments, reason = "one session's state")]
fn serve<P: Phone>(
    phone: &mut P,
    table: &Table,
    id: &Identity,
    boot: u64,
    agent: &mut Option<PathBuf>,
    pending: &mut Option<Pending>,
    events: &Sender<Event>,
    commands: &Receiver<Command>,
) -> Result<Option<String>, marathon_flash::Error> {
    send(events, Event::Partitions(table.partitions.clone()));
    if pending.is_none()
        && device::manifests()?
            .iter()
            .any(|m| m.install.hwcode == Some(id.hwcode) && m.install.check_stock)
    {
        send(events, Event::Stock(stock::problems(phone, table)?));
    }
    if pending.is_some() {
        return run_job(phone, table, id, boot, pending, events);
    }
    while let Ok(command) = commands.recv_blocking() {
        match command {
            Command::Agent(path) => *agent = Some(path),
            Command::Backup { names, root, tag } => {
                let images = backup::plan(&names, table, boot)?;
                let attempt = Attempt::create(&root, &tag, jiff::Timestamp::now())?;
                send(
                    events,
                    Event::BackupStarted {
                        dir: attempt.dir().into(),
                        images: images.clone(),
                    },
                );
                let mut last = None;
                let dir = backup::run(attempt, phone, table, &images, id, &mut |s| {
                    backup_event(s, &images, &mut last, events);
                })?;
                send(events, Event::BackedUp { dir });
            }
            Command::Start { job, root, tag } => {
                *pending = Some(Pending { job, root, tag });
                return run_job(phone, table, id, boot, pending, events);
            }
            Command::Restart => break,
        }
    }
    Ok(None)
}

/// A backup step as the app's event, progress at most every `PROGRESS_EVERY`.
fn backup_event(step: Step, images: &[Image], last: &mut Option<Instant>, events: &Sender<Event>) {
    match step {
        Step::Reading { image, done } => {
            let total = images.get(image).map_or(0, |i| i.size);
            if done >= total || last.is_none_or(|t| t.elapsed() >= PROGRESS_EVERY) {
                *last = Some(Instant::now());
                send(events, Event::Progress { done, total });
            }
        }
        Step::Saved { .. } => send(events, Event::Saved),
    }
}

fn run_job<P: Phone>(
    phone: &mut P,
    table: &Table,
    id: &Identity,
    boot: u64,
    pending: &mut Option<Pending>,
    events: &Sender<Event>,
) -> Result<Option<String>, marathon_flash::Error> {
    let Some(p) = pending.as_ref() else {
        return Ok(None);
    };
    let (Job::Install { device, .. } | Job::Restore { device }) = &p.job;
    let m = device::find(device)?;
    let t = Target {
        install: &m.install,
        tag: &p.tag,
        backups: &p.root,
    };
    let mut images: Vec<Image> = Vec::new();
    let mut last = None;
    let mut on = |s: install::Step| {
        let partition = |name, state| Event::Partition { name, state };
        match s {
            install::Step::BackupStarted { dir, images: i } => {
                images.clone_from(&i);
                send(events, Event::BackupStarted { dir, images: i });
            }
            install::Step::Backup(step) => backup_event(step, &images, &mut last, events),
            install::Step::BackedUp(dir) => send(events, Event::BackedUp { dir }),
            install::Step::Stock(problems) => send(events, Event::Stock(problems)),
            install::Step::Holds(name) => send(events, partition(name, Written::Holds)),
            install::Step::Writing {
                partition: name,
                done,
                total,
            } => {
                if done >= total || last.is_none_or(|t: Instant| t.elapsed() >= PROGRESS_EVERY) {
                    last = Some(Instant::now());
                    send(events, partition(name, Written::Writing { done, total }));
                }
            }
            install::Step::Verified(name) => send(events, partition(name, Written::Verified)),
        }
    };
    let outcome = match &p.job {
        Job::Install {
            prepared, anyway, ..
        } => {
            let (files, plan) = &**prepared;
            let mut accept = |_: &[String]| *anyway;
            install::install(
                phone,
                &t,
                table,
                id,
                boot,
                files,
                plan,
                &mut accept,
                &mut on,
            )
        }
        Job::Restore { .. } => install::restore(phone, &t, table, id, &mut on),
    };
    let outcome = match outcome {
        Err(e @ marathon_flash::Error::Refused(_)) => {
            *pending = None;
            send(events, Event::Refused(e.to_string()));
            return Ok(None);
        }
        r => r?,
    };
    match outcome {
        Outcome::Next(name) => {
            send(events, Event::NextSession(name));
            Ok(None)
        }
        Outcome::Done => {
            let version = match &p.job {
                Job::Install { prepared, .. } => Some(prepared.0.version.clone()),
                Job::Restore { .. } => None,
            };
            *pending = None;
            send(events, Event::Finished);
            Ok(version)
        }
    }
}

/// Watches Marathon's USB gadget after an install, as its first start goes
/// on, until the phone says setup is up.
fn await_marathon(version: &str, events: &Sender<Event>) {
    let until = Instant::now() + FIRST_START;
    let mut last = None;
    while Instant::now() < until && !events.is_closed() {
        // The gadget leaves the bus for a moment each time the phone
        // changes its serial number.
        if let Some(stage) = usb::first_start()
            .ok()
            .flatten()
            .filter(|s| Some(*s) != last)
        {
            last = Some(stage);
            send(
                events,
                Event::Started {
                    release: version.into(),
                    stage,
                },
            );
        }
        if last == Some(FirstStart::Ready) {
            return;
        }
        thread::sleep(Duration::from_secs(1));
    }
}

/// Sessions with the simulated Q25, which comes back by itself after each
/// restart.
fn listen_simulated(mut sim: Sim, events: &Sender<Event>, commands: &Receiver<Command>) {
    let mut pending = None;
    let mut agent = None;
    let pause = |ms| thread::sleep(Duration::from_millis(ms));
    while !events.is_closed() {
        pause(1500);
        sim.reconnect();
        send(events, Event::Connected(Mode::Preloader));
        pause(600);
        let id = Sim::identity();
        send(events, Event::Identified(id.clone()));
        send(events, Event::StartingAgent);
        pause(1200);
        let r = marathon_flash::read_table(&mut sim, 4096).and_then(|table| {
            serve(
                &mut sim,
                &table,
                &id,
                BOOT_SIZE,
                &mut agent,
                &mut pending,
                events,
                commands,
            )
        });
        match r {
            Ok(done) => {
                send(events, Event::Ended { restarted: true });
                if let Some(version) = done {
                    for (ms, stage) in [
                        (4000, FirstStart::Started),
                        (3000, FirstStart::Grown),
                        (5000, FirstStart::Ready),
                    ] {
                        pause(ms);
                        send(
                            events,
                            Event::Started {
                                release: version.clone(),
                                stage,
                            },
                        );
                    }
                }
            }
            Err(e) => send(events, Event::Failed(e.to_string())),
        }
        pause(2500);
        take_agent(commands, &mut agent, &mut pending);
        send(events, Event::Gone);
    }
}

/// Downloads DEVICE's newest release from the feed at URL into CACHE,
/// checks it and reads its system image through, on its own thread. STOP
/// pauses it.
pub fn download(
    url: String,
    device: String,
    cache: PathBuf,
    stop: Arc<AtomicBool>,
) -> Receiver<Event> {
    let (tx, rx) = async_channel::unbounded();
    thread::spawn(move || {
        if let Err(e) = prepare(&url, &device, &cache, &stop, &tx) {
            let unsigned = matches!(
                e.downcast_ref::<marathon_flash::Error>(),
                Some(marathon_flash::Error::Signature(_))
            );
            let e = format!("{e:#}");
            send(
                &tx,
                if unsigned {
                    Event::Unsigned(e)
                } else {
                    Event::DownloadFailed(e)
                },
            );
        }
    });
    rx
}

fn prepare(
    url: &str,
    device: &str,
    cache: &Path,
    stop: &AtomicBool,
    events: &Sender<Event>,
) -> Result<()> {
    let m = device::find(device)?;
    let mut version = String::new();
    let mut total = 0;
    let mut last: Option<Instant> = None;
    let files = release::download(
        url,
        device,
        &m.install,
        None,
        cache,
        &mut |s| match s {
            release::Step::Found { version: v, size } => {
                version.clone_from(&v);
                total = size;
                send(events, Event::Release { version: v, size });
            }
            release::Step::Progress(done) => {
                if done >= total || last.is_none_or(|t| t.elapsed() >= PROGRESS_EVERY) {
                    last = Some(Instant::now());
                    send(
                        events,
                        Event::Downloading(Transfer {
                            release: version.clone(),
                            done,
                            total,
                        }),
                    );
                }
            }
            release::Step::Checked { file, size } => send(events, Event::Checked(file, size)),
        },
        stop,
    )?;
    let (_, plan) = install::scan(&m.install, &files)?;
    send(events, Event::Prepared(Arc::new((files, plan))));
    Ok(())
}

fn wait_until_gone(
    watch: &mut usb::Watch,
    events: &Sender<Event>,
    commands: &Receiver<Command>,
    agent: &mut Option<PathBuf>,
    pending: &mut Option<Pending>,
) {
    while !events.is_closed() && usb::phones().is_ok_and(|p| !p.is_empty()) {
        watch.wait();
        take_agent(commands, agent, pending);
    }
    send(events, Event::Gone);
}

/// Between sessions: keeps the newest agent file and job; other commands
/// need a session and are dropped.
fn take_agent(
    commands: &Receiver<Command>,
    agent: &mut Option<PathBuf>,
    pending: &mut Option<Pending>,
) {
    while let Ok(command) = commands.try_recv() {
        match command {
            Command::Agent(path) => *agent = Some(path),
            Command::Start { job, root, tag } => *pending = Some(Pending { job, root, tag }),
            Command::Backup { .. } | Command::Restart => {}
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
        take_agent(&rx, &mut agent, &mut None);
        assert_eq!(agent, Some(PathBuf::from("b.bin")));
        assert!(rx.is_empty());
    }

    #[test]
    fn a_job_waits_for_the_phone_and_a_new_one_replaces_it() {
        let (tx, rx) = async_channel::unbounded();
        let job = Job::Restore {
            device: "zinwa-q25".into(),
        };
        tx.send_blocking(Command::Start {
            job: job.clone(),
            root: "b".into(),
            tag: "q25".into(),
        })
        .unwrap();
        let mut pending = None;
        take_agent(&rx, &mut None, &mut pending);
        assert_eq!(pending.as_ref().map(|p| &p.job), Some(&job));
        let other = Job::Restore {
            device: "other".into(),
        };
        tx.send_blocking(Command::Start {
            job: other.clone(),
            root: "b".into(),
            tag: "q25".into(),
        })
        .unwrap();
        take_agent(&rx, &mut None, &mut pending);
        assert_eq!(pending.as_ref().map(|p| &p.job), Some(&other));
    }
}
