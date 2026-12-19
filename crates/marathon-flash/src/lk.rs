// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! MediaTek lk images, and U-Boot spliced in as their first part, byte for
//! byte as scripts/flash/q25-install and gimme-uboot.py build it.

use crate::Error;

pub const LK_SIZE: u64 = 4 << 20;
/// The Q25 U-Boot's marker.
pub const UBOOT_MARK: &[u8] = b"mt6789-q25";
/// U-Boot restarts itself from this much of `lk_a`.
const HANDOFF_LIMIT: usize = 0x120 * 4096;
const LK_MAGIC: u32 = 0x5888_1688;
const LK_EXT: u32 = 0x5889_1689;
const BLOCK: usize = 4096;

fn u32_at(b: &[u8], off: usize) -> u32 {
    b.get(off..off + 4)
        .map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

fn is_cert(img: &[u8], off: usize) -> bool {
    off + 512 <= img.len() && u32_at(img, off) == LK_MAGIC && u32_at(img, off + 60) >> 24 == 2
}

fn bad(what: &str) -> Error {
    Error::Protocol(format!("lk_a {what}"))
}

/// Each part of an lk image: start, end, and whether it is a certificate.
pub fn parts(img: &[u8]) -> Result<Vec<(usize, usize, bool)>, Error> {
    if img.len() < 512 || u32_at(img, 0) != LK_MAGIC || &img[8..11] != b"lk\0" {
        return Err(bad("does not hold an lk image"));
    }
    let mut parts = Vec::new();
    let mut off = 0;
    while off + 512 <= img.len() && u32_at(img, off) == LK_MAGIC {
        if u32_at(img, off + 48) != LK_EXT {
            return Err(bad("has a part without an extended header"));
        }
        let (last, align) = (u32_at(img, off + 64), u32_at(img, off + 68) as usize);
        let mut end = off + 512 + u32_at(img, off + 4) as usize;
        if align > 0 {
            end = end.div_ceil(align) * align;
        }
        if end > img.len() {
            return Err(bad("is cut short"));
        }
        parts.push((off, end, u32_at(img, off + 60) >> 24 == 2));
        off = end;
        // gimme-uboot.py marks the last part before the certificates as the end too.
        if last != 0 && !is_cert(img, off) {
            return Ok(parts);
        }
    }
    Err(bad("has a part list that does not end"))
}

/// Whether IMG's first part is Marathon's U-Boot.
pub fn is_marathon(img: &[u8]) -> Result<bool, Error> {
    let (start, end, _) = parts(img)?[0];
    Ok(img[start..end]
        .windows(UBOOT_MARK.len())
        .any(|w| w == UBOOT_MARK))
}

/// The phone's LK image with UBOOT as its first part, padded to whole 4 KiB
/// blocks. MediaTek's other parts and every certificate stay byte for byte.
pub fn splice(lk: &[u8], uboot: &[u8]) -> Result<Vec<u8>, Error> {
    if !uboot.windows(UBOOT_MARK.len()).any(|w| w == UBOOT_MARK) {
        return Err(Error::Protocol(
            "the U-Boot file is not the Zinwa Q25 U-Boot".into(),
        ));
    }
    let parts = parts(lk)?;
    let mut head = lk[..512].to_vec();
    let size = uboot.len().div_ceil(16) * 16;
    let align = (u32_at(&head, 68) as usize).max(1);
    let first = 512 + size.div_ceil(align) * align;
    if 512 + size > HANDOFF_LIMIT {
        return Err(Error::Protocol(
            "the U-Boot file is too big for lk_a".into(),
        ));
    }
    head[4..8].copy_from_slice(&u32::try_from(size)?.to_le_bytes());
    head[8..40].fill(0);
    head[8..10].copy_from_slice(b"lk");
    head[40..48].fill(0xff);
    let mut blocks = vec![[head, uboot.to_vec(), vec![0; first - 512 - uboot.len()]].concat()];
    blocks.extend(parts[1..].iter().map(|&(s, e, _)| lk[s..e].to_vec()));
    let main: Vec<usize> = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.2)
        .map(|(i, _)| i)
        .collect();
    for &i in &main {
        let last = u32::from(main.last() == Some(&i));
        blocks[i][64..68].copy_from_slice(&last.to_le_bytes());
    }
    let mut out = blocks.concat();
    if out.len() as u64 > LK_SIZE {
        return Err(Error::Protocol("the new lk image does not fit lk_a".into()));
    }
    out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    fn stock() -> Vec<u8> {
        crate::sim::stock_lk(0x11)
    }

    fn uboot() -> Vec<u8> {
        crate::sim::uboot()
    }

    #[test]
    fn reads_a_stock_image() {
        let p = parts(&stock()).unwrap();
        assert_eq!(p.len(), 4);
        assert!(p[1].2 && !p[0].2);
        assert!(!is_marathon(&stock()).unwrap());
    }

    #[test]
    fn splices_uboot_in_front_and_keeps_the_rest() {
        let lk = stock();
        let out = splice(&lk, &uboot()).unwrap();
        assert_eq!(out.len() % 4096, 0);
        assert!(is_marathon(&out).unwrap());
        let (old, new) = (parts(&lk).unwrap(), parts(&out).unwrap());
        assert_eq!(new.len(), old.len());
        for (o, n) in old[1..].iter().zip(&new[1..]) {
            let (mut a, mut b) = (lk[o.0..o.1].to_vec(), out[n.0..n.1].to_vec());
            a[64..68].fill(0);
            b[64..68].fill(0);
            assert_eq!(a, b, "only the end mark may move");
        }
        assert_eq!(u32_at(&out, new[3].0 + 64), 1, "aee stays the last part");
        assert_eq!(&out[8..11], b"lk\0");
        assert_eq!(
            splice(&out, &uboot()).unwrap(),
            out,
            "splicing again changes nothing"
        );
    }

    #[test]
    fn refuses_what_is_not_lk_or_not_the_q25_uboot() {
        assert!(splice(&[0; 4096], &uboot()).is_err());
        assert!(splice(&stock(), b"some other U-Boot").is_err());
        let mut cut = stock();
        cut.truncate(2000);
        assert!(parts(&cut).is_err());
    }
}
