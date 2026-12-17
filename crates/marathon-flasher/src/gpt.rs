// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! GUID partition tables, read the way scripts/flash/q25-install reads the
//! Q25's: the header in the second sector, then the entries it names.

use crate::Error;

const SIGNATURE: &[u8; 8] = b"EFI PART";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub alternate_lba: u64,
    pub entries_lba: u64,
    pub count: u32,
    pub entry_size: u32,
    entries_crc: u32,
}

impl Header {
    /// The header in HEAD's second sector of SECTOR bytes.
    pub fn parse(head: &[u8], sector: usize) -> Result<Self, Error> {
        let h = head
            .get(sector..2 * sector)
            .ok_or_else(|| bad("the first sectors are cut short"))?;
        if &h[..8] != SIGNATURE {
            return Err(bad(&format!("no GPT with {sector}-byte sectors")));
        }
        let size = le32(h, 12) as usize;
        if !(92..=sector).contains(&size) {
            return Err(bad("its header has an impossible size"));
        }
        let mut copy = h[..size].to_vec();
        copy[16..20].fill(0);
        if crc32fast::hash(&copy) != le32(h, 16) {
            return Err(bad("its header is damaged"));
        }
        let header = Self {
            alternate_lba: le64(h, 32),
            entries_lba: le64(h, 72),
            count: le32(h, 80),
            entry_size: le32(h, 84),
            entries_crc: le32(h, 88),
        };
        if header.entry_size < 128 || header.count > 4096 {
            return Err(bad("its header has impossible entries"));
        }
        Ok(header)
    }

    /// How much of the disk to read for the entries.
    pub fn end(&self, sector: usize) -> u64 {
        let end =
            self.entries_lba * sector as u64 + u64::from(self.count) * u64::from(self.entry_size);
        end.div_ceil(sector as u64) * sector as u64
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    pub name: String,
    pub offset: u64,
    pub size: u64,
}

/// The partitions in DATA, the disk's start through `header.end()`.
pub fn partitions(header: &Header, data: &[u8], sector: usize) -> Result<Vec<Partition>, Error> {
    let start = usize::try_from(header.entries_lba)? * sector;
    let len = header.count as usize * header.entry_size as usize;
    let entries = data
        .get(start..start + len)
        .ok_or_else(|| bad("its entries are cut short"))?;
    if crc32fast::hash(entries) != header.entries_crc {
        return Err(bad("its entries are damaged"));
    }
    let sector = sector as u64;
    Ok(entries
        .chunks_exact(header.entry_size as usize)
        .filter(|e| e[..16] != [0; 16])
        .map(|e| {
            let (first, last) = (le64(e, 32), le64(e, 40));
            let name: Vec<u16> = e[56..128]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&c| c != 0)
                .collect();
            Partition {
                name: String::from_utf16_lossy(&name),
                offset: first * sector,
                size: (last + 1).saturating_sub(first) * sector,
            }
        })
        .collect())
}

fn bad(what: &str) -> Error {
    Error::Protocol(format!("the partition table: {what}"))
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn le64(b: &[u8], at: usize) -> u64 {
    let mut w = [0; 8];
    w.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(w)
}
