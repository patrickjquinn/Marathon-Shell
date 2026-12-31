//! The light behind the logo of a cover that has one: an AW2023 in the
//! cover, which breathes on its own. It runs off the phone's 5 V, so the
//! cover is powered only while it is lit.

use std::io;

use crate::bus::Bus;

/// Jolla's covers with a lit logo: vendor, product. Inari Blue.
const LIT: [(u16, u16); 1] = [(1, 4)];

pub fn has_light(vendor: u16, product: u16) -> bool {
    LIT.contains(&(vendor, product))
}

const ADDRESS: u8 = 0x45;
/// The chip's ID register reads this.
const AW2023: u8 = 0x09;

/// Breathes at `level`, about four seconds a breath, as Jolla's service
/// sets it: the three channels light the one logo, so they run together.
pub fn breathe(bus: &mut impl Bus, level: u8) -> io::Result<()> {
    bus.write(ADDRESS, &[0x00])?;
    let id = bus.read(ADDRESS, 1)?;
    if id != [AW2023] {
        return Err(io::Error::other(format!(
            "no AW2023 in the cover: {id:02x?}"
        )));
    }
    for [register, value] in [
        [0x01, 0x01], // on
        [0x04, 0x01], // 10 mA at most
        [0x31, 0x9f], // the channels in step, on the pattern
        [0x32, 0x0f],
        [0x33, 0x0f],
        [0x34, level],
        [0x35, level],
        [0x36, level],
        [0x37, 0x66], // rise and hold
        [0x38, 0x66], // fall and off
        [0x39, 0x00], // for good
        [0x30, 0x07],
    ] {
        bus.write(ADDRESS, &[register, value])?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    struct Chip {
        id: u8,
        registers: [u8; 256],
    }

    impl Bus for Chip {
        fn write(&mut self, address: u8, bytes: &[u8]) -> io::Result<()> {
            assert_eq!(address, ADDRESS);
            if let [register, value] = bytes {
                self.registers[usize::from(*register)] = *value;
            }
            Ok(())
        }
        fn read(&mut self, _: u8, len: usize) -> io::Result<Vec<u8>> {
            assert_eq!(len, 1);
            Ok(vec![self.id])
        }
    }

    #[test]
    fn the_logo_breathes_at_its_level() {
        let mut chip = Chip {
            id: AW2023,
            registers: [0; 256],
        };
        breathe(&mut chip, 40).unwrap();
        assert_eq!(chip.registers[0x34..0x37], [40; 3]);
        assert_eq!((chip.registers[0x01], chip.registers[0x30]), (1, 7));
    }

    #[test]
    fn another_chip_is_left_alone() {
        let mut chip = Chip {
            id: 0x5a,
            registers: [0; 256],
        };
        assert!(breathe(&mut chip, 255).is_err());
        assert_eq!(chip.registers, [0; 256]);
    }

    #[test]
    fn only_inari_blue_is_known_to_have_one() {
        assert!(has_light(1, 4));
        assert!(!has_light(1, 1) && !has_light(0, 4));
    }
}
