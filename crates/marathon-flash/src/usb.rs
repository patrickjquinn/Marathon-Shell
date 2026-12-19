// SPDX-FileCopyrightText: 2018-2025 B. Kerler (mtkclient)
// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only
//
// The CDC set-up follows mtkclient (https://github.com/bkerler/mtkclient,
// commit a6a7147e), Library/Connection/usblib.py: UsbClass.connect,
// set_line_coding and setcontrollinestate.

//! MediaTek phones in download mode on USB, and the byte pipe the protocol
//! runs over.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use futures_lite::StreamExt as _;
use nusb::transfer::{
    Buffer, Bulk, ControlOut, ControlType, Direction, In, Out, Recipient, TransferError,
};
use nusb::{DeviceInfo, Endpoint, Interface, MaybeFuture};

pub const MTK_VID: u16 = 0x0e8d;

/// What answers on USB: the boot ROM, the preloader, or a download agent
/// already running (mtkclient's `config/usb_ids.py`; q25-install's `DOWNLOAD_PIDS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Brom,
    Preloader,
    Agent,
}

impl Mode {
    fn from_pid(pid: u16) -> Option<Self> {
        match pid {
            0x0003 => Some(Self::Brom),
            0x2000 => Some(Self::Preloader),
            0x2001 => Some(Self::Agent),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Brom => "boot ROM",
            Self::Preloader => "preloader",
            Self::Agent => "download agent",
        }
    }
}

/// A phone in MediaTek download mode.
pub struct Phone {
    pub mode: Mode,
    pub product_id: u16,
    pub bus: String,
    pub address: u8,
    info: DeviceInfo,
}

/// Marathon's USB gadget, up once the phone has started Marathon: the
/// postmarketOS initramfs's ids, which the Q25's deviceinfo keeps
/// (marathon-phone's marathon-usb-gadget makes the same gadget).
pub const MARATHON: (u16, u16) = (0x18d1, 0xd001);

/// How far Marathon's first start is, as its gadget's serial number says
/// (marathon-phone's marathon-usb-status).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FirstStart {
    /// The gadget is up: the bootloader started Marathon.
    Started,
    /// The root is grown into the whole of userdata.
    Grown,
    /// The shell has drawn and the display shows it: on a new install,
    /// setup.
    Ready,
}

impl FirstStart {
    pub fn from_serial(serial: Option<&str>) -> Self {
        match serial {
            Some("marathon-grown") => Self::Grown,
            Some("marathon-ready") => Self::Ready,
            _ => Self::Started,
        }
    }
}

/// How far the start of the phone running Marathon on the bus is, if one
/// is there.
pub fn first_start() -> io::Result<Option<FirstStart>> {
    Ok(nusb::list_devices()
        .wait()?
        .find(|d| (d.vendor_id(), d.product_id()) == MARATHON)
        .map(|d| FirstStart::from_serial(d.serial_number())))
}

pub fn phones() -> io::Result<Vec<Phone>> {
    Ok(nusb::list_devices()
        .wait()?
        .filter(|d| d.vendor_id() == MTK_VID)
        .filter_map(|info| {
            Some(Phone {
                mode: Mode::from_pid(info.product_id())?,
                product_id: info.product_id(),
                bus: info.bus_id().to_owned(),
                address: info.device_address(),
                info,
            })
        })
        .collect())
}

/// Waits for one phone in download mode. The preloader listens for a few
/// seconds only, so the bus is looked at often.
pub fn wait_for_phone(timeout: Duration) -> io::Result<Option<Phone>> {
    let deadline = Instant::now() + timeout;
    loop {
        let mut found = phones()?;
        if found.len() > 1 {
            return Err(io::Error::other(
                "more than one phone is in download mode; connect one",
            ));
        }
        if let Some(phone) = found.pop() {
            return Ok(Some(phone));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Devices arriving on and leaving the bus, to wait on instead of polling
/// for a phone.
pub struct Watch(nusb::hotplug::HotplugWatch);

impl Watch {
    pub fn new() -> io::Result<Self> {
        Ok(Self(nusb::watch_devices()?))
    }

    /// Blocks until a device arrives or leaves.
    pub fn wait(&mut self) {
        futures_lite::future::block_on(self.0.next());
    }
}

/// Bytes to and from the phone. Reads are exact; an empty send is a
/// zero-length packet.
pub trait Pipe {
    fn send(&mut self, data: &[u8]) -> io::Result<()>;
    fn recv(&mut self, len: usize, timeout: Duration) -> io::Result<Vec<u8>>;
    /// Drops whatever the phone has sent and nobody has read.
    fn discard(&mut self);
    fn max_packet_size(&self) -> usize;
}

const CDC_DATA_CLASS: u8 = 0x0a;
const SET_LINE_CODING: u8 = 0x20;
const SET_CONTROL_LINE_STATE: u8 = 0x22;
const LARGEST_READ: usize = 1 << 20;

pub struct UsbPipe {
    _comm: Option<Interface>,
    data: Interface,
    ep_in: Endpoint<Bulk, In>,
    ep_out: Endpoint<Bulk, Out>,
    pending: VecDeque<u8>,
    trace: Option<BufWriter<File>>,
}

impl UsbPipe {
    /// Claims the phone's CDC interfaces from the kernel's `cdc_acm` and sets
    /// the line up as mtkclient does (921600 8N1, RTS).
    pub fn open(phone: &Phone, trace: Option<&Path>) -> io::Result<Self> {
        let device = phone.info.open().wait()?;
        let (data_number, ep_in, ep_out) = {
            let config = device.active_configuration()?;
            let alt = config
                .interface_alt_settings()
                .find(|i| i.class() == CDC_DATA_CLASS)
                .ok_or_else(|| io::Error::other("the phone has no CDC data interface"))?;
            let address = |dir| {
                alt.endpoints()
                    .find(|e| e.direction() == dir)
                    .map(|e| e.address())
                    .ok_or_else(|| io::Error::other("the CDC data interface lacks an endpoint"))
            };
            (
                alt.interface_number(),
                address(Direction::In)?,
                address(Direction::Out)?,
            )
        };
        // mtkclient claims interface 0 too and carries on when it cannot.
        let comm = if data_number == 0 {
            None
        } else {
            device.detach_and_claim_interface(0).wait().ok()
        };
        let data = device.detach_and_claim_interface(data_number).wait()?;
        let ep_in = data.endpoint::<Bulk, In>(ep_in)?;
        let ep_out = data.endpoint::<Bulk, Out>(ep_out)?;
        let control = comm.as_ref().unwrap_or(&data);
        // mtkclient ignores whether the phone takes these.
        let class_out = |request, value, data: &[u8]| {
            control
                .control_out(
                    ControlOut {
                        control_type: ControlType::Class,
                        recipient: Recipient::Interface,
                        request,
                        value,
                        index: 0,
                        data,
                    },
                    Duration::from_secs(1),
                )
                .wait()
                .is_ok()
        };
        let baud = 921_600u32.to_le_bytes();
        let _ = class_out(
            SET_LINE_CODING,
            0,
            &[baud[0], baud[1], baud[2], baud[3], 0, 0, 8],
        );
        let _ = class_out(SET_CONTROL_LINE_STATE, 2, &[]);
        let trace = trace.map(File::create).transpose()?.map(BufWriter::new);
        Ok(Self {
            _comm: comm,
            data,
            ep_in,
            ep_out,
            pending: VecDeque::new(),
            trace,
        })
    }

    fn log(&mut self, dir: char, bytes: &[u8]) {
        if let Some(t) = &mut self.trace {
            if writeln!(t, "{dir} {}", hex(bytes)).is_err() {
                self.trace = None;
            }
        }
    }

    pub fn interface_number(&self) -> u8 {
        self.data.interface_number()
    }
}

impl Pipe for UsbPipe {
    fn send(&mut self, data: &[u8]) -> io::Result<()> {
        self.log('>', data);
        let done = self
            .ep_out
            .transfer_blocking(Buffer::from(data), Duration::from_secs(10));
        done.status?;
        Ok(())
    }

    fn recv(&mut self, len: usize, timeout: Duration) -> io::Result<Vec<u8>> {
        let deadline = Instant::now() + timeout;
        let mps = self.ep_in.max_packet_size();
        while self.pending.len() < len {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let want = ((len - self.pending.len()).div_ceil(mps) * mps).min(LARGEST_READ);
            let done = self.ep_in.transfer_blocking(Buffer::new(want), left);
            self.pending.extend(&done.buffer[..done.actual_len]);
            match done.status {
                Ok(()) | Err(TransferError::Cancelled) => {}
                Err(e) => return Err(e.into()),
            }
        }
        let got: Vec<u8> = self.pending.drain(..len).collect();
        self.log('<', &got);
        Ok(got)
    }

    fn discard(&mut self) {
        let mps = self.ep_in.max_packet_size();
        let done = self
            .ep_in
            .transfer_blocking(Buffer::new(mps), Duration::from_millis(50));
        self.pending.extend(&done.buffer[..done.actual_len]);
        let dropped: Vec<u8> = self.pending.drain(..).collect();
        if !dropped.is_empty() {
            self.log('<', &dropped);
        }
    }

    fn max_packet_size(&self) -> usize {
        self.ep_out.max_packet_size()
    }
}

/// Lowercase hex, as the traces and their test fixtures hold bytes.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|b| [DIGITS[usize::from(b >> 4)], DIGITS[usize::from(b & 15)]])
        .map(char::from)
        .collect()
}

impl Drop for UsbPipe {
    fn drop(&mut self) {
        if let Some(t) = &mut self.trace {
            t.flush().ok();
        }
    }
}
