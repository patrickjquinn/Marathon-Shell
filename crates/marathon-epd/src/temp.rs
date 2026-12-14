//! Panel temperature and the fast path's bands. Ink slows in the cold (GDE043A2 class: DU 300 ms
//! at 20 °C, 500 ms at 0 °C; rated 0–50 °C), so the binary transition gets more frames as it
//! cools, and below [`FAST_MIN_C`], or with no reading at all, the fast path is off and the panel
//! uses its stock waveforms.

use std::ops::RangeInclusive;

/// Where the panel's temperature comes from.
pub trait Thermometer {
    /// Degrees Celsius, or `None` with no reading.
    fn celsius(&mut self) -> Option<i32>;
}

/// The MP01: its CPLD's register 0x8F (0x15 = 21 °C on unit 2) or the PMIC's temperature
/// register. Neither is read yet, so the fast path stays off.
pub struct Mp01;

impl Thermometer for Mp01 {
    fn celsius(&mut self) -> Option<i32> {
        None
    }
}

/// Coldest temperature the fast path runs at.
pub const FAST_MIN_C: i32 = 5;
/// The frame counts a camera sweep tries, rail to rail.
pub const FRAMES: RangeInclusive<u32> = 8..=16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Band {
    /// Lower bound, °C.
    pub min_c: i32,
    /// Frames of a rail-to-rail binary transition, within [`FRAMES`].
    pub frames: u32,
}

/// Starting points until a camera sweep sets them: 12 frames from 20 °C, more below.
pub const BANDS: [Band; 3] = [
    Band {
        min_c: FAST_MIN_C,
        frames: 16,
    },
    Band {
        min_c: 12,
        frames: 14,
    },
    Band {
        min_c: 20,
        frames: 12,
    },
];

/// The band for a reading, or `None` for the stock waveforms: no reading, too cold, or below the
/// first band. `bands` ascend by `min_c`.
pub fn select(bands: &[Band], celsius: Option<i32>) -> Option<usize> {
    let c = celsius.filter(|&c| c >= FAST_MIN_C)?;
    bands.iter().rposition(|b| c >= b.min_c)
}

#[cfg(test)]
#[allow(
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    clippy::print_stderr,
    clippy::similar_names,
    reason = "tests"
)]
mod tests {
    use super::*;
    use crate::engine::Params;
    use crate::waveform::{EngineWaveform, Waveform};

    #[test]
    fn no_reading_or_cold_means_stock() {
        assert_eq!(Mp01.celsius(), None);
        assert_eq!(select(&BANDS, None), None);
        assert_eq!(select(&BANDS, Some(4)), None);
        assert_eq!(select(&BANDS, Some(-10)), None);
        assert_eq!(select(&BANDS, Some(5)), Some(0));
        assert_eq!(select(&BANDS, Some(19)), Some(1));
        assert_eq!(select(&BANDS, Some(21)), Some(2));
        assert_eq!(select(&BANDS, Some(45)), Some(2));
        // A band list that starts above the floor leaves the gap on stock too.
        let warm = [Band {
            min_c: 15,
            frames: 12,
        }];
        assert_eq!(select(&warm, Some(10)), None);
    }

    #[test]
    fn each_band_drives_its_frame_count() {
        assert!(BANDS.iter().all(|b| FRAMES.contains(&b.frames)));
        assert!(BANDS.windows(2).all(|w| w[0].min_c < w[1].min_c));
        let grey = &Waveform::reference().tables[1];
        let wf = EngineWaveform::new(&Waveform::fast(&BANDS, grey), 0, 1);
        for (i, b) in BANDS.iter().enumerate() {
            let p = Params::new(&wf, i);
            assert_eq!(wf.lut.len(p.bin_table, 0, 15), b.frames);
            assert_eq!(p.white_dc, i32::try_from(b.frames).unwrap_or(0));
            assert_eq!(wf.lut.len(p.grey_table, 15, 7), 24);
        }
        assert_eq!(wf.band(21), 2);
    }
}
