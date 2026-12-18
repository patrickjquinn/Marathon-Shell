// SPDX-FileCopyrightText: 2018-2025 B. Kerler (mtkclient)
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only
//
// Ported from mtkclient (https://github.com/bkerler/mtkclient, commit
// a6a7147e): the handshake and command echo of Library/Port.py, the boot ROM
// and preloader commands of Library/mtk_preloader.py, and the MT6789 entry of
// config/brom_config.py.

//! The boot ROM and preloader's download protocol: the handshake, what the
//! chip says about itself, and starting a download agent.

use std::thread;
use std::time::Duration;

use crate::usb::{Mode, Pipe};
use crate::Error;

/// A chip mtkclient knows, with what this port uses of its entry.
pub struct Chip {
    pub hwcode: u16,
    pub name: &'static str,
    pub description: &'static str,
    /// The watchdog register and the value that stops it (`get_watchdog_addr`).
    pub watchdog: (u32, u32),
    /// The chip's download agents speak XML (DA v6).
    pub xml_da: bool,
}

pub const CHIPS: &[Chip] = &[Chip {
    hwcode: 0x1208,
    name: "MT6789/MT8781V",
    description: "MTK Helio G99",
    watchdog: (0x1000_7000, 0x2200_0064),
    xml_da: true,
}];

pub fn chip(hwcode: u16) -> Option<&'static Chip> {
    CHIPS.iter().find(|c| c.hwcode == hwcode)
}

/// `Preloader.Cmd`.
mod cmd {
    pub const WRITE32: u8 = 0xd4;
    pub const JUMP_DA: u8 = 0xd5;
    pub const SEND_DA: u8 = 0xd7;
    pub const GET_TARGET_CONFIG: u8 = 0xd8;
    pub const GET_ME_ID: u8 = 0xe1;
    pub const GET_SOC_ID: u8 = 0xe7;
    pub const GET_HW_SW_VER: u8 = 0xfc;
    pub const GET_HW_CODE: u8 = 0xfd;
    pub const GET_BL_VER: u8 = 0xfe;
    pub const GET_VERSION: u8 = 0xff;
}

const START: [u8; 4] = [0xa0, 0x0a, 0x50, 0x05];
const HANDSHAKE_TRIES: usize = 5;
const ECHO_WAIT: Duration = Duration::from_millis(500);
const WAIT: Duration = Duration::from_secs(10);
/// The boot ROM asks for SLA authentication before taking a download agent.
const STATUS_SLA_REQUIRED: u16 = 0x1d0d;

/// `get_target_config`: the chip's security settings.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TargetConfig(pub u32);

impl TargetConfig {
    /// Secure boot: the boot ROM only runs signed code.
    pub fn sbc(self) -> bool {
        self.0 & 0x1 != 0
    }

    /// Serial link authentication.
    pub fn sla(self) -> bool {
        self.0 & 0x2 != 0
    }

    /// Download agent authentication.
    pub fn daa(self) -> bool {
        self.0 & 0x4 != 0
    }
}

/// What `Preloader.init` learns about the phone.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Identity {
    pub hwcode: u16,
    pub hw_sub_code: u16,
    pub hwver: u16,
    pub swver: u16,
    pub target: TargetConfig,
    /// The boot ROM answers, not the preloader.
    pub is_brom: bool,
    pub blver: u8,
    pub bromver: u8,
    pub meid: Option<Vec<u8>>,
    pub socid: Option<Vec<u8>>,
}

pub struct Brom<P> {
    pub pipe: P,
}

fn be16(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

impl<P: Pipe> Brom<P> {
    /// `Port.run_handshake`: send A0 0A 50 05 a byte at a time, each echoed
    /// back inverted. Outside the boot ROM the first byte goes once on its own.
    pub fn handshake(pipe: P, mode: Mode) -> Result<Self, Error> {
        let mut brom = Self { pipe };
        if mode != Mode::Brom {
            brom.pipe.send(&START[..1])?;
        }
        for _ in 0..HANDSHAKE_TRIES {
            if brom.try_handshake() {
                return Ok(brom);
            }
            thread::sleep(Duration::from_millis(10));
            brom.pipe.discard();
        }
        Err(Error::Protocol(
            "the phone did not answer the download handshake".into(),
        ))
    }

    fn try_handshake(&mut self) -> bool {
        START.iter().all(|&b| {
            self.pipe.send(&[b]).is_ok()
                && matches!(self.pipe.recv(1, ECHO_WAIT), Ok(echo) if echo[0] == !b)
        })
    }

    /// `Port.echo`: every value comes back as sent.
    fn echo(&mut self, data: &[u8]) -> Result<bool, Error> {
        self.pipe.send(data)?;
        Ok(self.pipe.recv(data.len(), WAIT)? == data)
    }

    fn expect_echo(&mut self, data: &[u8], what: &str) -> Result<(), Error> {
        if self.echo(data)? {
            Ok(())
        } else {
            Err(Error::Protocol(format!("the phone did not echo {what}")))
        }
    }

    fn rword(&mut self) -> Result<u16, Error> {
        Ok(be16(&self.pipe.recv(2, WAIT)?))
    }

    fn rdword(&mut self) -> Result<u32, Error> {
        Ok(be32(&self.pipe.recv(4, WAIT)?))
    }

    /// `Preloader.init` without its `iot` and authentication branches: the
    /// chip, its watchdog stopped, its security settings and IDs.
    pub fn identify(&mut self) -> Result<Identity, Error> {
        if !self.echo(&[cmd::GET_HW_CODE])? && !self.echo(&[cmd::GET_HW_CODE])? {
            return Err(Error::Protocol(
                "the phone is out of step; restart it into download mode and try again".into(),
            ));
        }
        let b = self.pipe.recv(4, WAIT)?;
        let mut id = Identity {
            hwcode: be16(&b),
            hwver: be16(&b[2..]),
            ..Identity::default()
        };
        // mtkclient stops the watchdog of a chip it does not know at a default
        // address; this port only touches chips in its table.
        if let Some(chip) = chip(id.hwcode) {
            self.write32(chip.watchdog.0, &[chip.watchdog.1])?;
        }
        id.target = self.target_config()?;
        (id.blver, id.is_brom) = self.blver()?;
        id.bromver = self.bromver()?;
        let [sub, hwver, swver, _] = self.hw_sw_ver()?;
        (id.hw_sub_code, id.hwver, id.swver) = (sub, hwver, swver);
        if let Some((meid, brom)) = self.read_id(cmd::GET_ME_ID)? {
            id.is_brom = brom;
            id.meid = Some(meid);
            if chip(id.hwcode).is_some_and(|c| c.xml_da) {
                id.socid = self
                    .read_id(cmd::GET_SOC_ID)?
                    .map(|(s, _)| s)
                    .filter(|s| s.len() >= 16);
            }
        }
        Ok(id)
    }

    /// `Preloader.write` (32-bit).
    pub fn write32(&mut self, addr: u32, values: &[u32]) -> Result<(), Error> {
        let fail = |what: &str| Error::Protocol(format!("writing {addr:#x}: {what}"));
        self.expect_echo(&[cmd::WRITE32], "WRITE32")?;
        if !self.echo(&addr.to_be_bytes())? {
            return Err(fail("the address was not echoed"));
        }
        let count = u32::try_from(values.len())?;
        let ack = self.echo(&count.to_be_bytes())?;
        let status = self.rword()?;
        if status > 0xff || !ack || status > 3 {
            return Err(fail(&format!("status {status:#06x}")));
        }
        for v in values {
            if !self.echo(&v.to_be_bytes())? {
                break;
            }
        }
        match self.rword()? {
            s if s <= 0xff => Ok(()),
            s => Err(fail(&format!("status {s:#06x}"))),
        }
    }

    fn target_config(&mut self) -> Result<TargetConfig, Error> {
        if !self.echo(&[cmd::GET_TARGET_CONFIG])? {
            return Ok(TargetConfig::default());
        }
        let b = self.pipe.recv(6, WAIT)?;
        let status = be16(&b[4..]);
        if status > 0xff {
            return Err(Error::Protocol(format!(
                "GET_TARGET_CONFIG failed: status {status:#06x}"
            )));
        }
        Ok(TargetConfig(be32(&b)))
    }

    /// `get_blver`: the boot ROM echoes the command, the preloader answers
    /// with its version.
    fn blver(&mut self) -> Result<(u8, bool), Error> {
        self.pipe.send(&[cmd::GET_BL_VER])?;
        let b = self.pipe.recv(1, WAIT)?[0];
        Ok((b, b == cmd::GET_BL_VER))
    }

    fn bromver(&mut self) -> Result<u8, Error> {
        self.pipe.send(&[cmd::GET_VERSION])?;
        Ok(self.pipe.recv(1, WAIT)?[0])
    }

    /// `get_hw_sw_ver` through `Port.mtk_cmd`.
    fn hw_sw_ver(&mut self) -> Result<[u16; 4], Error> {
        self.pipe.send(&[cmd::GET_HW_SW_VER])?;
        thread::sleep(Duration::from_millis(50));
        if self.pipe.recv(1, WAIT)?[0] != cmd::GET_HW_SW_VER {
            return Err(Error::Protocol("GET_HW_SW_VER was not echoed".into()));
        }
        let b = self.pipe.recv(8, WAIT)?;
        Ok([be16(&b), be16(&b[2..]), be16(&b[4..]), be16(&b[6..])])
    }

    /// `get_meid` and `get_socid`: the ID, and whether the boot ROM gave it.
    /// As in mtkclient, a phone that refuses gives none.
    fn read_id(&mut self, command: u8) -> Result<Option<(Vec<u8>, bool)>, Error> {
        let (blver, brom) = self.blver()?;
        if !brom && blver <= 2 {
            return Ok(None);
        }
        self.pipe.send(&[command])?;
        if self.pipe.recv(1, WAIT)?[0] != command {
            return Ok(None);
        }
        let len = usize::try_from(self.rdword()?)?;
        let id = self.pipe.recv(len, WAIT)?;
        let status = self.pipe.recv(2, WAIT)?;
        Ok((status == [0, 0]).then_some((id, brom)))
    }

    /// `send_da`: upload a download agent stage to ADDR.
    pub fn send_da(&mut self, addr: u32, da: &[u8], sig_len: u32) -> Result<(), Error> {
        let data = prepare_data(da);
        let len = u32::try_from(data.len())?;
        self.expect_echo(&[cmd::SEND_DA], "SEND_DA")?;
        self.expect_echo(&addr.to_be_bytes(), "the download agent's address")?;
        self.expect_echo(&len.to_be_bytes(), "the download agent's size")?;
        self.expect_echo(
            &sig_len.to_be_bytes(),
            "the download agent's signature size",
        )?;
        match self.rword()? {
            STATUS_SLA_REQUIRED => Err(Error::Protocol(
                "the phone wants SLA authentication before a download agent; that is not supported yet".into(),
            )),
            s if s <= 0xff => self.upload_data(&data),
            s => Err(Error::Protocol(format!("SEND_DA failed: status {s:#06x}"))),
        }
    }

    /// `upload_data`: packet by packet, with a zero-length packet every 8 KiB
    /// and at the end, then the phone's checksum and status. mtkclient only
    /// warns when the checksum differs from its own, so it is not checked.
    fn upload_data(&mut self, data: &[u8]) -> Result<(), Error> {
        let mut pos = 0;
        for chunk in data.chunks(self.pipe.max_packet_size()) {
            self.pipe.send(chunk)?;
            pos += chunk.len();
            if pos.is_multiple_of(0x2000) {
                self.pipe.send(&[])?;
            }
        }
        self.pipe.send(&[])?;
        thread::sleep(Duration::from_millis(120));
        let _checksum = self.rword()?;
        let status = self.rword()?;
        if status > 0xff {
            return Err(Error::Protocol(format!(
                "uploading failed: status {status:#06x}"
            )));
        }
        Ok(())
    }

    /// `jump_da`: start the agent uploaded to ADDR.
    pub fn jump_da(&mut self, addr: u32) -> Result<(), Error> {
        self.expect_echo(&[cmd::JUMP_DA], "JUMP_DA")?;
        self.pipe.send(&addr.to_be_bytes())?;
        if self.rdword()? != addr {
            return Err(Error::Protocol(
                "JUMP_DA: the phone gave another address back".into(),
            ));
        }
        let status = self.rword()?;
        thread::sleep(Duration::from_millis(100));
        if status != 0 {
            return Err(Error::Protocol(format!(
                "JUMP_DA failed: status {status:#06x}"
            )));
        }
        Ok(())
    }
}

/// `Preloader.prepare_data` for a whole agent stage, its signature at its
/// tail: padded to whole 16-bit words. mtkclient pads when the stage's length
/// plus the signature's is odd; signatures are 0x100 bytes, so that is when
/// the stage's is.
pub fn prepare_data(da: &[u8]) -> Vec<u8> {
    let mut data = da.to_vec();
    if !data.len().is_multiple_of(2) {
        data.push(0);
    }
    data
}
