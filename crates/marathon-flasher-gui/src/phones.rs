// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The phones on the first screen, as docs/design/flasher/Main.dc.html shows
//! them. A phone installs only if devices/ has an [install] table for it.

use marathon_flasher::device::Manifest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawing {
    Keyboard,
    Slab,
    Epaper,
    Librem,
    Handheld,
}

#[derive(Debug)]
pub struct Phone {
    /// The device.toml id.
    pub id: &'static str,
    pub name: &'static str,
    /// As in "Continue with the Q25".
    pub short: &'static str,
    /// For backup folder names.
    pub tag: &'static str,
    pub how: &'static str,
    pub drawing: Drawing,
}

pub const PHONES: [Phone; 6] = [
    Phone {
        id: "zinwa-q25",
        name: "Zinwa Q25",
        short: "Q25",
        tag: "q25",
        how: "download mode",
        drawing: Drawing::Keyboard,
    },
    Phone {
        id: "jolla-jp2601",
        name: "Jolla Phone (2026)",
        short: "Jolla Phone",
        tag: "jp2601",
        how: "fastboot",
        drawing: Drawing::Slab,
    },
    Phone {
        id: "minimal-mp01",
        name: "Minimal Phone MP01",
        short: "MP01",
        tag: "mp01",
        how: "e-paper",
        drawing: Drawing::Epaper,
    },
    Phone {
        id: "purism-librem5",
        name: "Librem 5",
        short: "Librem 5",
        tag: "librem5",
        how: "USB recovery",
        drawing: Drawing::Librem,
    },
    Phone {
        id: "pine64-pinephone",
        name: "PinePhone",
        short: "PinePhone",
        tag: "pinephone",
        how: "microSD",
        drawing: Drawing::Slab,
    },
    Phone {
        id: "hackberrypi-cm5",
        name: "HackberryPi · Pi 5",
        short: "HackberryPi",
        tag: "hackberrypi",
        how: "SD or NVMe",
        drawing: Drawing::Handheld,
    },
];

/// The phone's manifest, if it has an [install] table.
pub fn manifest<'a>(manifests: &'a [Manifest], phone: &Phone) -> Option<&'a Manifest> {
    manifests.iter().find(|m| m.id == phone.id)
}

/// The phone whose manifest installs the chip with HWCODE.
pub fn by_hwcode(manifests: &[Manifest], hwcode: u16) -> Option<usize> {
    let m = manifests
        .iter()
        .find(|m| m.install.hwcode == Some(hwcode))?;
    PHONES.iter().position(|p| p.id == m.id)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    #[test]
    fn every_manifest_has_a_card() {
        let manifests = marathon_flasher::device::manifests().unwrap();
        for m in &manifests {
            assert!(PHONES.iter().any(|p| p.id == m.id), "{} has no card", m.id);
        }
    }

    #[test]
    fn the_q25_is_found_by_its_chip() {
        let manifests = marathon_flasher::device::manifests().unwrap();
        assert_eq!(by_hwcode(&manifests, 0x1208), Some(0));
        assert_eq!(by_hwcode(&manifests, 0xffff), None);
    }

    #[test]
    fn only_some_phones_install() {
        let manifests = marathon_flasher::device::manifests().unwrap();
        let installs: Vec<_> = PHONES
            .iter()
            .filter(|p| manifest(&manifests, p).is_some())
            .map(|p| p.short)
            .collect();
        assert_eq!(installs, ["Q25", "Jolla Phone", "MP01"]);
    }
}
