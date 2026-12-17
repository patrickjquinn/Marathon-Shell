// SPDX-FileCopyrightText: 2018-2025 B. Kerler (mtkclient)
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only
//
// Ported from mtkclient (https://github.com/bkerler/mtkclient, commit
// a6a7147e), Library/DA/daconfig.py: DA, EntryRegion, parse_da_loader and
// setup.

//! Download agent files (`MTK_DA_V6.bin` and its kind): one header, then an
//! entry per chip naming where its two stages are.

use crate::Error;

/// Where a stage is in the file, where it runs, and its signature's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub offset: u32,
    pub len: u32,
    pub addr: u32,
    pub start_offset: u32,
    pub sig_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub hw_code: u16,
    pub hw_sub_code: u16,
    pub hw_version: u16,
    pub sw_version: u16,
    pub regions: Vec<Region>,
}

/// A stage ready to send: its bytes, load address and signature size.
pub struct Stage<'a> {
    pub data: &'a [u8],
    pub addr: u32,
    pub sig_len: u32,
}

pub struct Loader {
    pub data: Vec<u8>,
    /// The file is a v6 (XML) agent.
    pub v6: bool,
    pub entries: Vec<Entry>,
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

const HEADER: usize = 0x68;
const ENTRIES: usize = 0x6c;
const REGION: usize = 20;

impl Loader {
    pub fn parse(data: Vec<u8>) -> Result<Self, Error> {
        let bad = || Error::Protocol("not a MediaTek download agent file".into());
        if data.len() < ENTRIES + 0xdc {
            return Err(bad());
        }
        let v6 = data[..HEADER].windows(9).any(|w| w == b"MTK_DA_v6");
        let count = le32(&data, HEADER) as usize;
        // Old loaders have 0xD8-byte entries, so the second starts with DA DA there.
        let old = data[ENTRIES + 0xd8..ENTRIES + 0xda] == [0xda, 0xda];
        let size = if old { 0xd8 } else { 0xdc };
        let mut entries: Vec<Entry> = Vec::new();
        for i in 0..count {
            let e = data
                .get(ENTRIES + i * size..ENTRIES + (i + 1) * size)
                .ok_or_else(bad)?;
            let at = if old { 8 } else { 12 };
            let region_count = usize::from(le16(e, at + 6));
            let regions = (0..region_count)
                .map(|r| {
                    let b = e
                        .get(at + 8 + r * REGION..at + 8 + (r + 1) * REGION)
                        .ok_or_else(bad)?;
                    Ok(Region {
                        offset: le32(b, 0),
                        len: le32(b, 4),
                        addr: le32(b, 8),
                        start_offset: le32(b, 12),
                        sig_len: le32(b, 16),
                    })
                })
                .collect::<Result<_, Error>>()?;
            let entry = Entry {
                hw_code: le16(e, 2),
                hw_sub_code: le16(e, 4),
                hw_version: le16(e, 6),
                sw_version: if old { 0 } else { le16(e, 8) },
                regions,
            };
            let known = entries.iter().any(|d| {
                d.hw_code == entry.hw_code
                    && d.hw_version == entry.hw_version
                    && d.sw_version == entry.sw_version
            });
            if entry.hw_code != 0 && !known {
                entries.push(entry);
            }
        }
        Ok(Self { data, v6, entries })
    }

    /// `DAconfig.setup`: the first entry for the chip no newer than it.
    pub fn entry(&self, dacode: u16, hwver: u16, swver: u16) -> Option<&Entry> {
        self.entries.iter().find(|e| {
            e.hw_code == dacode
                && (e.hw_version <= hwver || hwver == 0)
                && (e.sw_version <= swver || swver == 0)
        })
    }

    /// Stage 1 (region 1) and stage 2 (region 2) of ENTRY.
    pub fn stages(&self, entry: &Entry) -> Result<(Stage<'_>, Stage<'_>), Error> {
        let stage = |i: usize| {
            let r = entry
                .regions
                .get(i)
                .ok_or_else(|| Error::Protocol(format!("the download agent has no stage {i}")))?;
            let start = r.offset as usize;
            let data = self
                .data
                .get(start..start + r.len as usize)
                .ok_or_else(|| {
                    Error::Protocol(format!("stage {i} of the download agent is cut short"))
                })?;
            Ok::<_, Error>(Stage {
                data,
                addr: r.addr,
                sig_len: r.sig_len,
            })
        };
        Ok((stage(1)?, stage(2)?))
    }
}
