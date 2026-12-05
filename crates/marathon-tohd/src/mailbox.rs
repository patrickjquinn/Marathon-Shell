//! The devkit template firmware's mailbox at 0x58 (toh-devkit
//! `software/README.md`, "The protocol"). The first byte of each write is
//! an opcode:
//!
//! * `40 <id> <command> <body>` submits a command;
//! * `10`, then a 10-byte read: `TOHS`, version, state (0 idle, 1 busy,
//!   2 ready, 3 error), error, event, reply length (LE16, counting the
//!   reply's id byte);
//! * `11 <len LE16>`, then a read of exactly `len` bytes: the status
//!   header and the reply, `<id> <payload>`;
//! * `02` clears the event, and with it INT.

use std::fmt;
use std::io;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::bus::Bus;

pub const ADDRESS: u8 = 0x58;
const STATUS: usize = 10;
const READY: u8 = 2;
const ERROR: u8 = 3;
const POLL: Duration = Duration::from_millis(2);
const TIMEOUT: Duration = Duration::from_secs(2);

pub mod command {
    pub const INFO: u8 = 0x01;
    pub const READ: u8 = 0x02;
    pub const LED: u8 = 0x03;
    pub const ECHO: u8 = 0x04;
    pub const INT: u8 = 0x06;
}

#[derive(Debug)]
pub enum Error {
    Bus(io::Error),
    NotMailbox(Vec<u8>),
    Rejected(u8),
    Timeout,
    WrongReply { expected: u8, got: u8 },
    Short(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bus(e) => write!(f, "I2C: {e}"),
            Self::NotMailbox(h) => write!(f, "no mailbox at 0x58 (status {h:02x?})"),
            Self::Rejected(code) => write!(f, "the cover rejected the command: error {code}"),
            Self::Timeout => write!(f, "the cover did not answer within {TIMEOUT:?}"),
            Self::WrongReply { expected, got } => write!(f, "reply to {got}, expected {expected}"),
            Self::Short(what) => write!(f, "{what} reply too short"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Bus(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub state: u8,
    pub error: u8,
    /// The pending event, 0 for none.
    pub event: u8,
    pub reply_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub protocol: u8,
    pub firmware: String,
    pub version: (u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inputs {
    pub button: bool,
    pub phone_5v: bool,
    pub uptime_ms: u32,
}

pub struct Mailbox<B: Bus> {
    bus: B,
    next_id: u8,
}

fn header(bytes: &[u8]) -> Result<Status, Error> {
    match bytes {
        [b'T', b'O', b'H', b'S', _, state, error, event, lo, hi, ..] => Ok(Status {
            state: *state,
            error: *error,
            event: *event,
            reply_len: usize::from(u16::from_le_bytes([*lo, *hi])),
        }),
        _ => Err(Error::NotMailbox(
            bytes.iter().take(STATUS).copied().collect(),
        )),
    }
}

impl<B: Bus> Mailbox<B> {
    pub fn new(bus: B) -> Self {
        Self { bus, next_id: 1 }
    }

    pub fn status(&mut self) -> Result<Status, Error> {
        self.bus.write(ADDRESS, &[0x10])?;
        header(&self.bus.read(ADDRESS, STATUS)?)
    }

    pub fn ack(&mut self) -> Result<(), Error> {
        Ok(self.bus.write(ADDRESS, &[0x02])?)
    }

    /// Runs one command and returns its reply's payload.
    pub fn command(&mut self, command: u8, body: &[u8]) -> Result<Vec<u8>, Error> {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or(1);
        self.bus
            .write(ADDRESS, &[&[0x40, id, command], body].concat())?;
        let started = Instant::now();
        let status = loop {
            let status = self.status()?;
            match status.state {
                READY | ERROR => break status,
                _ if started.elapsed() > TIMEOUT => return Err(Error::Timeout),
                _ => sleep(POLL),
            }
        };
        if status.state == ERROR {
            return Err(Error::Rejected(status.error));
        }
        let total = STATUS + status.reply_len;
        let [lo, hi] = u16::try_from(total).unwrap_or(u16::MAX).to_le_bytes();
        self.bus.write(ADDRESS, &[0x11, lo, hi])?;
        let block = self.bus.read(ADDRESS, total)?;
        header(&block)?;
        match block.get(STATUS..) {
            Some([got, payload @ ..]) if *got == id => Ok(payload.to_vec()),
            Some([got, ..]) => Err(Error::WrongReply {
                expected: id,
                got: *got,
            }),
            _ => Err(Error::Short("command")),
        }
    }

    pub fn info(&mut self) -> Result<Info, Error> {
        match self.command(command::INFO, &[])?.as_slice() {
            [protocol, major, minor, name @ ..] => Ok(Info {
                protocol: *protocol,
                firmware: String::from_utf8_lossy(name).into_owned(),
                version: (*major, *minor),
            }),
            _ => Err(Error::Short("INFO")),
        }
    }

    pub fn inputs(&mut self) -> Result<Inputs, Error> {
        match self.command(command::READ, &[])?.as_slice() {
            [button, phone_5v, a, b, c, d, ..] => Ok(Inputs {
                button: *button != 0,
                phone_5v: *phone_5v != 0,
                uptime_ms: u32::from_le_bytes([*a, *b, *c, *d]),
            }),
            _ => Err(Error::Short("READ")),
        }
    }

    /// The LED's state, after switching it if `on` is given.
    pub fn led(&mut self, on: Option<bool>) -> Result<bool, Error> {
        let body: Vec<u8> = on.map(u8::from).into_iter().collect();
        Ok(self
            .command(command::LED, &body)?
            .first()
            .is_some_and(|&b| b != 0))
    }

    pub fn echo(&mut self, data: &[u8]) -> Result<Vec<u8>, Error> {
        self.command(command::ECHO, data)
    }

    /// Gives (or takes back) the cover's permission to raise INT.
    pub fn allow_int(&mut self, on: bool) -> Result<bool, Error> {
        Ok(self
            .command(command::INT, &[u8::from(on)])?
            .first()
            .is_some_and(|&b| b != 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// The firmware's side of the mailbox, as the devkit documents it.
    #[derive(Default)]
    struct Cover {
        writes: Vec<Vec<u8>>,
        selected: u8,
        busy_polls: usize,
        state: u8,
        error: u8,
        event: u8,
        reply: Vec<u8>,
        reads: VecDeque<usize>,
    }

    impl Cover {
        fn header(&self) -> Vec<u8> {
            let len = u16::try_from(self.reply.len())
                .unwrap_or_default()
                .to_le_bytes();
            [
                b"TOHS".as_slice(),
                &[1, self.state, self.error, self.event],
                &len,
            ]
            .concat()
        }
    }

    impl Bus for Cover {
        fn write(&mut self, address: u8, bytes: &[u8]) -> io::Result<()> {
            assert_eq!(address, ADDRESS);
            self.writes.push(bytes.to_vec());
            self.selected = bytes[0];
            match bytes[0] {
                0x40 => {
                    self.state = 1;
                    let (id, cmd, body) = (bytes[1], bytes[2], &bytes[3..]);
                    let payload = match cmd {
                        command::INFO => [&[1, 0, 3][..], b"toh-template"].concat(),
                        command::READ => vec![1, 0, 0x10, 0x27, 0, 0, 1],
                        command::LED | command::INT => vec![body.first().copied().unwrap_or(0)],
                        command::ECHO => body.to_vec(),
                        _ => {
                            self.error = 1;
                            Vec::new()
                        }
                    };
                    self.reply = [&[id][..], &payload].concat();
                }
                0x11 => self
                    .reads
                    .push_back(usize::from(u16::from_le_bytes([bytes[1], bytes[2]]))),
                0x02 => self.event = 0,
                _ => {}
            }
            Ok(())
        }

        fn read(&mut self, _: u8, len: usize) -> io::Result<Vec<u8>> {
            match self.selected {
                0x10 => {
                    if self.state == 1 {
                        if self.busy_polls > 0 {
                            self.busy_polls -= 1;
                        } else {
                            self.state = if self.error == 0 { READY } else { ERROR };
                        }
                    }
                    let mut h = self.header();
                    if self.state != READY {
                        h[8..10].fill(0);
                    }
                    assert_eq!(len, STATUS);
                    Ok(h)
                }
                0x11 => {
                    assert_eq!(self.reads.pop_front(), Some(len));
                    let block = [self.header(), self.reply.clone()].concat();
                    assert_eq!(block.len(), len);
                    Ok(block)
                }
                _ => Ok(vec![0xff; len]),
            }
        }
    }

    #[test]
    fn a_command_polls_then_reads_its_reply() {
        let mut m = Mailbox::new(Cover {
            busy_polls: 2,
            ..Cover::default()
        });
        assert_eq!(m.echo(&[0xab, 0xcd]).ok(), Some(vec![0xab, 0xcd]));
        let w = &m.bus.writes;
        assert_eq!(w[0], [0x40, 1, command::ECHO, 0xab, 0xcd]);
        assert_eq!(w.iter().filter(|w| w[0] == 0x10).count(), 3);
        // 10 header bytes, the id and the two echoed bytes.
        assert_eq!(w.last(), Some(&vec![0x11, 13, 0]));
    }

    #[test]
    fn ids_advance_and_skip_zero() {
        let mut m = Mailbox::new(Cover::default());
        m.next_id = 255;
        m.led(Some(true)).ok();
        assert_eq!(m.bus.writes[0][1], 255);
        assert_eq!(m.next_id, 1);
    }

    #[test]
    fn decodes_info_inputs_and_led() {
        let mut m = Mailbox::new(Cover::default());
        let info = m.info().ok();
        assert_eq!(
            info,
            Some(Info {
                protocol: 1,
                firmware: "toh-template".into(),
                version: (0, 3)
            })
        );
        let inputs = m.inputs().ok();
        assert_eq!(
            inputs,
            Some(Inputs {
                button: true,
                phone_5v: false,
                uptime_ms: 10_000
            })
        );
        assert_eq!(m.led(Some(true)).ok(), Some(true));
        assert_eq!(m.led(None).ok(), Some(false));
        assert_eq!(m.allow_int(true).ok(), Some(true));
    }

    #[test]
    fn reports_a_rejected_command() {
        let mut m = Mailbox::new(Cover::default());
        assert!(matches!(m.command(0x7f, &[]), Err(Error::Rejected(1))));
    }

    #[test]
    fn rejects_a_target_that_is_not_the_mailbox() {
        struct Eeprom;
        impl Bus for Eeprom {
            fn write(&mut self, _: u8, _: &[u8]) -> io::Result<()> {
                Ok(())
            }
            fn read(&mut self, _: u8, len: usize) -> io::Result<Vec<u8>> {
                Ok(vec![0xff; len])
            }
        }
        assert!(matches!(
            Mailbox::new(Eeprom).status(),
            Err(Error::NotMailbox(_))
        ));
    }

    #[test]
    fn ack_clears_the_event() {
        let mut m = Mailbox::new(Cover {
            event: 1,
            ..Cover::default()
        });
        assert_eq!(m.status().map(|s| s.event).ok(), Some(1));
        m.ack().ok();
        assert_eq!(m.status().map(|s| s.event).ok(), Some(0));
    }
}
