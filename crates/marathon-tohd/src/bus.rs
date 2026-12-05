//! I2C through i2c-dev: each write and each read is its own transaction, with
//! a STOP between them, as the covers' protocols expect.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;

pub trait Bus {
    fn write(&mut self, address: u8, bytes: &[u8]) -> io::Result<()>;
    fn read(&mut self, address: u8, len: usize) -> io::Result<Vec<u8>>;
}

pub struct I2c {
    file: File,
    selected: Option<u8>,
}

const I2C_SLAVE: u16 = 0x0703;

impl I2c {
    pub fn new(file: File) -> Self {
        Self {
            file,
            selected: None,
        }
    }

    fn select(&mut self, address: u8) -> io::Result<()> {
        if self.selected != Some(address) {
            // SAFETY: I2C_SLAVE takes the address as a plain integer.
            let r = unsafe {
                libc::ioctl(
                    self.file.as_raw_fd(),
                    I2C_SLAVE.into(),
                    libc::c_ulong::from(address),
                )
            };
            if r < 0 {
                return Err(io::Error::last_os_error());
            }
            self.selected = Some(address);
        }
        Ok(())
    }
}

impl Bus for I2c {
    fn write(&mut self, address: u8, bytes: &[u8]) -> io::Result<()> {
        self.select(address)?;
        self.file.write_all(bytes)
    }

    fn read(&mut self, address: u8, len: usize) -> io::Result<Vec<u8>> {
        self.select(address)?;
        let mut buf = vec![0; len];
        self.file.read_exact(&mut buf)?;
        Ok(buf)
    }
}
