// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

//! The colour an app's icon mostly is: the home page's Featured banners
//! take it, so each banner looks like the app it shows.

use cxx_qt_lib::{AspectRatioMode, QImage, TransformationMode};

/// The icon is read at this size: enough to find its colours, quick to read.
const SIDE: i32 = 32;
/// Hue buckets of 30°.
const BUCKETS: usize = 12;

/// The cached icon at `path` as `#rrggbb`, or empty when it is grey, not
/// cached or not an image.
pub fn icon_colour(path: &str) -> String {
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let Some(image) = QImage::from_data(&bytes, None) else {
        return String::new();
    };
    let small = image.scaled(
        SIDE,
        SIDE,
        AspectRatioMode::IgnoreAspectRatio,
        TransformationMode::SmoothTransformation,
    );
    let mut pixels = Vec::new();
    for y in 0..small.height() {
        for x in 0..small.width() {
            let c = small.pixel_color(x, y);
            pixels.push(
                [c.red(), c.green(), c.blue(), c.alpha()].map(|v| u8::try_from(v).unwrap_or(0)),
            );
        }
    }
    dominant(&pixels).map_or_else(String::new, |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
}

/// Of the opaque, coloured pixels (RGBA), the hue most of them share,
/// weighted by how vivid each is, as their average colour. `None` when too
/// few pixels have a colour: a white, black or grey icon.
pub fn dominant(pixels: &[[u8; 4]]) -> Option<[u8; 3]> {
    let mut buckets = [[0.0_f32; 4]; BUCKETS];
    let mut opaque = 0_u16;
    for &[r, g, b, a] in pixels {
        if a < 128 {
            continue;
        }
        opaque = opaque.saturating_add(1);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        if max < 51 {
            continue;
        }
        let saturation = f32::from(max - min) / f32::from(max);
        if saturation < 0.25 {
            continue;
        }
        let weight = saturation * f32::from(max) / 255.0;
        let bucket = &mut buckets[bucket_of(r, g, b)];
        bucket[0] += weight;
        bucket[1] += weight * f32::from(r);
        bucket[2] += weight * f32::from(g);
        bucket[3] += weight * f32::from(b);
    }
    let best = buckets.iter().max_by(|a, b| a[0].total_cmp(&b[0]))?;
    // At least a few per cent of the icon, so a speck of colour on a grey
    // icon does not tint its banner.
    if opaque == 0 || best[0] < 0.04 * f32::from(opaque) {
        return None;
    }
    Some([best[1], best[2], best[3]].map(|sum| channel(sum / best[0])))
}

/// The 30° hue bucket of a colour that has one (max > min).
fn bucket_of(r: u8, g: u8, b: u8) -> usize {
    let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let sixths = if (max - r).abs() < f32::EPSILON {
        ((g - b) / delta).rem_euclid(6.0)
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    hue_bucket(sixths * 60.0)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a hue in [0, 360) maps to a bucket below BUCKETS"
)]
fn hue_bucket(degrees: f32) -> usize {
    ((degrees / 30.0) as usize).min(BUCKETS - 1)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
fn channel(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(colour: [u8; 4], count: usize) -> Vec<[u8; 4]> {
        vec![colour; count]
    }

    #[test]
    fn most_of_one_hue_wins() {
        let mut pixels = fill([200, 40, 40, 255], 600);
        pixels.extend(fill([40, 40, 200, 255], 200));
        pixels.extend(fill([255, 255, 255, 255], 224));
        assert_eq!(dominant(&pixels), Some([200, 40, 40]));
    }

    #[test]
    fn grey_white_and_clear_icons_have_none() {
        let mut pixels = fill([128, 128, 128, 255], 500);
        pixels.extend(fill([255, 255, 255, 255], 300));
        pixels.extend(fill([200, 40, 40, 0], 224));
        assert_eq!(dominant(&pixels), None);
        assert_eq!(dominant(&[]), None);
    }

    #[test]
    fn a_speck_of_colour_is_not_enough() {
        let mut pixels = fill([128, 128, 128, 255], 1000);
        pixels.extend(fill([0, 160, 80, 255], 10));
        assert_eq!(dominant(&pixels), None);
    }

    #[test]
    fn hues_wrap_at_red() {
        assert_eq!(bucket_of(255, 0, 10), BUCKETS - 1);
        assert_eq!(bucket_of(255, 10, 0), 0);
        assert_eq!(bucket_of(0, 255, 0), 4);
        assert_eq!(bucket_of(0, 0, 255), 8);
    }
}
