// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Installs and restores against the simulated Q25, session by session,
//! with the faults a real phone has.

#![allow(clippy::unwrap_used, reason = "tests")]

use std::collections::HashMap;

use super::*;
use crate::device::{self, Install};
use crate::image::tests::{sparse, zst};
use crate::read_table;
use crate::release::Files;
use crate::sim::{self, Faults, Sim, BOOT_SIZE};

struct World {
    dir: tempfile::TempDir,
    sim: Sim,
    files: Files,
    plan: Plan,
    install: Install,
    disk: Vec<u8>,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let (img, disk) = sparse();
    let image = dir.path().join("q.userdata.img.zst");
    fs::write(&image, zst(&img)).unwrap();
    let uboot = dir.path().join("u-boot-q25.bin");
    fs::write(&uboot, sim::uboot()).unwrap();
    let sha = hex(&Sha256::digest(&img));
    let files = Files {
        version: "26121503".into(),
        files: vec![
            ("u-boot-q25.bin".into(), uboot),
            ("*.userdata.img.zst".into(), image.clone()),
        ],
        decompressed: HashMap::from([(image, sha)]),
    };
    let install = device::find("zinwa-q25").unwrap().install;
    let (_, plan) = scan(&install, &files).unwrap();
    World {
        dir,
        sim: Sim::q25(),
        files,
        plan,
        install,
        disk,
    }
}

impl World {
    fn backups(&self) -> PathBuf {
        self.dir.path().join("backups")
    }

    fn session(&mut self) -> Result<Outcome, Error> {
        self.steps().0
    }

    fn steps(&mut self) -> (Result<Outcome, Error>, Vec<Step>) {
        self.sim.reconnect();
        let backups = self.backups();
        let t = Target {
            install: &self.install,
            tag: "q25",
            backups: &backups,
        };
        let mut steps = Vec::new();
        let r = read_table(&mut self.sim, 4096).and_then(|table| {
            install(
                &mut self.sim,
                &t,
                &table,
                &Sim::identity(),
                BOOT_SIZE,
                &self.files,
                &self.plan,
                &mut |s| {
                    if !matches!(s, Step::Writing { .. } | Step::Backup(_)) {
                        steps.push(s);
                    }
                },
            )
        });
        (r, steps)
    }

    fn restore(&mut self) -> Result<Outcome, Error> {
        self.sim.reconnect();
        let backups = self.backups();
        let t = Target {
            install: &self.install,
            tag: "q25",
            backups: &backups,
        };
        let table = read_table(&mut self.sim, 4096)?;
        restore(&mut self.sim, &t, &table, &Sim::identity(), &mut |_| {})
    }

    fn part(&mut self, name: &str) -> Vec<u8> {
        self.sim.reconnect();
        let table = read_table(&mut self.sim, 4096).unwrap();
        let p = table.get(name).unwrap();
        self.sim.get(p.offset, p.size)
    }

    fn spliced() -> Vec<u8> {
        lk::splice(&sim::stock_lk(0x11), &sim::uboot()).unwrap()
    }

    fn assert_installed(&mut self) {
        let lk = Self::spliced();
        assert_eq!(self.part("lk_a")[..lk.len()], lk[..]);
        assert_eq!(self.part("lk_b")[..lk.len()], lk[..]);
        let span = self.plan.span();
        let user = self.part("userdata");
        assert_eq!(
            user[..usize::try_from(span.len).unwrap()],
            self.disk[..usize::try_from(span.len).unwrap()]
        );
    }
}

fn next(name: &str) -> Outcome {
    Outcome::Next(name.into())
}

#[test]
fn installs_one_write_a_session_lk_first() {
    let mut w = world();
    let (r, steps) = w.steps();
    assert_eq!(r.unwrap(), next("lk_a"));
    assert!(matches!(&steps[0], Step::BackupStarted { images, .. } if images.len() == 26));
    assert!(matches!(&steps[1], Step::BackedUp(_)));
    assert_eq!(steps[2], Step::Verified("lk_a".into()));
    assert_eq!(w.part("lk_b"), sim::stock_lk(0x12), "one write a session");
    let (r, steps) = w.steps();
    assert_eq!(r.unwrap(), next("lk_b"));
    assert_eq!(
        steps,
        [Step::Holds("lk_a".into()), Step::Verified("lk_b".into())]
    );
    let (r, steps) = w.steps();
    assert_eq!(r.unwrap(), Outcome::Done);
    assert_eq!(
        steps,
        [
            Step::Holds("lk_a".into()),
            Step::Holds("lk_b".into()),
            Step::Verified("userdata".into())
        ]
    );
    w.assert_installed();
    let (r, steps) = w.steps();
    assert_eq!(r.unwrap(), Outcome::Done, "nothing left to write");
    assert_eq!(steps.len(), 3);
    let backups: Vec<_> = fs::read_dir(w.backups())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| !n.starts_with('.'))
        .collect();
    assert_eq!(backups.len(), 1, "one backup, made once: {backups:?}");
}

#[test]
fn a_cut_cable_mid_userdata_rewrites_it_next_time() {
    let mut w = world();
    w.session().unwrap();
    w.session().unwrap();
    w.sim.faults.cut_after = Some(0x3000);
    assert!(matches!(w.session().unwrap_err(), Error::Usb(_)));
    let (r, steps) = w.steps();
    assert_eq!(r.unwrap(), Outcome::Done);
    assert_eq!(steps[2], Step::Verified("userdata".into()));
    w.assert_installed();
}

#[test]
fn a_cut_cable_mid_lk_never_reaches_userdata() {
    let mut w = world();
    w.sim.faults.cut_after = Some(0x1000);
    assert!(w.session().is_err());
    assert_ne!(w.part("lk_a"), sim::stock_lk(0x11), "half written");
    let before = w.part("userdata");
    assert_eq!(w.session().unwrap(), next("lk_a"));
    assert_eq!(w.session().unwrap(), next("lk_b"));
    assert_eq!(w.part("userdata"), before, "userdata waits for both slots");
    assert_eq!(w.session().unwrap(), Outcome::Done);
    w.assert_installed();
}

#[test]
fn a_write_that_does_not_read_back_fails_and_is_written_again() {
    let mut w = world();
    w.sim.faults.corrupt = true;
    let e = w.session().unwrap_err();
    assert_eq!(
        e.to_string(),
        "lk_a did not read back as written; connect the phone again to write it again"
    );
    assert_eq!(w.session().unwrap(), next("lk_a"));
    w.session().unwrap();
    w.sim.faults.corrupt = true;
    assert!(w.session().is_err(), "userdata's samples catch it");
    assert_eq!(w.session().unwrap(), Outcome::Done);
    w.assert_installed();
}

#[test]
fn an_agent_that_stops_after_a_write_is_checked_next_session() {
    let mut w = world();
    w.sim.faults = Faults {
        one_write: true,
        ..Faults::default()
    };
    assert!(w.session().is_err(), "the read-back gets no answer");
    let (r, steps) = w.steps();
    assert!(r.is_err());
    assert_eq!(
        steps[0],
        Step::Holds("lk_a".into()),
        "verified at the start instead"
    );
    assert!(w.session().is_err());
    assert_eq!(w.session().unwrap(), Outcome::Done);
    w.assert_installed();
}

#[test]
fn refuses_the_wrong_phone_or_an_image_too_big() {
    let mut w = world();
    let backups = w.backups();
    let t = Target {
        install: &w.install,
        tag: "q25",
        backups: &backups,
    };
    let table = read_table(&mut w.sim, 4096).unwrap();
    let other = Identity {
        hwcode: 0x0766,
        ..Sim::identity()
    };
    let e = install(
        &mut w.sim,
        &t,
        &table,
        &other,
        BOOT_SIZE,
        &w.files,
        &w.plan,
        &mut |_| {},
    );
    let e = e.unwrap_err();
    assert!(
        matches!(e, Error::Refused(_)),
        "another session cannot help"
    );
    assert!(e.to_string().contains("not the 0x1208"));
    let big = Plan {
        size: 1 << 40,
        ..w.plan.clone()
    };
    let e = install(
        &mut w.sim,
        &t,
        &table,
        &Sim::identity(),
        BOOT_SIZE,
        &w.files,
        &big,
        &mut |_| {},
    );
    assert!(e.unwrap_err().to_string().contains("bigger than"));
    let nameless = Identity {
        meid: None,
        ..Sim::identity()
    };
    let e = install(
        &mut w.sim,
        &t,
        &table,
        &nameless,
        BOOT_SIZE,
        &w.files,
        &w.plan,
        &mut |_| {},
    );
    assert!(e.unwrap_err().to_string().contains("ME ID"));
    assert!(!backups.exists(), "nothing was read or saved");
}

#[test]
fn restores_android_from_the_backup() {
    let mut w = world();
    assert!(w.restore().unwrap_err().to_string().contains("no backup"));
    while w.session().unwrap() != Outcome::Done {}
    assert_eq!(w.restore().unwrap(), next("userdata"));
    assert!(w.part("userdata")[..64 << 20].iter().all(|&b| b == 0));
    assert_eq!(w.restore().unwrap(), next("lk_a"));
    assert_eq!(w.restore().unwrap(), Outcome::Done);
    assert_eq!(w.part("lk_a"), sim::stock_lk(0x11));
    assert_eq!(w.part("lk_b"), sim::stock_lk(0x12));
    assert_eq!(w.restore().unwrap(), Outcome::Done, "already restored");
    assert_eq!(w.session().unwrap(), next("lk_a"), "and it installs again");
}

#[test]
fn restore_refuses_a_backup_of_other_partitions() {
    let mut w = world();
    w.session().unwrap();
    w.sim.reconnect();
    let table = read_table(&mut w.sim, 4096).unwrap();
    let parts: Vec<(&str, u64, u64)> = table
        .partitions
        .iter()
        .map(|p| {
            let shrink = u64::from(p.name == "userdata");
            (
                p.name.as_str(),
                p.offset / 4096,
                (p.offset + p.size) / 4096 - 1 - shrink,
            )
        })
        .collect();
    let raw = sim::gpt(&parts, w.sim.user_size / 4096);
    w.sim
        .write_flash(Area::User, 0, raw.len() as u64, &mut &raw[..], &mut |_| {})
        .unwrap();
    let e = w.restore().unwrap_err().to_string();
    assert!(e.contains("not the ones on this phone"), "{e}");
}

#[test]
fn samples_cover_both_ends_and_the_middle() {
    let e = |start, len| Extent { start, len };
    let s = samples(&[e(0, 8 << 20), e(100 << 20, 4096), e(200 << 20, 1 << 20)]);
    assert_eq!(
        s,
        [
            (0, 1 << 20),
            (100 << 20, 4096),
            ((201 << 20) - SAMPLE, SAMPLE)
        ]
    );
    assert_eq!(samples(&[e(0, 4096)]), [(0, 4096)]);
}
