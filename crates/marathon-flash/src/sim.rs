// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! A simulated Zinwa Q25 in download mode, for tests and for running the
//! app without a phone: its storage in memory, and the faults a real one
//! has (a cut cable, an agent that answers nothing after a write, a write
//! that does not read back).

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::thread;
use std::time::Duration;

use crate::backup::Reader;
use crate::install::Phone;
use crate::mtk::brom::{Identity, TargetConfig};
use crate::mtk::xml::Area;
use crate::{lk, Error};

const SECTOR: u64 = 4096;
const SMALL: u64 = 64 << 10;
pub const BOOT_SIZE: u64 = 256 << 10;
pub const USERDATA_SIZE: u64 = 64 << 20;
const SUPER_SIZE: u64 = 256 << 10;

/// What goes wrong in the next session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Faults {
    /// The next write longer than this stops after this many bytes, and
    /// the phone with it.
    pub cut_after: Option<u64>,
    /// After its first write the agent answers nothing more (the
    /// one-write-per-session agent).
    pub one_write: bool,
    /// The next write lands with its first byte flipped.
    pub corrupt: bool,
}

pub struct Sim {
    blocks: BTreeMap<u64, Vec<u8>>,
    pub user_size: u64,
    pub boot: Vec<u8>,
    pub faults: Faults,
    /// The phone stopped answering in this session.
    gone: bool,
    writes: usize,
    /// A pause per MiB moved, to watch it go.
    pub pace: Duration,
}

/// The partitions, in order: the Q25's backup list, both lk slots and
/// userdata.
fn layout() -> Vec<(&'static str, u64)> {
    let mut parts = vec![("lk_a", lk::LK_SIZE), ("lk_b", lk::LK_SIZE)];
    for name in [
        "boot_a",
        "boot_b",
        "vendor_boot_a",
        "vendor_boot_b",
        "init_boot_a",
        "init_boot_b",
        "dtbo_a",
        "dtbo_b",
        "vbmeta_a",
        "vbmeta_b",
        "vbmeta_system_a",
        "vbmeta_system_b",
        "vbmeta_vendor_a",
        "vbmeta_vendor_b",
        "seccfg",
        "proinfo",
        "nvram",
        "nvdata",
        "nvcfg",
        "protect1",
        "protect2",
        "persist",
    ] {
        parts.push((name, SMALL));
    }
    parts.extend([
        ("md1img_a", SMALL),
        ("md1img_b", SMALL),
        ("super", SUPER_SIZE),
    ]);
    parts.push(("userdata", USERDATA_SIZE));
    parts
}

/// A GPT with 4 KiB sectors: header in sector 1, 32 entries from sector 2.
pub(crate) fn gpt(parts: &[(&str, u64, u64)], disk_sectors: u64) -> Vec<u8> {
    const S: usize = 4096;
    let mut d = vec![0u8; 3 * S];
    for (i, (name, first, last)) in parts.iter().enumerate() {
        let e = &mut d[2 * S + i * 128..2 * S + (i + 1) * 128];
        e[..16].fill(0xaa);
        e[16..20].copy_from_slice(&u32::try_from(i + 1).unwrap_or(0).to_le_bytes());
        e[32..40].copy_from_slice(&first.to_le_bytes());
        e[40..48].copy_from_slice(&last.to_le_bytes());
        for (j, c) in name.encode_utf16().enumerate() {
            e[56 + 2 * j..58 + 2 * j].copy_from_slice(&c.to_le_bytes());
        }
    }
    let entries_crc = crc32fast::hash(&d[2 * S..2 * S + 32 * 128]);
    let h = &mut d[S..S + 92];
    h[..8].copy_from_slice(b"EFI PART");
    h[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    h[12..16].copy_from_slice(&92u32.to_le_bytes());
    h[24..32].copy_from_slice(&1u64.to_le_bytes());
    h[32..40].copy_from_slice(&(disk_sectors - 1).to_le_bytes());
    h[72..80].copy_from_slice(&2u64.to_le_bytes());
    h[80..84].copy_from_slice(&32u32.to_le_bytes());
    h[84..88].copy_from_slice(&128u32.to_le_bytes());
    h[88..92].copy_from_slice(&entries_crc.to_le_bytes());
    let crc = crc32fast::hash(h);
    h[16..20].copy_from_slice(&crc.to_le_bytes());
    d
}

/// A stock lk image: lk, its certificate, `bl2_ext` and aee, the last main
/// part marked as the end, padded to 4 MiB.
pub fn stock_lk(seed: u8) -> Vec<u8> {
    let part = |body: &[u8], name: &[u8], cert: bool, last: bool| {
        let mut h = vec![0u8; 512];
        h[..4].copy_from_slice(&0x5888_1688u32.to_le_bytes());
        h[4..8].copy_from_slice(&u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
        h[8..8 + name.len()].copy_from_slice(name);
        h[48..52].copy_from_slice(&0x5889_1689u32.to_le_bytes());
        h[60..64].copy_from_slice(&(u32::from(cert) << 25).to_le_bytes());
        h[64..68].copy_from_slice(&u32::from(last).to_le_bytes());
        h[68..72].copy_from_slice(&16u32.to_le_bytes());
        let mut p = [h, body.to_vec()].concat();
        p.resize(p.len().div_ceil(16) * 16, 0);
        p
    };
    let mut img = [
        part(&[seed; 3000], b"lk\0", false, false),
        part(&[0xc1; 700], b"cert1\0", true, false),
        part(&[0x22; 1200], b"bl2_ext\0", false, false),
        part(&[0x33; 900], b"aee\0", false, true),
    ]
    .concat();
    img.resize(usize::try_from(lk::LK_SIZE).unwrap_or(0), 0);
    img
}

/// The Q25's U-Boot, as far as the installer can tell.
pub fn uboot() -> Vec<u8> {
    [b"U-Boot for the ".as_slice(), lk::UBOOT_MARK, &[0x55; 1000]].concat()
}

/// The head of an md1img partition that holds a modem image.
fn md1img() -> Vec<u8> {
    let mut d = vec![0u8; 4096];
    d[..4].copy_from_slice(&0x5888_1688u32.to_le_bytes());
    d[8..14].copy_from_slice(b"md1rom");
    d
}

/// Android's super partition: dynamic-partition metadata for both slots,
/// each slot's system and vendor an ext4 file system.
fn android_super() -> Vec<u8> {
    let mut disk = vec![0u8; usize::try_from(SUPER_SIZE).unwrap_or(0)];
    disk[4096..4100].copy_from_slice(&0x616C_4467u32.to_le_bytes());
    disk[4096 + 40..4096 + 44].copy_from_slice(&4096u32.to_le_bytes());
    for (slot, s) in ["a", "b"].iter().enumerate() {
        let names = [format!("system_{s}"), format!("vendor_{s}")];
        let meta = 3 * 4096 + slot * 4096;
        let header = 128;
        disk[meta..meta + 4].copy_from_slice(&0x414C_5030u32.to_le_bytes());
        disk[meta + 8..meta + 12]
            .copy_from_slice(&u32::try_from(header).unwrap_or(0).to_le_bytes());
        for (at, v) in [(80, 0), (84, 2), (88, 52), (92, 104), (96, 2), (100, 24)] {
            disk[meta + at..meta + at + 4].copy_from_slice(&u32::to_le_bytes(v));
        }
        for (i, name) in names.iter().enumerate() {
            let entry = meta + header + i * 52;
            disk[entry..entry + name.len()].copy_from_slice(name.as_bytes());
            disk[entry + 40..entry + 44]
                .copy_from_slice(&u32::try_from(i).unwrap_or(0).to_le_bytes());
            disk[entry + 44..entry + 48].copy_from_slice(&1u32.to_le_bytes());
            let start = (64 << 10) + (slot * 2 + i) * (16 << 10);
            let extent = meta + header + 104 + i * 24;
            disk[extent..extent + 8].copy_from_slice(&32u64.to_le_bytes());
            disk[extent + 12..extent + 20].copy_from_slice(&(start as u64 / 512).to_le_bytes());
            disk[start + 1024 + 56..start + 1024 + 58].copy_from_slice(&0xEF53u16.to_le_bytes());
        }
    }
    disk
}

impl Sim {
    /// A Q25 with Android on it: stock lk in both slots, every partition
    /// in the backup list filled, and userdata full of Android's data.
    pub fn q25() -> Self {
        let mut at = 6;
        let mut table = Vec::new();
        for (name, size) in layout() {
            table.push((name, at, at + size / SECTOR - 1));
            at += size / SECTOR;
        }
        let user_size = (at + 6) * SECTOR;
        let mut sim = Self {
            blocks: BTreeMap::new(),
            user_size,
            boot: (0..BOOT_SIZE).map(|i| (i % 241) as u8).collect(),
            faults: Faults::default(),
            gone: false,
            writes: 0,
            pace: Duration::ZERO,
        };
        sim.put(0, &gpt(&table, user_size / SECTOR));
        for (i, (name, first, last)) in table.iter().enumerate() {
            let (offset, len) = (first * SECTOR, (last - first + 1) * SECTOR);
            let data = match *name {
                "lk_a" => stock_lk(0x11),
                "lk_b" => stock_lk(0x12),
                "userdata" => vec![0xad; 8 << 20],
                "md1img_a" | "md1img_b" => md1img(),
                "super" => android_super(),
                _ => vec![u8::try_from(i).unwrap_or(0); usize::try_from(len).unwrap_or(0)],
            };
            sim.put(offset, &data);
        }
        sim
    }

    pub fn identity() -> Identity {
        Identity {
            hwcode: 0x1208,
            hw_sub_code: 0x8a00,
            hwver: 0xca00,
            target: TargetConfig(0xe0),
            blver: 3,
            bromver: 5,
            meid: Some((0..16).map(|i| i * 0x11).collect()),
            socid: Some((0..32).collect()),
            ..Identity::default()
        }
    }

    /// The phone restarted into download mode: a new session.
    /// Overwrites the head of the md1img partitions, as another system
    /// would: neither slot holds the phone's modem image any more.
    pub fn wipe_modem(&mut self) -> Result<(), Error> {
        let table = crate::read_table(self, SECTOR)?;
        for slot in ["md1img_a", "md1img_b"] {
            if let Some(p) = table.get(slot) {
                self.put(p.offset, &[0; 4096]);
            }
        }
        Ok(())
    }

    pub fn reconnect(&mut self) {
        self.gone = false;
        self.writes = 0;
    }

    fn put(&mut self, offset: u64, data: &[u8]) {
        let mut pos = offset;
        let mut rest = data;
        while !rest.is_empty() {
            let (block, within) = (pos / SECTOR, usize::try_from(pos % SECTOR).unwrap_or(0));
            let n = rest.len().min(4096 - within);
            let b = self.blocks.entry(block).or_insert_with(|| vec![0; 4096]);
            b[within..within + n].copy_from_slice(&rest[..n]);
            rest = &rest[n..];
            pos += n as u64;
        }
    }

    pub fn get(&self, offset: u64, len: u64) -> Vec<u8> {
        let mut out = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
        let mut pos = offset;
        while pos < offset + len {
            let (block, within) = (pos / SECTOR, usize::try_from(pos % SECTOR).unwrap_or(0));
            let n = usize::try_from((offset + len - pos).min(SECTOR - within as u64)).unwrap_or(0);
            match self.blocks.get(&block) {
                Some(b) => out.extend(&b[within..within + n]),
                None => out.resize(out.len() + n, 0),
            }
            pos += n as u64;
        }
        out
    }

    fn answer(&self) -> Result<(), Error> {
        if self.gone {
            return Err(Error::Usb(io::ErrorKind::TimedOut.into()));
        }
        Ok(())
    }

    fn pause(&self, bytes: usize) {
        if !self.pace.is_zero() {
            #[allow(clippy::cast_precision_loss, reason = "a pause")]
            thread::sleep(self.pace.mul_f64(bytes as f64 / f64::from(1u32 << 20)));
        }
    }
}

impl Reader for Sim {
    fn read_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        sink: &mut dyn Write,
    ) -> Result<(), Error> {
        self.answer()?;
        let data = match area {
            Area::User if offset + len <= self.user_size => self.get(offset, len),
            Area::Boot1 if offset + len <= self.boot.len() as u64 => {
                self.boot[usize::try_from(offset)?..usize::try_from(offset + len)?].to_vec()
            }
            _ => {
                return Err(Error::Protocol(format!(
                    "a read past the end at {offset:#x}"
                )))
            }
        };
        for piece in data.chunks(1 << 20) {
            self.pause(piece.len());
            sink.write_all(piece)?;
        }
        Ok(())
    }
}

impl Phone for Sim {
    fn write_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        src: &mut dyn Read,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), Error> {
        self.answer()?;
        if area != Area::User || offset + len > self.user_size || !len.is_multiple_of(512) {
            return Err(Error::Protocol("the phone refused the write".into()));
        }
        let cut = self.faults.cut_after.filter(|&c| c < len);
        if cut.is_some() {
            self.faults.cut_after = None;
        }
        let corrupt = std::mem::take(&mut self.faults.corrupt);
        let mut buf = vec![0; 1 << 20];
        let mut done = 0;
        while done < len {
            let n = usize::try_from((len - done).min(buf.len() as u64))?;
            src.read_exact(&mut buf[..n])?;
            if let Some(c) = cut.filter(|&c| done + n as u64 > c) {
                let keep = usize::try_from(c - done)?;
                self.put(offset + done, &buf[..keep]);
                self.gone = true;
                return Err(Error::Usb(io::ErrorKind::BrokenPipe.into()));
            }
            if corrupt && done == 0 {
                buf[0] ^= 0x40;
            }
            self.put(offset + done, &buf[..n]);
            self.pause(n);
            done += n as u64;
            progress(done);
        }
        self.writes += 1;
        if self.faults.one_write {
            self.gone = true;
        }
        Ok(())
    }
}
