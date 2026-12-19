// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! marathon-flash: find a phone in MediaTek download mode, identify it,
//! read its partition table and partitions, install Marathon on it and put
//! Android back.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool"
)]

use std::fs;
use std::io::{self, BufRead, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use marathon_flash::backup;
use marathon_flash::device::{self, Manifest, Protocol};
use marathon_flash::human_size as size;
use marathon_flash::install::{self, Outcome, Step, Target};
use marathon_flash::mtk::brom::{chip, Brom, Identity};
use marathon_flash::mtk::loader::Loader;
use marathon_flash::mtk::xml::{Area, Da};
use marathon_flash::release::{self, Files};
use marathon_flash::usb::{self, hex, Phone, UsbPipe};
use marathon_flash::{stock, Table};

#[derive(Parser)]
#[command(version, about = "Install Marathon on phones over USB")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the phones in MediaTek download mode.
    Detect {
        /// Wait this many seconds for one to appear.
        #[arg(long, default_value_t = 0)]
        wait: u64,
    },
    /// Identify the phone's chip, its security settings and IDs.
    Info(Session),
    /// Print the phone's partition table, then restart it.
    Gpt(Agent),
    /// Read a partition ("preloader": the first boot area; "gpt": the partition table) to a new file, then restart the phone.
    Read {
        partition: String,
        file: PathBuf,
        #[command(flatten)]
        agent: Agent,
    },
    /// Download a device's newest release (or --release) and check it.
    Download {
        device: String,
        #[command(flatten)]
        source: Source,
    },
    /// Print a device's install plan.
    Plan { device: String },
    /// Install Marathon: back the phone up, then write it, one session at a time. Erases the phone.
    Flash {
        device: String,
        #[command(flatten)]
        source: Source,
        #[command(flatten)]
        agent: Agent,
        /// Do not ask before erasing the phone.
        #[arg(long)]
        yes: bool,
    },
    /// Put Android back from the phone's backup. Erases Marathon.
    Restore {
        device: String,
        #[command(flatten)]
        agent: Agent,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Args)]
struct Source {
    /// A release tag of the feed, e.g. zinwa-q25/26121503 (default: the newest full release).
    #[arg(long)]
    release: Option<String>,
    /// Install a local image instead, with its .SHA256SUMS and the other files beside it.
    #[arg(long)]
    image: Option<PathBuf>,
}

#[derive(Args)]
struct Session {
    /// Seconds to wait for the phone in download mode.
    #[arg(long, default_value_t = 60)]
    wait: u64,
    /// Record every byte to and from the phone in FILE (`> hex` sent, `< hex` received).
    #[arg(long)]
    trace: Option<PathBuf>,
}

#[derive(Args)]
struct Agent {
    #[command(flatten)]
    session: Session,
    /// The download agent file, e.g. mtkclient's `Loader/MTK_DA_V6.bin`.
    #[arg(long, env = "MARATHON_FLASH_DA")]
    da: PathBuf,
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[allow(clippy::too_many_lines, reason = "one arm per command")]
fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Detect { wait } => detect(wait),
        Command::Info(session) => {
            let (_, id) = connect(&session)?;
            print_identity(&id);
            Ok(ExitCode::SUCCESS)
        }
        Command::Gpt(agent) => restart_after(start_agent(&agent)?.0, |da| {
            let table = marathon_flash::table(da)?;
            println!("{:<24} {:>14} {:>12}", "partition", "offset", "size");
            for p in &table.partitions {
                println!("{:<24} {:>#14x} {:>12}", p.name, p.offset, size(p.size));
            }
            Ok(())
        }),
        Command::Read {
            partition,
            file,
            agent,
        } => restart_after(start_agent(&agent)?.0, |da| {
            let table = if partition == "preloader" {
                Table::default()
            } else {
                marathon_flash::table(da)?
            };
            let boot = da.storage.area(Area::Boot1).1;
            let image = backup::plan(&[partition], &table, boot)?.remove(0);
            let started = Instant::now();
            let sha256 = backup::read_image(da, &table, &image, &file, &mut |_| {})?;
            eprintln!(
                "Read {} in {:.0} s to {}.",
                size(image.size),
                started.elapsed().as_secs_f64(),
                file.display()
            );
            println!("{sha256}  {}", file.display());
            Ok(())
        }),
        Command::Download { device, source } => {
            let m = device::find(&device)?;
            let (files, plan) = prepare(&m, &source)?;
            let data: u64 = plan.extents.iter().map(|e| e.len).sum();
            println!(
                "{} checked: {} of data in {} runs; one write of {} for a {} disk",
                files.version,
                size(data),
                plan.extents.len(),
                size(plan.span().len),
                size(plan.size)
            );
            for (_, f) in &files.files {
                println!("  {}", f.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Plan { device } => {
            print_plan(&device)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Flash {
            device,
            source,
            agent,
            yes,
        } => {
            let m = device::find(&device)?;
            mtk_only(&m)?;
            let (files, plan) = prepare(&m, &source)?;
            confirm(
                yes,
                "This erases everything on the phone: Android, its apps, photos and files. Android's\n\
                 bootloader is replaced by Marathon's. The phone's own partitions are saved first.",
            )?;
            sessions(&agent, &m, |da, t, table, id| {
                let boot = da.storage.area(Area::Boot1).1;
                let mut accept = |_: &[String]| yes || ask("Install anyway? [y/N] ");
                install::install(
                    da,
                    t,
                    table,
                    id,
                    boot,
                    &files,
                    &plan,
                    &mut accept,
                    &mut report,
                )
            })?;
            println!("\nMarathon is written and the phone restarts into it. The first start takes a few minutes.");
            Ok(ExitCode::SUCCESS)
        }
        Command::Restore { device, agent, yes } => {
            let m = device::find(&device)?;
            mtk_only(&m)?;
            confirm(
                yes,
                "This erases Marathon and everything in it, and puts Android's bootloader back.",
            )?;
            sessions(&agent, &m, |da, t, table, id| {
                install::restore(da, t, table, id, &mut report)
            })?;
            println!(
                "\nAndroid's bootloader is back; the phone restarts and Android sets up its storage again.\n\
                 If it shows \"Cannot load Android system\", choose \"Factory data reset\"."
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn mtk_only(m: &Manifest) -> Result<()> {
    if m.install.protocol != Protocol::MtkDa {
        anyhow::bail!(
            "{} installs over fastboot, which marathon-flash does not speak yet",
            m.name
        );
    }
    Ok(())
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// Where backups go; the app keeps them in the same place.
fn backups() -> PathBuf {
    home().join("Marathon/backups")
}

/// The device's backup folder prefix: "q25" for zinwa-q25.
fn tag(m: &Manifest) -> &str {
    m.id.rsplit('-').next().unwrap_or(&m.id)
}

/// The release's files, downloaded and checked, and its system image read through once.
fn prepare(m: &Manifest, source: &Source) -> Result<(Files, marathon_flash::image::Plan)> {
    let files = if let Some(image) = &source.image {
        release::local(image, &m.install)?
    } else {
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .map_or_else(|| home().join(".cache"), PathBuf::from)
            .join("marathon-flash");
        let mut total = 0;
        let mut shown = Instant::now();
        release::download(
            release::RELEASES,
            &m.id,
            &m.install,
            source.release.as_deref(),
            &cache,
            &mut |s| match s {
                release::Step::Found { version, size: s } => {
                    total = s;
                    eprintln!("Release {version}, {}", size(s));
                }
                release::Step::Progress(n)
                    if shown.elapsed() > Duration::from_secs(2) || n == total =>
                {
                    shown = Instant::now();
                    eprintln!("  {} of {}", size(n), size(total));
                }
                release::Step::Progress(_) => {}
                release::Step::Checked { file, .. } if file == "SHA256SUMS" => {
                    eprintln!("  SHA256SUMS: signature good (Marathon OS updates)");
                }
                release::Step::Checked { file, .. } => eprintln!("  {file}: checksum good"),
            },
            &AtomicBool::new(false),
        )?
    };
    eprintln!("Reading the system image through once to check it...");
    let (_, plan) = install::scan(&m.install, &files)?;
    Ok((files, plan))
}

fn confirm(yes: bool, warning: &str) -> Result<()> {
    if yes {
        return Ok(());
    }
    eprintln!("\n{warning}");
    eprint!("Type \"erase\" to continue: ");
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    if answer.trim() != "erase" {
        anyhow::bail!("nothing was changed");
    }
    Ok(())
}

/// Whether the answer to QUESTION is yes.
fn ask(question: &str) -> bool {
    eprint!("{question}");
    let mut answer = String::new();
    io::stderr().flush().is_ok()
        && io::stdin().lock().read_line(&mut answer).is_ok()
        && matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

fn report(s: Step) {
    match s {
        Step::BackupStarted { dir, images } => {
            eprintln!(
                "Backing up {} partitions to {}",
                images.len(),
                dir.display()
            );
        }
        Step::BackedUp(dir) => eprintln!("Backed up and checked: {}", dir.display()),
        Step::Stock(problems) if problems.is_empty() => eprintln!(
            "The phone's own modem software: found in one slot; Marathon keeps a copy on its first start"
        ),
        Step::Stock(problems) => {
            eprintln!("{}:", stock::WARNING);
            for p in problems {
                eprintln!("    {p}");
            }
        }
        Step::Holds(p) => eprintln!("{p}: already written"),
        Step::Writing {
            partition,
            done,
            total,
        } if done == total => {
            eprintln!("{partition}: {} written, reading it back", size(total));
        }
        Step::Verified(p) => eprintln!("{p}: read back as written"),
        Step::Backup(_) | Step::Writing { .. } => {}
    }
}

const RESTART: &str =
    "Put the phone into download mode again, with the cable left in: hold both volume\n\
    keys, then also hold power until the phone restarts (10 to 15 seconds). Let go of power only,\n\
    and keep the volume keys held until it is connected.";

/// WORK in one session after another, the phone restarted between them,
/// until it is done.
fn sessions(
    agent: &Agent,
    m: &Manifest,
    mut work: impl FnMut(
        &mut Da<UsbPipe>,
        &Target,
        &Table,
        &Identity,
    ) -> Result<Outcome, marathon_flash::Error>,
) -> Result<()> {
    let root = backups();
    let t = Target {
        install: &m.install,
        tag: tag(m),
        backups: &root,
    };
    for n in 1..=8 {
        if n > 1 {
            while !usb::phones()?.is_empty() {
                std::thread::sleep(Duration::from_millis(200));
            }
            eprintln!("\n{RESTART}");
        }
        let (mut da, id) = start_agent(agent)?;
        let outcome = da.restart_after(|da| {
            let table = marathon_flash::table(da)?;
            work(da, &t, &table, &id)
        });
        match outcome {
            Ok(Outcome::Done) => return Ok(()),
            Ok(Outcome::Next(p)) => {
                eprintln!("\n{p} is written; the phone takes one write per connection.");
            }
            Err(e @ marathon_flash::Error::Refused(_)) => return Err(e.into()),
            Err(e) => {
                eprintln!("\nThe session stopped: {e}. It carries on from what the phone holds.");
            }
        }
    }
    anyhow::bail!("gave up after 8 connections; run it again to carry on from what the phone holds")
}

fn detect(wait: u64) -> Result<ExitCode> {
    let phones = if wait == 0 {
        usb::phones()?
    } else {
        usb::wait_for_phone(Duration::from_secs(wait))?
            .into_iter()
            .collect()
    };
    if phones.is_empty() {
        println!("No phone in MediaTek download mode.");
        return Ok(ExitCode::FAILURE);
    }
    for p in &phones {
        println!(
            "{:04x}:{:04x} {} on bus {} address {}",
            usb::MTK_VID,
            p.product_id,
            p.mode.name(),
            p.bus,
            p.address
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn wait_for(session: &Session) -> Result<Phone> {
    eprintln!("Waiting for the phone in download mode...");
    usb::wait_for_phone(Duration::from_secs(session.wait))?
        .context("no phone came up in MediaTek download mode")
}

fn connect(session: &Session) -> Result<(Brom<UsbPipe>, Identity)> {
    let phone = wait_for(session)?;
    let pipe = UsbPipe::open(&phone, session.trace.as_deref())
        .context("opening the phone over USB; this user may need a udev rule for 0e8d (docs/install/ZINWA_Q25.md)")?;
    let mut brom = Brom::handshake(pipe, phone.mode)?;
    let id = brom.identify()?;
    eprintln!("Connected to the {}.", phone.mode.name());
    Ok((brom, id))
}

fn start_agent(agent: &Agent) -> Result<(Da<UsbPipe>, Identity)> {
    let loader = load(&agent.da)?;
    let (brom, id) = connect(&agent.session)?;
    print_identity(&id);
    eprintln!("Starting the download agent...");
    Ok((Da::start(brom, &id, &loader)?, id))
}

fn load(path: &Path) -> Result<Loader> {
    let data = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(Loader::parse(data)?)
}

/// WORK, then the phone restarts, also when WORK fails.
fn restart_after(
    mut da: Da<UsbPipe>,
    work: impl FnOnce(&mut Da<UsbPipe>) -> Result<(), marathon_flash::Error>,
) -> Result<ExitCode> {
    da.restart_after(work)?;
    eprintln!("The phone restarts.");
    Ok(ExitCode::SUCCESS)
}

fn print_identity(id: &Identity) {
    let name = chip(id.hwcode).map_or("unknown to Marathon Flash", |c| c.description);
    let t = id.target;
    println!("chip         {:#06x} ({name})", id.hwcode);
    println!(
        "answering    {}",
        if id.is_brom { "boot ROM" } else { "preloader" }
    );
    println!(
        "versions     hw sub {:#06x}, hw {:#06x}, sw {:#06x}, bl {:#04x}, brom {:#04x}",
        id.hw_sub_code, id.hwver, id.swver, id.blver, id.bromver
    );
    println!(
        "security     {:#x}: secure boot {}, SLA {}, DAA {}",
        t.0,
        on(t.sbc()),
        on(t.sla()),
        on(t.daa())
    );
    println!(
        "ME ID        {}",
        id.meid.as_deref().map_or_else(|| "not given".into(), hex)
    );
    println!(
        "SoC ID       {}",
        id.socid.as_deref().map_or_else(|| "not given".into(), hex)
    );
    if let Ok(manifests) = device::manifests() {
        for m in manifests
            .iter()
            .filter(|m| m.install.hwcode == Some(id.hwcode))
        {
            println!("installs as  {} ({})", m.id, m.name);
        }
    }
}

fn print_plan(id: &str) -> Result<()> {
    let m = device::find(id)?;
    let i = &m.install;
    println!("{} ({}, {})", m.name, m.id, m.soc);
    match i.protocol {
        Protocol::MtkDa => println!(
            "MediaTek download mode, chip {:#06x}",
            i.hwcode.unwrap_or_default()
        ),
        Protocol::Fastboot => println!("fastboot, product {}", i.product.as_deref().unwrap_or("?")),
    }
    if !i.backup.is_empty() {
        println!("back up: {}", i.backup.join(", "));
    }
    if i.check_stock {
        println!("check that one Android slot holds the phone's own modem software");
    }
    for (n, writes) in i.sessions().iter().enumerate() {
        if n > 0 {
            println!(
                "restart the phone into the same mode ({} s off)",
                i.session_gap_secs
            );
        }
        println!("session {}:", n + 1);
        for w in *writes {
            let splice = if w.splice.is_some() {
                ", spliced into the phone's own lk"
            } else {
                ""
            };
            println!("  write {} <- {}{splice}", w.partition, w.file);
        }
    }
    if let Some(slot) = &i.set_active {
        println!("make slot {slot} active");
    }
    Ok(())
}

fn on(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "off"
    }
}
