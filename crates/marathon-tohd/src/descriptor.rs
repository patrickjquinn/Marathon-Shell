//! The JTOH descriptor in a cover's memory chip (JP2601): a big-endian
//! header (`JTOH`, a CRC-32 over 0x08 to the end of the payload, vendor ID,
//! product ID, two reserved bytes, the payload's size), then the payload, one
//! CBOR map whose keys are all optional. The website keys (`VS`, `PS`)
//! and keys of later schemas are skipped.

use std::fmt;

use ciborium::Value;

pub const HEADER: usize = 16;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Descriptor {
    pub vendor_id: u16,
    pub product_id: u16,
    pub serial: String,
    pub vendor_name: String,
    pub product_name: String,
    /// `PO`: keep the 5 V on after identification.
    pub leave_power_on: bool,
    /// `PI`: the cover feeds the phone's charging input.
    pub power_input: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Magic([u8; 4]),
    Short { have: usize, need: usize },
    Checksum { stored: u32, computed: u32 },
    Payload(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Magic(m) => write!(f, "no JTOH magic ({m:02x?})"),
            Self::Short { have, need } => write!(f, "{have} bytes, the descriptor takes {need}"),
            Self::Checksum { stored, computed } => {
                write!(f, "CRC {stored:08x}, computed {computed:08x}")
            }
            Self::Payload(e) => write!(f, "payload: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// The bytes the whole descriptor takes, from its first [`HEADER`] bytes.
pub fn len(header: &[u8]) -> Result<usize, Error> {
    let Some(h) = header.get(..HEADER) else {
        return Err(Error::Short {
            have: header.len(),
            need: HEADER,
        });
    };
    if &h[..4] != b"JTOH" {
        return Err(Error::Magic([h[0], h[1], h[2], h[3]]));
    }
    Ok(HEADER + usize::from(u16::from_be_bytes([h[14], h[15]])))
}

pub fn parse(data: &[u8]) -> Result<Descriptor, Error> {
    let need = len(data)?;
    if data.len() < need {
        return Err(Error::Short {
            have: data.len(),
            need,
        });
    }
    let word = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    let stored = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    let computed = crc32fast::hash(&data[8..need]);
    if stored != computed {
        return Err(Error::Checksum { stored, computed });
    }
    let mut d = Descriptor {
        vendor_id: word(8),
        product_id: word(10),
        ..Descriptor::default()
    };
    if need == HEADER {
        return Ok(d);
    }
    let payload: Value =
        ciborium::from_reader(&data[HEADER..need]).map_err(|e| Error::Payload(e.to_string()))?;
    let Value::Map(entries) = payload else {
        return Err(Error::Payload("not a map".into()));
    };
    for (key, value) in entries {
        let Some(key) = key.as_text() else { continue };
        let text = |slot: &mut String| match &value {
            Value::Text(t) => {
                slot.clone_from(t);
                Ok(())
            }
            _ => Err(Error::Payload(format!("{key} is not a string"))),
        };
        let flag = |slot: &mut bool| {
            *slot = value
                .as_bool()
                .ok_or_else(|| Error::Payload(format!("{key} is not a boolean")))?;
            Ok(())
        };
        match key {
            "SN" => text(&mut d.serial)?,
            "VN" => text(&mut d.vendor_name)?,
            "PN" => text(&mut d.product_name)?,
            "PO" => flag(&mut d.leave_power_on)?,
            "PI" => flag(&mut d.power_input)?,
            _ => {}
        }
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The devkit template's descriptor, as its `toh_client::image::template()`
    /// builds it for `toh_writer` (vendor 0x0000, product 0x0001).
    const TEMPLATE: &str = "4a544f48c987ebb2000000010000003ba66253430062534e613062564e7554\
        6865204f746865722048616c66206465766b697462504e6c54656d706c61746520544f4862504ff5625049f4";

    fn template() -> Vec<u8> {
        let mut image: Vec<u8> = (0..TEMPLATE.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&TEMPLATE[i..i + 2], 16).unwrap_or_default())
            .collect();
        image.resize(256, 0xff);
        image
    }

    #[test]
    fn parses_the_devkit_template() {
        let image = template();
        assert_eq!(len(&image), Ok(75));
        assert_eq!(
            parse(&image),
            Ok(Descriptor {
                vendor_id: 0,
                product_id: 1,
                serial: "0".into(),
                vendor_name: "The Other Half devkit".into(),
                product_name: "Template TOH".into(),
                leave_power_on: true,
                ..Descriptor::default()
            })
        );
    }

    #[test]
    fn rejects_a_blank_memory() {
        assert_eq!(parse(&[0xff; 256]), Err(Error::Magic([0xff; 4])));
    }

    #[test]
    fn rejects_a_corrupted_payload() {
        let mut image = template();
        image[40] ^= 1;
        assert!(matches!(parse(&image), Err(Error::Checksum { .. })));
    }

    #[test]
    fn asks_for_the_whole_payload() {
        let image = template();
        assert_eq!(
            parse(&image[..50]),
            Err(Error::Short { have: 50, need: 75 })
        );
        assert!(matches!(
            len(&image[..8]),
            Err(Error::Short { need: 16, .. })
        ));
    }

    #[test]
    fn takes_a_header_without_payload() {
        let mut image = b"JTOH\0\0\0\0\x12\x34\x56\x78\0\0\0\0".to_vec();
        let crc = crc32fast::hash(&image[8..]).to_be_bytes();
        image[4..8].copy_from_slice(&crc);
        let d = parse(&image).unwrap_or_default();
        assert_eq!(
            (d.vendor_id, d.product_id, d.leave_power_on),
            (0x1234, 0x5678, false)
        );
    }

    #[test]
    fn rejects_a_known_key_of_the_wrong_type() {
        let mut image = template();
        // "PO": true becomes "PO": 21, the same length.
        let at = image
            .windows(3)
            .position(|w| w == b"bPO")
            .unwrap_or_default()
            + 3;
        image[at] = 0x15;
        let crc = crc32fast::hash(&image[8..75]).to_be_bytes();
        image[4..8].copy_from_slice(&crc);
        assert_eq!(
            parse(&image),
            Err(Error::Payload("PO is not a boolean".into()))
        );
    }
}
