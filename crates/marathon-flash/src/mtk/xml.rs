// SPDX-FileCopyrightText: 2018-2025 B. Kerler (mtkclient)
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only
//
// Ported from mtkclient (https://github.com/bkerler/mtkclient, commit
// a6a7147e): Library/DA/xmlflash/xml_cmd.py (the commands),
// Library/DA/xmlflash/xml_lib.py (DAXML: framing, the command exchange,
// starting the agent with --stock, hardware info, reading flash, rebooting)
// and Library/DA/storage.py (naming the storage areas).

//! The XML download agent (DA v6): starting it on the phone, and what it does
//! once running.

use std::io::Write;
use std::time::Duration;

use crate::mtk::brom::{chip, Brom, Identity};
use crate::mtk::loader::Loader;
use crate::usb::Pipe;
use crate::Error;

pub const MAGIC: u32 = 0xfeee_eeef;
const DT_PROTOCOL_FLOW: u32 = 1;
const DT_MESSAGE: u32 = 2;
const WAIT: Duration = Duration::from_secs(60);
/// How long a write's end may take before the agent is taken to want
/// mtkclient's extra OK.
const TAIL_WAIT: Duration = Duration::from_secs(30);

/// The 12-byte header before every message: magic, data type, length.
pub fn header(len: u32) -> [u8; 12] {
    let mut h = [0; 12];
    h[..4].copy_from_slice(&MAGIC.to_le_bytes());
    h[4..8].copy_from_slice(&DT_PROTOCOL_FLOW.to_le_bytes());
    h[8..].copy_from_slice(&len.to_le_bytes());
    h
}

/// `XMLCmd.create_cmd`.
pub fn create_cmd(command: &str, content: &[(&str, &[String])], version: &str) -> String {
    let mut cmd = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><da><version>{version}</version><command>CMD:{command}</command>"
    );
    for (item, sub) in content {
        cmd.extend(["<", item, ">", &sub.concat(), "</", item, ">"]);
    }
    cmd + "</da>"
}

fn arg(command: &str, args: &[String]) -> String {
    create_cmd(command, &[("arg", args)], "1.0")
}

fn mem(offset: u64, len: u64) -> String {
    format!("MEM://{offset:#x}:{len:#x}")
}

/// The commands, with mtkclient's host buffer addresses (the agent only
/// echoes them back).
pub mod cmd {
    use super::{arg, create_cmd, mem};

    pub fn notify_init_hw() -> String {
        create_cmd("NOTIFY-INIT-HW", &[], "1.0")
    }

    pub fn boot_to(addr: u32, len: usize) -> String {
        arg(
            "BOOT-TO",
            &[
                format!("<at_address>{addr:#x}</at_address>"),
                format!("<jmp_address>{addr:#x}</jmp_address>"),
                format!(
                    "<source_file>{}</source_file>",
                    mem(0x7fe8_3c09_a04c, len as u64)
                ),
            ],
        )
    }

    pub fn set_runtime_parameter() -> String {
        create_cmd(
            "SET-RUNTIME-PARAMETER",
            &[
                (
                    "arg",
                    &[
                        "<checksum_level>NONE</checksum_level>".into(),
                        "<battery_exist>AUTO-DETECT</battery_exist>".into(),
                        "<da_log_level>INFO</da_log_level>".into(),
                        "<log_channel>UART</log_channel>".into(),
                        "<system_os>LINUX</system_os>".into(),
                    ],
                ),
                ("adv", &["<initialize_dram>YES</initialize_dram>".into()]),
            ],
            "1.1",
        )
    }

    pub fn host_supported_commands() -> String {
        arg(
            "HOST-SUPPORTED-COMMANDS",
            &["<host_capability>CMD:DOWNLOAD-FILE^1@CMD:FILE-SYS-OPERATION^1@CMD:PROGRESS-REPORT^1@CMD:UPLOAD-FILE^1@</host_capability>".into()],
        )
    }

    pub fn set_host_info(info: &str) -> String {
        arg("SET-HOST-INFO", &[format!("<info>{info}</info>")])
    }

    pub fn can_higher_usb_speed() -> String {
        arg(
            "CAN-HIGHER-USB-SPEED",
            &[format!(
                "<target_file>{}</target_file>",
                mem(0x7fe8_463e_d240, 0x40)
            )],
        )
    }

    pub fn get_sys_property(key: &str) -> String {
        arg(
            "GET-SYS-PROPERTY",
            &[
                format!("<key>{key}</key>"),
                format!(
                    "<target_file>{}</target_file>",
                    mem(0x7fe8_3c13_8700, 0x20_0000)
                ),
            ],
        )
    }

    pub fn get_hw_info() -> String {
        arg(
            "GET-HW-INFO",
            &[format!(
                "<target_file>{}</target_file>",
                mem(0x7fe8_3c13_8700, 0x20_0000)
            )],
        )
    }

    pub fn emmc_control(function: &str) -> String {
        arg(
            "EMMC-CONTROL",
            &[
                format!("<function>{function}</function>"),
                format!(
                    "<target_file>{}</target_file>",
                    mem(0x7fe8_3c33_8710, 0x20_0000)
                ),
            ],
        )
    }

    pub fn read_flash(partition: &str, offset: u64, len: u64) -> String {
        arg(
            "READ-FLASH",
            &[
                format!("<partition>{partition}</partition>"),
                format!("<offset>{offset:#x}</offset>"),
                format!("<length>{len:#x}</length>"),
                "<target_file>ROM_0</target_file>".into(),
            ],
        )
    }

    pub fn write_flash(partition: &str, offset: u64, len: u64) -> String {
        arg(
            "WRITE-FLASH",
            &[
                format!("<partition>{partition}</partition>"),
                format!("<offset>{offset:#x}</offset>"),
                format!("<source_file>{}</source_file>", mem(0x800_0000, len)),
            ],
        )
    }

    pub fn reboot() -> String {
        arg("REBOOT", &["<action>IMMEDIATE</action>".into()])
    }
}

/// `get_field`: the text of the first <NAME> element, or "".
pub fn get_field<'a>(data: &'a str, name: &str) -> &'a str {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    data.find(&open)
        .and_then(|start| {
            let body = start + open.len();
            data[body..].find(&close).map(|end| &data[body..body + end])
        })
        .unwrap_or("")
}

fn hex_value(s: &str) -> Option<u64> {
    u64::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

fn hex_len(s: &str) -> Option<usize> {
    hex_value(s).and_then(|v| usize::try_from(v).ok())
}

/// What `get_command_result` makes of the agent's next message.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Start,
    /// The result; the message when the result is not OK.
    End(String),
    /// The agent wants a file: `CMD:DOWNLOAD-FILE`.
    Download {
        source: String,
        packet_length: usize,
    },
    /// The agent has a file for the host: `CMD:UPLOAD-FILE`.
    Upload,
    FileSys {
        key: String,
        path: String,
    },
    /// Data the agent sent straight away.
    Data(Vec<u8>),
    Other {
        command: String,
        result: String,
    },
}

/// What `send_command` returns: True, False (with why), or the agent's reply.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    Ok,
    Failed(String),
    Reply(Reply),
}

/// The phone's storage, from `GET-HW-INFO`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Storage {
    Ufs {
        block_size: u64,
        lu: [u64; 4],
    },
    Emmc {
        block_size: u64,
        boot1: u64,
        boot2: u64,
        user: u64,
        gp: [u64; 4],
    },
}

impl Storage {
    pub fn parse(info: &str) -> Result<Self, Error> {
        let field = |name| hex_value(get_field(info, name)).unwrap_or(0);
        match get_field(info, "storage") {
            "UFS" => Ok(Self::Ufs {
                block_size: field("block_size"),
                lu: [
                    field("lua0_size"),
                    field("lua1_size"),
                    field("lua2_size"),
                    field("lua3_size"),
                ],
            }),
            "EMMC" => Ok(Self::Emmc {
                block_size: field("block_size"),
                boot1: field("boot1_size"),
                boot2: field("boot2_size"),
                user: field("user_size"),
                gp: [
                    field("gp1_size"),
                    field("gp2_size"),
                    field("gp3_size"),
                    field("gp4_size"),
                ],
            }),
            other => Err(Error::Protocol(format!(
                "storage of type {other:?} is not supported"
            ))),
        }
    }

    /// mtkclient's `config.pagesize`: UFS is read in 4 KiB pages, the rest in 512 bytes.
    pub fn page_size(&self) -> u64 {
        match self {
            Self::Ufs { .. } => 4096,
            Self::Emmc { .. } => 512,
        }
    }

    /// `partitiontype_and_size` for the XML agent: the area and its size.
    pub fn area(&self, name: Area) -> (String, u64) {
        match (self, name) {
            (Self::Ufs { lu, .. }, Area::User) => ("UFS-LUA2".into(), lu[2]),
            (Self::Ufs { lu, .. }, Area::Boot1) => ("UFS-LUA0".into(), lu[0]),
            // The largest of the general purpose areas and the user area,
            // the first of equals.
            (Self::Emmc { user, gp, .. }, Area::User) => {
                let sizes = [gp[0], gp[1], gp[2], gp[3], *user];
                let largest = sizes.iter().copied().max().unwrap_or(0);
                match sizes.iter().position(|&s| s == largest) {
                    Some(i) if i < 4 => (format!("EMMC-GP{}", i + 1), largest),
                    _ => ("EMMC-USER".into(), largest),
                }
            }
            (Self::Emmc { boot1, .. }, Area::Boot1) => ("EMMC-BOOT1".into(), *boot1),
        }
    }
}

/// The storage areas this port reads: the user area with the GPT, and the
/// first boot area with the preloader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    User,
    Boot1,
}

pub struct Da<P> {
    pub pipe: P,
    pub storage: Storage,
    /// The agent's log messages so far.
    pub messages: Vec<String>,
    /// How this agent ends a write, once one has ended.
    pub tail: Option<Tail>,
}

/// How an agent ends a write. mtkclient sends one OK more after the data
/// (`upload(raw=True)`); an agent that does not wait for it takes it as the
/// next command and answers nothing more, so each session got one write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tail {
    /// CMD:END follows the last packet.
    Direct,
    /// CMD:END follows only mtkclient's extra OK.
    ExtraOk,
}

impl<P: Pipe> Da<P> {
    /// `DAXML.upload_da` as mtkclient runs it with `--stock`: the phone's own
    /// agent, unpatched, both stages, then hardware set-up.
    pub fn start(mut brom: Brom<P>, id: &Identity, loader: &Loader) -> Result<Self, Error> {
        let chip = chip(id.hwcode).filter(|c| c.xml_da).ok_or_else(|| {
            Error::Protocol(format!(
                "no XML download agent is known for chip {:#06x}",
                id.hwcode
            ))
        })?;
        if !loader.v6 {
            return Err(Error::Protocol(
                "the download agent file is not a v6 (XML) agent".into(),
            ));
        }
        if id.target.sla() {
            return Err(Error::Protocol(
                "the phone wants SLA authentication; that is not supported yet".into(),
            ));
        }
        let entry = loader
            .entry(chip.hwcode, id.hwver, id.swver)
            .ok_or_else(|| {
                Error::Protocol(format!(
                    "the download agent file has nothing for {}",
                    chip.name
                ))
            })?;
        let (da1, da2) = loader.stages(entry)?;
        brom.send_da(da1.addr, da1.data, da1.sig_len)?;
        brom.jump_da(da1.addr)?;
        let mut da = Self {
            pipe: brom.pipe,
            storage: Storage::Ufs {
                block_size: 0,
                lu: [0; 4],
            },
            messages: Vec::new(),
            tail: None,
        };
        let (_, reply) = da.command_result()?;
        if reply != Reply::Start {
            return Err(Error::Protocol(format!("stage 1 did not start: {reply:?}")));
        }
        // mtkclient carries on whatever these answer.
        da.send_command(&cmd::set_runtime_parameter(), false)?;
        da.setup_hw_init()?;
        da.send_command(
            &cmd::set_host_info(&jiff::Zoned::now().strftime("%Y%m%dT%H%M%S").to_string()),
            false,
        )?;
        // With --stock the second stage goes without its signature.
        let sig = da2.sig_len as usize;
        let stage2 = da2
            .data
            .get(..da2.data.len().saturating_sub(sig))
            .unwrap_or_default();
        da.boot_to(da2.addr, stage2)?;
        da.setup_hw_init()?;
        da.send_command(&cmd::can_higher_usb_speed(), false)?;
        if da.sla_enabled()? {
            return Err(Error::Protocol(
                "the download agent wants SLA authentication; that is not supported yet".into(),
            ));
        }
        da.storage = da.hw_info()?;
        da.check_lifecycle()?;
        Ok(da)
    }

    fn xsend(&mut self, data: &[u8]) -> Result<(), Error> {
        let len = u32::try_from(data.len())?;
        self.pipe.send(&header(len))?;
        self.pipe.send(data)?;
        Ok(())
    }

    /// Text goes with a NUL on the end, as mtkclient sends a `str`.
    fn xsend_text(&mut self, text: &str) -> Result<(), Error> {
        self.xsend(&[text.as_bytes(), b"\0"].concat())
    }

    fn ack(&mut self) -> Result<(), Error> {
        self.xsend_text("OK\0")
    }

    fn ack_value(&mut self, value: usize) -> Result<(), Error> {
        self.xsend_text(&format!("OK@{value:#x}\0"))
    }

    /// `xread`: the next protocol message's length, past the agent's log
    /// messages.
    fn xread(&mut self) -> Result<usize, Error> {
        self.xread_within(WAIT)?
            .ok_or_else(|| Error::Usb(std::io::ErrorKind::TimedOut.into()))
    }

    /// `xread`, or None if the agent sends nothing for WAIT.
    fn xread_within(&mut self, wait: Duration) -> Result<Option<usize>, Error> {
        loop {
            let h = match self.pipe.recv(12, wait) {
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => return Ok(None),
                h => h?,
            };
            let word = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
            if word(0) != MAGIC {
                return Err(Error::Protocol(
                    "the download agent sent a garbled reply".into(),
                ));
            }
            let len = word(8) as usize;
            match word(4) {
                DT_PROTOCOL_FLOW => return Ok(Some(len)),
                DT_MESSAGE => {}
                other => {
                    return Err(Error::Protocol(format!(
                        "the download agent sent data of unknown type {other}"
                    )))
                }
            }
            let _priority = self.pipe.recv(4, WAIT)?;
            let msg = self.pipe.recv(len.saturating_sub(4), WAIT)?;
            self.messages.push(
                String::from_utf8_lossy(&msg)
                    .trim_end_matches('\0')
                    .to_owned(),
            );
        }
    }

    fn response(&mut self) -> Result<String, Error> {
        let len = self.xread()?;
        let data = self.pipe.recv(len, WAIT)?;
        Ok(String::from_utf8_lossy(&data)
            .trim_end_matches('\0')
            .to_owned())
    }

    fn response_data(&mut self) -> Result<Vec<u8>, Error> {
        let len = self.xread()?;
        Ok(self.pipe.recv(len, WAIT)?)
    }

    /// `send_command`.
    pub fn send_command(&mut self, xml: &str, noack: bool) -> Result<Sent, Error> {
        self.xsend_text(xml)?;
        let result = self.response()?;
        if result == "OK" {
            if noack {
                return Ok(Sent::Ok);
            }
            return match self.command_result()? {
                (_, Reply::End(r)) if r != "OK" => Ok(Sent::Failed(r)),
                (_, Reply::End(_)) => {
                    self.ack()?;
                    match self.command_result()? {
                        (_, Reply::Start) => Ok(Sent::Ok),
                        (_, other) => Ok(Sent::Failed(format!("{other:?}"))),
                    }
                }
                (_, reply) => Ok(Sent::Reply(reply)),
            };
        }
        if result == "ERR!UNSUPPORTED" {
            self.command_result()?;
            self.ack()?;
            self.command_result()?;
            return Ok(Sent::Failed(result));
        }
        Ok(Sent::Failed(result))
    }

    /// `get_command_result`: the command the agent sent, and what it means.
    pub fn command_result(&mut self) -> Result<(String, Reply), Error> {
        let mut data = self.response()?;
        let mut command = get_field(&data, "command").to_owned();
        if command.is_empty() {
            if let Some((_, len)) = data.split_once("OK@") {
                let len = hex_len(len).unwrap_or(0);
                self.ack()?;
                if self.response()?.contains("OK") {
                    self.ack()?;
                    let mut out = Vec::with_capacity(len);
                    while out.len() < len {
                        out.extend(self.nonempty_data()?);
                    }
                    self.ack()?;
                    return Ok((command, Reply::Data(out)));
                }
            }
        }
        if command == "CMD:PROGRESS-REPORT" {
            self.ack()?;
            while self.response()? != "OK!EOT" {
                self.ack()?;
            }
            self.ack()?;
            data = self.response()?;
            get_field(&data, "command").clone_into(&mut command);
        }
        let field = |name| get_field(&data, name).to_owned();
        let reply = match command.as_str() {
            "CMD:START" => Reply::Start,
            "CMD:DOWNLOAD-FILE" => Reply::Download {
                source: field("source_file"),
                packet_length: hex_len(&field("packet_length")).unwrap_or(0),
            },
            "CMD:UPLOAD-FILE" => Reply::Upload,
            "CMD:FILE-SYS-OPERATION" => Reply::FileSys {
                key: field("key"),
                path: field("file_path"),
            },
            "CMD:END" => {
                let result = field("result");
                if data.contains("message") && result != "OK" {
                    Reply::End(field("message"))
                } else {
                    Reply::End(result)
                }
            }
            _ => Reply::Other {
                command: command.clone(),
                result: String::new(),
            },
        };
        if matches!(
            reply,
            Reply::Start | Reply::Download { .. } | Reply::Upload | Reply::FileSys { .. }
        ) {
            self.ack()?;
        }
        Ok((command, reply))
    }

    fn nonempty_data(&mut self) -> Result<Vec<u8>, Error> {
        let data = self.response_data()?;
        if data.is_empty() {
            return Err(Error::Protocol(
                "the download agent sent an empty data packet".into(),
            ));
        }
        Ok(data)
    }

    fn setup_hw_init(&mut self) -> Result<(), Error> {
        self.send_command(&cmd::host_supported_commands(), false)?;
        self.send_command(&cmd::notify_init_hw(), false)?;
        Ok(())
    }

    /// `upload`: DATA to the agent, which asked for it with `CMD:DOWNLOAD-FILE`.
    fn upload(&mut self, source: &str, packet_length: usize, data: &[u8]) -> Result<(), Error> {
        let len = source
            .split(':')
            .nth(2)
            .and_then(hex_len)
            .unwrap_or(data.len());
        let fail = |what: String| Err(Error::Protocol(what));
        self.ack_value(len)?;
        if self.response()? != "OK" {
            return fail("the download agent did not take the upload".into());
        }
        let mut pos = 0;
        while pos < len {
            self.ack_value(0)?;
            let resp = self.response()?;
            if !resp.contains("OK") {
                return fail(format!(
                    "the upload stopped at {pos:#x}: {}",
                    get_field(&resp, "message")
                ));
            }
            let chunk = data
                .get(pos..data.len().min(pos + packet_length.max(1)))
                .unwrap_or_default();
            self.xsend(chunk)?;
            if !self.response()?.contains("OK") {
                return fail(format!("the upload stopped at {pos:#x}"));
            }
            pos += packet_length.max(1);
        }
        let reply = self.command_result()?.1;
        self.ack()?;
        if reply != Reply::End("OK".into()) {
            self.command_result()?;
            return fail(format!("the upload failed: {reply:?}"));
        }
        match self.command_result()?.1 {
            Reply::Start => Ok(()),
            other => fail(format!("the upload did not end: {other:?}")),
        }
    }

    fn boot_to(&mut self, addr: u32, data: &[u8]) -> Result<(), Error> {
        match self.send_command(&cmd::boot_to(addr, data.len()), false)? {
            Sent::Reply(Reply::Download {
                source,
                packet_length,
            }) => self.upload(&source, packet_length, data),
            other => Err(Error::Protocol(format!(
                "stage 2 was not wanted: {other:?}"
            ))),
        }
    }

    /// `download`: a small file the agent sends after `CMD:UPLOAD-FILE`.
    fn download(&mut self) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        self.download_to(&mut out, false)?;
        Ok(out)
    }

    /// `download` (whole) and `download_raw` (STREAMED: acknowledged packet by packet) into SINK.
    fn download_to(&mut self, sink: &mut dyn Write, streamed: bool) -> Result<(), Error> {
        let resp = self.response()?;
        let Some((_, len)) = resp.split_once("OK@") else {
            return Err(Error::Protocol(format!(
                "the download agent sent no data: {resp}"
            )));
        };
        let len = hex_len(len).unwrap_or(0);
        self.ack()?;
        if !self.response()?.contains("OK") {
            return Err(Error::Protocol(
                "the download agent did not start sending".into(),
            ));
        }
        self.ack()?;
        let mut got = 0;
        while got < len {
            let chunk = self.nonempty_data()?;
            got += chunk.len();
            sink.write_all(&chunk).map_err(Error::Usb)?;
            if streamed {
                self.ack()?;
                if !self.response()?.contains("OK") {
                    return Ok(());
                }
                self.ack()?;
            }
        }
        if !streamed {
            self.ack()?;
        }
        Ok(())
    }

    /// The exchange after a `CMD:UPLOAD-FILE` reply is downloaded: END, then START.
    fn finish_upload(&mut self) -> Result<bool, Error> {
        let (_, end) = self.command_result()?;
        self.ack()?;
        Ok(end == Reply::End("OK".into()) && self.command_result()?.1 == Reply::Start)
    }

    /// A command whose answer is a file: `get_sys_property`, `get_hw_info`.
    /// None when the agent sent it but did not end the command.
    fn fetch(&mut self, xml: &str) -> Result<Option<Vec<u8>>, Error> {
        self.send_command(xml, true)?;
        match self.command_result()?.1 {
            Reply::Upload => {}
            other => {
                return Err(Error::Protocol(format!(
                    "the download agent sent nothing: {other:?}"
                )))
            }
        }
        let data = self.download()?;
        Ok(self.finish_upload()?.then_some(data))
    }

    /// `check_sla`: whether the agent wants SLA authentication. mtkclient
    /// takes an answer that does not end as "no".
    fn sla_enabled(&mut self) -> Result<bool, Error> {
        let Some(data) = self.fetch(&cmd::get_sys_property("DA.SLA"))? else {
            return Ok(false);
        };
        let data = String::from_utf8_lossy(&data);
        let Some(at) = data.find("item key=") else {
            return Err(Error::Protocol(
                "the download agent did not say whether it wants SLA".into(),
            ));
        };
        let tail = &data[at + 8..];
        let value = tail
            .find('>')
            .and_then(|s| tail[s + 1..].split('<').next())
            .unwrap_or("");
        Ok(value != "DISABLED")
    }

    fn hw_info(&mut self) -> Result<Storage, Error> {
        let data = self.fetch(&cmd::get_hw_info())?.ok_or_else(|| {
            Error::Protocol("the download agent did not describe the phone's storage".into())
        })?;
        Storage::parse(&String::from_utf8_lossy(&data))
    }

    /// `check_lifecycle`; mtkclient does not act on the answer.
    fn check_lifecycle(&mut self) -> Result<(), Error> {
        self.send_command(&cmd::emmc_control("LIFE-CYCLE-STATUS"), true)?;
        match self.command_result()? {
            (_, Reply::Upload) => {
                self.download()?;
                self.finish_upload()?;
            }
            (c, _) if c == "CMD:END" => {
                self.ack()?;
                self.command_result()?;
            }
            _ => {}
        }
        Ok(())
    }

    /// `readflash`: LEN bytes of AREA from OFFSET into SINK.
    pub fn read_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        sink: &mut dyn Write,
    ) -> Result<(), Error> {
        let (name, _) = self.storage.area(area);
        if self.send_command(&cmd::read_flash(&name, offset, len), true)? != Sent::Ok {
            return Err(Error::Protocol(
                "the download agent does not read flash".into(),
            ));
        }
        match self.command_result()?.1 {
            Reply::Upload => {}
            other => {
                return Err(Error::Protocol(format!(
                    "reading {name} at {offset:#x} failed: {other:?}"
                )))
            }
        }
        self.download_to(sink, true)?;
        match self.command_result()?.1 {
            Reply::Start => Ok(()),
            other => Err(Error::Protocol(format!(
                "reading {name} at {offset:#x} did not end: {other:?}"
            ))),
        }
    }

    pub fn read(&mut self, area: Area, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        self.read_flash(area, offset, len, &mut out)?;
        Ok(out)
    }

    /// LEN bytes from SRC to AREA at OFFSET, streamed: `writeflash`, ended
    /// the way the agent wants (`Tail`). PROGRESS gets the bytes sent so far.
    pub fn write_flash(
        &mut self,
        area: Area,
        offset: u64,
        len: u64,
        src: &mut dyn std::io::Read,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), Error> {
        let (name, _) = self.storage.area(area);
        let fail = |what: String| Err(Error::Protocol(what));
        if len == 0 || !len.is_multiple_of(512) {
            return fail(format!("a write of {len:#x} bytes is not whole sectors"));
        }
        if self.send_command(&cmd::write_flash(&name, offset, len), true)? != Sent::Ok {
            return fail("the phone refused the write".into());
        }
        match self.command_result()?.1 {
            Reply::FileSys { key, .. } if key == "FILE-SIZE" => {}
            other => {
                return fail(format!(
                    "the phone did not ask for the write's size: {other:?}"
                ))
            }
        }
        let size = usize::try_from(len)?;
        self.ack_value(size)?;
        let packet = match self.command_result()?.1 {
            Reply::Download { packet_length, .. } if packet_length > 0 => packet_length,
            other => return fail(format!("the phone did not take the data: {other:?}")),
        };
        self.ack_value(size)?;
        if self.response()? != "OK" {
            return fail("the phone did not take the data".into());
        }
        let mut buf = vec![0; packet];
        let mut sent = 0u64;
        while sent < len {
            let n = usize::try_from((len - sent).min(packet as u64))?;
            src.read_exact(&mut buf[..n]).map_err(|e| match e.kind() {
                std::io::ErrorKind::UnexpectedEof => {
                    Error::Protocol(format!("the data ended at {sent:#x} of {len:#x}"))
                }
                _ => Error::Usb(e),
            })?;
            self.ack_value(0)?;
            if !self.response()?.contains("OK") {
                return fail(format!(
                    "the phone stopped taking data at {:#x}",
                    offset + sent
                ));
            }
            self.xsend(&buf[..n])?;
            if !self.response()?.contains("OK") {
                return fail(format!(
                    "the phone did not confirm the data at {:#x}",
                    offset + sent
                ));
            }
            sent += n as u64;
            progress(sent);
        }
        let end = match self.tail {
            Some(Tail::ExtraOk) => {
                self.ack()?;
                self.response()?
            }
            tail => {
                let wait = if tail.is_some() { WAIT } else { TAIL_WAIT };
                match self.xread_within(wait)? {
                    Some(n) => {
                        self.tail = Some(Tail::Direct);
                        let data = self.pipe.recv(n, WAIT)?;
                        String::from_utf8_lossy(&data)
                            .trim_end_matches('\0')
                            .to_owned()
                    }
                    None if tail.is_none() => {
                        self.tail = Some(Tail::ExtraOk);
                        self.ack()?;
                        self.response()?
                    }
                    None => return fail("the phone did not finish the write".into()),
                }
            }
        };
        if get_field(&end, "command") != "CMD:END" {
            return fail("the phone did not finish the write".into());
        }
        self.ack()?;
        let result = get_field(&end, "result");
        let back = self.command_result()?.1;
        if result != "OK" {
            let message = get_field(&end, "message");
            return fail(format!(
                "the phone could not write at {offset:#x}: {}",
                if message.is_empty() { result } else { message }
            ));
        }
        if back != Reply::Start {
            return fail("the phone did not come back after the write".into());
        }
        Ok(())
    }

    /// `shutdown` with the normal boot mode: the phone restarts.
    pub fn reboot(&mut self) -> Result<(), Error> {
        match self.send_command(&cmd::reboot(), false)? {
            Sent::Ok => Ok(()),
            other => Err(Error::Protocol(format!(
                "the phone did not restart: {other:?}"
            ))),
        }
    }

    /// WORK, then the restart, however WORK ends: a phone is never left in
    /// download mode. WORK's error comes first.
    pub fn restart_after<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let result = work(self);
        match (result, self.reboot()) {
            (Ok(v), Ok(())) => Ok(v),
            (Ok(_), Err(e)) | (Err(e), Ok(())) => Err(e),
            (Err(e), Err(r)) => Err(Error::Protocol(format!("{e}; {r}"))),
        }
    }
}
