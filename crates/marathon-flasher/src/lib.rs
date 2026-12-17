// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Marathon Flasher: installs Marathon on phones over USB.
//!
//! Its MediaTek support is a port of mtkclient's protocol code
//! (<https://github.com/bkerler/mtkclient>, GPL-3.0), which is why the crate
//! is GPL-3.0 too.

pub mod device;
pub mod gpt;
pub mod mtk;
#[cfg(test)]
mod replay;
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
    #[error("a size out of range: {0}")]
    Size(#[from] std::num::TryFromIntError),
}

/// The phone's partition table, from its user area.
pub fn partitions<P: Pipe>(da: &mut Da<P>) -> Result<Vec<gpt::Partition>, Error> {
    let sector = da.storage.page_size();
    let head = da.read(Area::User, 0, 2 * sector)?;
    let sector = usize::try_from(sector)?;
    let header = gpt::Header::parse(&head, sector)?;
    let data = da.read(Area::User, 0, header.end(sector))?;
    gpt::partitions(&header, &data, sector)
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
