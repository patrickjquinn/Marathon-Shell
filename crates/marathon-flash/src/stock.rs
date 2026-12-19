// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The phone's own modem software. Marathon copies the modem image
//! (md1img), the IMS daemons (vendor, with system's libraries) and the GNSS
//! image (vendor) from one Android slot to the carrier on its first start
//! (q25-modem's q25-stock-copy), and checks there that md1img, vendor and
//! system are the same build. A port of q25-install's `check_stock`.

use crate::backup::Reader;
use crate::gpt::Partition;
use crate::mtk::xml::Area;
use crate::{read, Error, Table};

const BLOCK: u64 = 4096;
const LP_GEOMETRY_MAGIC: u32 = 0x616C_4467;
const LP_HEADER_MAGIC: u32 = 0x414C_5030;
const EXT4_MAGIC: u16 = 0xEF53;

pub const WARNING: &str = "Marathon takes the phone's modem software (for texts, VoLTE calls and GNSS) \
from Android's partitions. Neither slot holds it intact, so after installing the phone will be \
without texts and VoLTE calls, or without the mobile network, and Settings > Mobile network will say so";

/// Each slot's reason it can't give Marathon the modem software; empty
/// when one slot can.
pub fn problems<R: Reader>(r: &mut R, table: &Table) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    for slot in ['a', 'b'] {
        match slot_problem(r, table, slot)? {
            None => return Ok(Vec::new()),
            Some(why) => out.push(format!("slot {slot}: {why}")),
        }
    }
    Ok(out)
}

fn slot_problem<R: Reader>(r: &mut R, table: &Table, slot: char) -> Result<Option<String>, Error> {
    let md1 = table.get(&format!("md1img_{slot}"));
    if md1.map_or(Ok(true), |p| {
        read(r, Area::User, p.offset, BLOCK).map(|b| b.get(8..14) != Some(b"md1rom"))
    })? {
        return Ok(Some(format!("md1img_{slot} holds no modem image")));
    }
    let Some(sup) = table.get("super") else {
        return Ok(Some("super holds no partition table".into()));
    };
    let Some(parts) = lp_partitions(r, sup, u64::from(slot == 'b'))? else {
        return Ok(Some("super holds no partition table".into()));
    };
    for name in [format!("system_{slot}"), format!("vendor_{slot}")] {
        if parts.iter().any(|(n, _)| *n == format!("{name}-cow")) {
            return Ok(Some(format!(
                "{name} is in the middle of an Android update"
            )));
        }
        let Some(&(start, _)) = parts
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, e)| e.first())
        else {
            return Ok(Some(format!("super has no {name}")));
        };
        let head = read(r, Area::User, sup.offset + start, BLOCK)?;
        if u16_at(&head, 1024 + 56) != Some(EXT4_MAGIC) {
            return Ok(Some(format!(
                "{name} holds no file system Marathon can read; Android or another system has overwritten it"
            )));
        }
    }
    Ok(None)
}

/// A partition in super's metadata and its extents: (offset in super, length).
type LpPartition = (String, Vec<(u64, u64)>);

/// SLOT's partitions in super's metadata, if it has any.
fn lp_partitions<R: Reader>(
    r: &mut R,
    sup: &Partition,
    slot: u64,
) -> Result<Option<Vec<LpPartition>>, Error> {
    let geometry = read(r, Area::User, sup.offset + BLOCK, BLOCK)?;
    if u32_at(&geometry, 0) != Some(LP_GEOMETRY_MAGIC) {
        return Ok(None);
    }
    let Some(max) = u32_at(&geometry, 40).map(u64::from) else {
        return Ok(None);
    };
    let at = sup.offset + 3 * BLOCK + slot * max;
    if max == 0 || at + max > sup.offset + sup.size {
        return Ok(None);
    }
    Ok(parse_metadata(&read(
        r,
        Area::User,
        at,
        max.div_ceil(BLOCK) * BLOCK,
    )?))
}

fn parse_metadata(head: &[u8]) -> Option<Vec<LpPartition>> {
    if u32_at(head, 0)? != LP_HEADER_MAGIC {
        return None;
    }
    let field = |at| u32_at(head, at).and_then(|v| usize::try_from(v).ok());
    let tables = head.get(field(8)?..)?;
    let (poff, pnum, psize) = (field(80)?, field(84)?, field(88)?);
    let (eoff, esize) = (field(92)?, field(100)?);
    let mut parts = Vec::new();
    for i in 0..pnum {
        let e = tables.get(poff + i * psize..)?.get(..52)?;
        let name = String::from_utf8_lossy(e.get(..36)?)
            .trim_end_matches('\0')
            .to_owned();
        let first = usize::try_from(u32_at(e, 40)?).ok()?;
        let count = usize::try_from(u32_at(e, 44)?).ok()?;
        let mut extents = Vec::new();
        for j in first..first + count {
            let x = tables.get(eoff + j * esize..)?.get(..24)?;
            extents.push((u64_at(x, 12)? * 512, u64_at(x, 0)? * 512));
        }
        parts.push((name, extents));
    }
    Some(parts)
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}
