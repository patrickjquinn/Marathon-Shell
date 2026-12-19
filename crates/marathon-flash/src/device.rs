// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The devices Marathon Flash installs: the [install] tables of
//! devices/<vendor>/<codename>/device.toml (devices/device.schema.json).

use serde::Deserialize;

use crate::Error;

include!(concat!(env!("OUT_DIR"), "/manifests.rs"));

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub soc: String,
    pub install: Install,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    MtkDa,
    Fastboot,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Install {
    pub protocol: Protocol,
    pub hwcode: Option<u16>,
    pub product: Option<String>,
    pub writes_per_session: Option<usize>,
    #[serde(default)]
    pub session_gap_secs: u64,
    #[serde(default)]
    pub backup: Vec<String>,
    /// Before the first write, check that one Android slot still holds the
    /// modem software Marathon copies on its first start (`stock`).
    #[serde(default)]
    pub check_stock: bool,
    pub write: Vec<Write>,
    pub set_active: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Write {
    pub partition: String,
    pub file: String,
    pub splice: Option<Splice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Splice {
    Lk,
}

impl Install {
    /// The writes, grouped into the sessions the device takes them in.
    pub fn sessions(&self) -> Vec<&[Write]> {
        self.write
            .chunks(self.writes_per_session.unwrap_or(self.write.len()).max(1))
            .collect()
    }
}

pub fn manifests() -> Result<Vec<Manifest>, Error> {
    MANIFESTS
        .iter()
        .map(|m| toml::from_str(m).map_err(|e| Error::Protocol(format!("a device manifest: {e}"))))
        .collect()
}

pub fn find(id: &str) -> Result<Manifest, Error> {
    manifests()?
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| {
            Error::Protocol(format!(
                "no device {id} with an [install] table in devices/"
            ))
        })
}
