// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Embeds the device manifests that have an [install] table.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let devices = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?)
        .join("../../devices")
        .canonicalize()?;
    println!("cargo::rerun-if-changed={}", devices.display());
    let mut found = Vec::new();
    for vendor in fs::read_dir(&devices)? {
        let vendor = vendor?.path();
        if !vendor.is_dir() {
            continue;
        }
        for device in fs::read_dir(&vendor)? {
            let manifest = device?.path().join("device.toml");
            if manifest.is_file() && fs::read_to_string(&manifest)?.contains("\n[install]") {
                found.push(manifest);
            }
        }
    }
    found.sort();
    let mut out = String::from("pub const MANIFESTS: &[&str] = &[\n");
    for m in &found {
        writeln!(out, "    include_str!({:?}),", m.display().to_string())?;
    }
    out += "];\n";
    fs::write(
        PathBuf::from(env::var("OUT_DIR")?).join("manifests.rs"),
        out,
    )?;
    Ok(())
}
