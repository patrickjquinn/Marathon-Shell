// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Marathon Flash: installs Marathon on phones over USB.
//!
//! Its MediaTek support is a port of mtkclient's protocol code
//! (<https://github.com/bkerler/mtkclient>, GPL-3.0), which is why the crate
//! is GPL-3.0 too.

pub mod backup;
pub mod device;
pub mod gpt;
pub mod image;
pub mod install;
pub mod lk;
pub mod mtk;
pub mod release;
#[cfg(test)]
mod replay;
pub mod sim;
pub mod stock;
#[cfg(test)]
mod tests;
pub mod usb;

use mtk::xml::{Area, Da};
use usb::Pipe;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Usb(#[from] std::io::Error),
    #[error("{0}")]
    Protocol(String),
    /// Nothing was written, and trying again changes nothing.
    #[error("{0}")]
    Refused(String),
    /// The release's checksum list has no signature, or not the release key's.
    #[error("{0}")]
    Signature(String),
    #[error("{}: {source}", path.display())]
    File {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    #[error("a size out of range: {0}")]
    Size(#[from] std::num::TryFromIntError),
}

/// The phone's partition table: its raw bytes, sector 0 through the
/// entries, and the partitions they list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    pub raw: Vec<u8>,
    pub partitions: Vec<gpt::Partition>,
}

impl Table {
    pub fn get(&self, name: &str) -> Option<&gpt::Partition> {
        self.partitions.iter().find(|p| p.name == name)
    }
}

/// The partition table in the phone's user area.
pub fn table<P: Pipe>(da: &mut Da<P>) -> Result<Table, Error> {
    let sector = da.storage.page_size();
    read_table(da, sector)
}

/// The partition table in the user area of storage with SECTOR-byte sectors.
pub fn read_table<R: backup::Reader>(r: &mut R, sector: u64) -> Result<Table, Error> {
    let head = read(r, Area::User, 0, 2 * sector)?;
    let sector = usize::try_from(sector)?;
    let header = gpt::Header::parse(&head, sector)?;
    let raw = read(r, Area::User, 0, header.end(sector))?;
    let partitions = gpt::partitions(&header, &raw, sector)?;
    Ok(Table { raw, partitions })
}

pub fn read<R: backup::Reader>(
    r: &mut R,
    area: Area,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    r.read_flash(area, offset, len, &mut out)?;
    Ok(out)
}

/// BYTES for people to read: "512 B", "4.0 KiB", "1.5 GiB".
#[allow(clippy::cast_precision_loss, reason = "a size for people to read")]
pub fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GiB", b as f64 / f64::from(1u32 << 30)),
        b if b >= 1 << 20 => format!("{:.1} MiB", b as f64 / f64::from(1u32 << 20)),
        b if b >= 1 << 10 => format!("{:.1} KiB", b as f64 / 1024.0),
        b => format!("{b} B"),
    }
}
