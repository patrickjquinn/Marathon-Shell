// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! marathon-flasher: find a phone in MediaTek download mode, identify it,
//! read its partition table and partitions. Writing comes later.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool"
)]

use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use marathon_flasher::device::{self, Protocol};
use marathon_flasher::mtk::brom::{chip, Brom, Identity};
use marathon_flasher::mtk::loader::Loader;
use marathon_flasher::mtk::xml::{Area, Da};
use marathon_flasher::usb::{self, hex, Phone, UsbPipe};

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
    /// Read a partition ("preloader": the first boot area) to a file, then restart the phone.
    Read {
        partition: String,
        file: PathBuf,
        #[command(flatten)]
        agent: Agent,
    },
    /// Not implemented yet: writes come with device testing.
    Write { partition: String, file: PathBuf },
    /// Print a device's install plan. Running it is not implemented yet.
    Flash { device: String },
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
    #[arg(long, env = "MARATHON_FLASHER_DA")]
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

fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Detect { wait } => detect(wait),
        Command::Info(session) => {
            let (_, id) = connect(&session)?;
            print_identity(&id);
            Ok(ExitCode::SUCCESS)
        }
        Command::Gpt(agent) => {
            let mut da = start_agent(&agent)?;
            let parts = marathon_flasher::partitions(&mut da)?;
            println!("{:<24} {:>14} {:>12}", "partition", "offset", "size");
            for p in &parts {
                println!("{:<24} {:>#14x} {:>12}", p.name, p.offset, size(p.size));
            }
            restart(da)
        }
        Command::Read {
            partition,
            file,
            agent,
        } => {
            let mut da = start_agent(&agent)?;
            let (area, offset, len) = if partition == "preloader" {
                (Area::Boot1, 0, da.storage.area(Area::Boot1).1)
            } else {
                let parts = marathon_flasher::partitions(&mut da)?;
                let p = parts
                    .iter()
                    .find(|p| p.name == partition)
                    .with_context(|| format!("the phone has no partition {partition}"))?;
                (Area::User, p.offset, p.size)
            };
            read_to(&mut da, area, offset, len, &file)?;
            restart(da)
        }
        Command::Write { .. } => {
            eprintln!(
                "marathon-flasher write is not implemented yet: writes come with device testing."
            );
            Ok(ExitCode::from(2))
        }
        Command::Flash { device } => {
            print_plan(&device)?;
            eprintln!("\nmarathon-flasher flash is not implemented yet: this is the plan only, and nothing was written.");
            Ok(ExitCode::from(2))
        }
    }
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

fn start_agent(agent: &Agent) -> Result<Da<UsbPipe>> {
    let loader = load(&agent.da)?;
    let (brom, id) = connect(&agent.session)?;
    print_identity(&id);
    eprintln!("Starting the download agent...");
    Ok(Da::start(brom, &id, &loader)?)
}

fn load(path: &Path) -> Result<Loader> {
    let data = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(Loader::parse(data)?)
}

fn read_to(da: &mut Da<UsbPipe>, area: Area, offset: u64, len: u64, file: &Path) -> Result<()> {
    let started = Instant::now();
    let part = file.with_extension("part");
    let mut out = BufWriter::new(
        File::create(&part).with_context(|| format!("creating {}", part.display()))?,
    );
    da.read_flash(area, offset, len, &mut out)?;
    out.flush()?;
    drop(out);
    let got = fs::metadata(&part)?.len();
    if got != len {
        bail!("the phone sent {got} of {len} bytes");
    }
    fs::rename(&part, file)?;
    eprintln!(
        "Read {} in {:.0} s to {}.",
        size(len),
        started.elapsed().as_secs_f64(),
        file.display()
    );
    Ok(())
}

fn restart(da: Da<UsbPipe>) -> Result<ExitCode> {
    da.reboot()?;
    eprintln!("The phone restarts.");
    Ok(ExitCode::SUCCESS)
}

fn print_identity(id: &Identity) {
    let name = chip(id.hwcode).map_or("unknown to this flasher", |c| c.description);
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

#[allow(clippy::cast_precision_loss, reason = "a size for people to read")]
fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GiB", b as f64 / f64::from(1u32 << 30)),
        b if b >= 1 << 20 => format!("{:.1} MiB", b as f64 / f64::from(1u32 << 20)),
        b if b >= 1 << 10 => format!("{:.1} KiB", b as f64 / 1024.0),
        b => format!("{b} B"),
    }
}
