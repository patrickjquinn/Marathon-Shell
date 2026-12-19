// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The system image: an Android sparse image, zstd-compressed or not, or a
//! plain disk image. Read as the disk it describes, with the blocks a sparse
//! image leaves out as zeros.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::sync::{Arc, Mutex};

use ruzstd::decoding::{FrameDecoder, StreamingDecoder};
use sha2::{Digest, Sha256};

use crate::usb::hex;
use crate::Error;

pub const BLOCK: u64 = 4096;
const SPARSE_MAGIC: u32 = 0xed26_ff3a;
const RAW: u16 = 0xcac1;
const FILL: u16 = 0xcac2;
const DONT_CARE: u16 = 0xcac3;
const CRC32: u16 = 0xcac4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    pub start: u64,
    pub len: u64,
}

impl Extent {
    pub fn end(&self) -> u64 {
        self.start + self.len
    }
}

/// What the image holds: the disk's size, where its data is, and the SHA-256
/// of the image file as decompressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub size: u64,
    pub extents: Vec<Extent>,
    pub sha256: String,
}

impl Plan {
    /// One write from the first data to the end of the last.
    pub fn span(&self) -> Extent {
        let start = self.extents.first().map_or(0, |e| e.start);
        let end = self.extents.last().map_or(0, Extent::end);
        Extent {
            start,
            len: end - start,
        }
    }
}

fn damaged(what: &str) -> Error {
    Error::Protocol(format!("the image is damaged: {what}"))
}

/// Concatenated zstd frames.
struct Zstd {
    frame: Option<StreamingDecoder<BufReader<File>, FrameDecoder>>,
}

impl Read for Zstd {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let Some(frame) = &mut self.frame else {
                return Ok(0);
            };
            let n = frame.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            let Some(mut source) = self.frame.take().map(StreamingDecoder::into_inner) else {
                return Ok(0);
            };
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.frame = Some(StreamingDecoder::new(source).map_err(io::Error::other)?);
        }
    }
}

fn is_zstd(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "zst")
}

/// The image file's bytes, decompressed.
fn open(path: &Path) -> Result<Box<dyn Read + Send>, Error> {
    let at = |source| Error::File {
        path: path.into(),
        source,
    };
    let file = BufReader::with_capacity(1 << 20, File::open(path).map_err(at)?);
    if !is_zstd(path) {
        return Ok(Box::new(file));
    }
    let frame = StreamingDecoder::new(file)
        .map_err(|e| Error::Protocol(format!("{}: not zstd: {e}", path.display())))?;
    Ok(Box::new(Zstd { frame: Some(frame) }))
}

fn read_exact(r: &mut dyn Read, buf: &mut [u8]) -> Result<(), Error> {
    r.read_exact(buf).map_err(|e| match e.kind() {
        io::ErrorKind::UnexpectedEof => damaged("it ends early"),
        _ => Error::Usb(e),
    })
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Raw,
    Fill([u8; 4]),
    Zero,
}

/// The image as a series of disk regions.
struct Chunks {
    src: Box<dyn Read + Send>,
    size: u64,
    pos: u64,
    /// Sparse: block size, chunk header size and chunks left.
    sparse: Option<(u64, usize, u32)>,
}

impl Chunks {
    /// SRC is the decompressed image at PATH.
    fn new(mut src: Box<dyn Read + Send>, path: &Path) -> Result<Self, Error> {
        let mut head = [0u8; 28];
        let mut got = 0;
        while got < head.len() {
            match src.read(&mut head[got..])? {
                0 => break,
                n => got += n,
            }
        }
        if got == 28 && le32(&head, 0) == SPARSE_MAGIC {
            let (major, fhs, chs) = (le16(&head, 4), le16(&head, 8), le16(&head, 10));
            let blk = u64::from(le32(&head, 12));
            if major != 1 || fhs < 28 || chs < 12 || blk == 0 || blk % BLOCK != 0 {
                return Err(damaged("a sparse image this cannot read"));
            }
            read_exact(&mut src, &mut vec![0; usize::from(fhs) - 28])?;
            return Ok(Self {
                src,
                size: u64::from(le32(&head, 16)) * blk,
                pos: 0,
                sparse: Some((blk, usize::from(chs), le32(&head, 20))),
            });
        }
        if is_zstd(path) {
            return Err(Error::Protocol(
                "a compressed image must be an Android sparse image".into(),
            ));
        }
        let len = std::fs::metadata(path)?.len();
        let size = len.div_ceil(BLOCK) * BLOCK;
        let src = io::Cursor::new(head[..got].to_vec())
            .chain(src)
            .chain(io::repeat(0).take(size - len));
        Ok(Self {
            src: Box::new(src),
            size,
            pos: 0,
            sparse: None,
        })
    }

    /// The next region: where it starts, its length and what fills it.
    fn next(&mut self) -> Result<Option<(u64, u64, Kind)>, Error> {
        let Some((blk, chs, left)) = &mut self.sparse else {
            if self.pos >= self.size {
                return Ok(None);
            }
            self.pos = self.size;
            return Ok(Some((0, self.size, Kind::Raw)));
        };
        loop {
            if *left == 0 {
                if self.pos != self.size {
                    return Err(damaged("its chunks do not add up to its size"));
                }
                return Ok(None);
            }
            *left -= 1;
            let mut h = vec![0u8; *chs];
            read_exact(&mut self.src, &mut h)?;
            let (kind, blocks, total) = (le16(&h, 0), le32(&h, 4), le32(&h, 8));
            let len = u64::from(blocks) * *blk;
            let body = u64::from(total)
                .checked_sub(*chs as u64)
                .ok_or_else(|| damaged("a chunk shorter than its header"))?;
            let start = self.pos;
            self.pos += len;
            if self.pos > self.size {
                return Err(damaged("a chunk past its end"));
            }
            let kind = match kind {
                RAW if body == len => Kind::Raw,
                FILL if body == 4 => {
                    let mut f = [0; 4];
                    read_exact(&mut self.src, &mut f)?;
                    Kind::Fill(f)
                }
                DONT_CARE if body == 0 => Kind::Zero,
                CRC32 => {
                    read_exact(&mut self.src, &mut vec![0; usize::try_from(body)?])?;
                    continue;
                }
                _ => return Err(damaged("a bad sparse chunk")),
            };
            return Ok(Some((start, len, kind)));
        }
    }
}

struct Hashing<R> {
    inner: R,
    hash: Arc<Mutex<Sha256>>,
}

impl<R: Read> Read for Hashing<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hash
            .lock()
            .map_err(|e| io::Error::other(e.to_string()))?
            .update(&buf[..n]);
        Ok(n)
    }
}

/// Reads all of the image at PATH once: its layout, and its SHA-256, which
/// must be EXPECT when given.
pub fn scan(path: &Path, expect: Option<&str>) -> Result<Plan, Error> {
    let hash = Arc::new(Mutex::new(Sha256::new()));
    let src = Hashing {
        inner: open(path)?,
        hash: Arc::clone(&hash),
    };
    let mut c = Chunks::new(Box::new(src), path)?;
    let mut extents: Vec<Extent> = Vec::new();
    while let Some((start, len, kind)) = c.next()? {
        match kind {
            Kind::Zero => continue,
            Kind::Raw => {
                if io::copy(&mut (&mut c.src).take(len), &mut io::sink())? != len {
                    return Err(damaged("it ends early"));
                }
            }
            Kind::Fill(_) => {}
        }
        match extents.last_mut() {
            Some(e) if e.end() == start => e.len += len,
            _ => extents.push(Extent { start, len }),
        }
    }
    if c.src.read(&mut [0u8; 1])? != 0 {
        return Err(damaged("it has data after its end"));
    }
    if extents.is_empty() {
        return Err(damaged("it is empty"));
    }
    let size = c.size;
    drop(c);
    let sha256 = Arc::into_inner(hash)
        .and_then(|m| m.into_inner().ok())
        .map(|h| hex(&h.finalize()))
        .ok_or_else(|| Error::Protocol("the image's hash is still in use".into()))?;
    if expect.is_some_and(|e| e != sha256) {
        return Err(damaged("it does not match its checksum once decompressed"));
    }
    Ok(Plan {
        size,
        extents,
        sha256,
    })
}

/// The disk the image describes, from SPAN's start to its end.
pub struct Disk {
    chunks: Chunks,
    region: Option<(u64, u64, Kind)>,
    pos: u64,
    end: u64,
}

impl Disk {
    pub fn open(path: &Path, span: Extent) -> Result<Self, Error> {
        let mut d = Self {
            chunks: Chunks::new(open(path)?, path)?,
            region: None,
            pos: 0,
            end: span.start,
        };
        io::copy(&mut d, &mut io::sink())?;
        d.end = span.end();
        Ok(d)
    }
}

impl Read for Disk {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.end || buf.is_empty() {
            return Ok(0);
        }
        let (start, len, kind) = match self.region {
            Some(r) if self.pos < r.0 + r.1 => r,
            _ => match self.chunks.next().map_err(io::Error::other)? {
                Some(r) => {
                    self.region = Some(r);
                    r
                }
                // Past the last region: zeros to the span's end.
                None => (self.pos, self.end - self.pos, Kind::Zero),
            },
        };
        let left = (start + len).min(self.end) - self.pos;
        let n = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
        let n = match kind {
            Kind::Raw => {
                let n = self.chunks.src.read(&mut buf[..n])?;
                if n == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                n
            }
            Kind::Fill(f) => {
                for (i, b) in buf[..n].iter_mut().enumerate() {
                    #[allow(clippy::cast_possible_truncation, reason = "mod 4")]
                    let at = ((self.pos - start + i as u64) % 4) as usize;
                    *b = f[at];
                }
                n
            }
            Kind::Zero => {
                buf[..n].fill(0);
                n
            }
        };
        self.pos += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    /// A sparse image: raw at blocks 0-1, don't-care 2-5, fill 6, a CRC
    /// chunk, raw 7, don't-care 8-9: a 10-block disk.
    pub fn sparse() -> (Vec<u8>, Vec<u8>) {
        let b = 4096;
        let raw1: Vec<u8> = (0..2 * b).map(|i| u8::try_from(i % 253).unwrap()).collect();
        let raw2 = vec![0x77; b];
        let mut img = Vec::new();
        let mut head = vec![0u8; 28];
        head[..4].copy_from_slice(&SPARSE_MAGIC.to_le_bytes());
        head[4..6].copy_from_slice(&1u16.to_le_bytes());
        head[8..10].copy_from_slice(&28u16.to_le_bytes());
        head[10..12].copy_from_slice(&12u16.to_le_bytes());
        head[12..16].copy_from_slice(&4096u32.to_le_bytes());
        head[16..20].copy_from_slice(&10u32.to_le_bytes());
        head[20..24].copy_from_slice(&6u32.to_le_bytes());
        img.extend(head);
        let mut chunk = |kind: u16, blocks: u32, body: &[u8]| {
            img.extend(kind.to_le_bytes());
            img.extend([0, 0]);
            img.extend(blocks.to_le_bytes());
            img.extend((12 + u32::try_from(body.len()).unwrap()).to_le_bytes());
            img.extend(body);
        };
        chunk(RAW, 2, &raw1);
        chunk(DONT_CARE, 4, &[]);
        chunk(FILL, 1, &[1, 2, 3, 4]);
        chunk(CRC32, 0, &[9, 9, 9, 9]);
        chunk(RAW, 1, &raw2);
        chunk(DONT_CARE, 2, &[]);
        let mut disk = raw1;
        disk.extend(vec![0; 4 * b]);
        disk.extend([1, 2, 3, 4].repeat(b / 4));
        disk.extend(raw2);
        disk.extend(vec![0; 2 * b]);
        (img, disk)
    }

    fn sha(b: &[u8]) -> String {
        hex(&Sha256::digest(b))
    }

    fn write(dir: &Path, name: &str, data: &[u8]) -> std::path::PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, data).unwrap();
        p
    }

    pub fn zst(data: &[u8]) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)
    }

    #[test]
    fn scans_a_sparse_image_plain_and_compressed() {
        let dir = tempfile::tempdir().unwrap();
        let (img, disk) = sparse();
        let compressed = [zst(&img[..100]), zst(&img[100..])].concat();
        for p in [
            write(dir.path(), "a.userdata.img", &img),
            write(dir.path(), "a.userdata.img.zst", &compressed),
        ] {
            let plan = scan(&p, Some(&sha(&img))).unwrap();
            assert_eq!(plan.size, 10 * BLOCK);
            assert_eq!(
                plan.extents,
                [
                    Extent {
                        start: 0,
                        len: 2 * BLOCK
                    },
                    Extent {
                        start: 6 * BLOCK,
                        len: 2 * BLOCK
                    }
                ]
            );
            assert_eq!(plan.sha256, sha(&img));
            let span = plan.span();
            assert_eq!(
                span,
                Extent {
                    start: 0,
                    len: 8 * BLOCK
                }
            );
            let mut out = Vec::new();
            Disk::open(&p, span).unwrap().read_to_end(&mut out).unwrap();
            assert_eq!(out, disk[..8 * 4096]);
            let mut mid = Vec::new();
            Disk::open(
                &p,
                Extent {
                    start: 5 * BLOCK,
                    len: 5 * BLOCK,
                },
            )
            .unwrap()
            .read_to_end(&mut mid)
            .unwrap();
            assert_eq!(mid, disk[5 * 4096..]);
        }
    }

    #[test]
    fn a_plain_image_is_all_data_padded_to_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let data = vec![0xab; 5000];
        let p = write(dir.path(), "x.img", &data);
        let plan = scan(&p, None).unwrap();
        assert_eq!(
            plan.extents,
            [Extent {
                start: 0,
                len: 2 * BLOCK
            }]
        );
        let mut out = Vec::new();
        Disk::open(&p, plan.span())
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(&out[..5000], &data[..]);
        assert!(out[5000..].iter().all(|&b| b == 0));
    }

    #[test]
    fn refuses_a_damaged_image() {
        let dir = tempfile::tempdir().unwrap();
        let (img, _) = sparse();
        let p = write(dir.path(), "a.img", &img);
        assert!(scan(&p, Some(&"0".repeat(64)))
            .unwrap_err()
            .to_string()
            .contains("checksum"));
        let p = write(dir.path(), "b.img", &img[..img.len() - 100]);
        assert!(scan(&p, None).is_err(), "cut short");
        let p = write(dir.path(), "c.img", &[img.clone(), vec![0]].concat());
        assert!(scan(&p, None)
            .unwrap_err()
            .to_string()
            .contains("after its end"));
        let mut bad = img;
        bad[28] = 0x55;
        let p = write(dir.path(), "d.img", &bad);
        assert!(scan(&p, None).is_err(), "an unknown chunk");
        let p = write(dir.path(), "e.img.zst", &zst(&[0x11; 4096]));
        assert!(scan(&p, None).is_err(), "compressed but not sparse");
    }
}
