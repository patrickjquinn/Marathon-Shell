// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The pieces docs/design/flash/*.dc.html are built from: its colours,
//! type, rows and drawings. The drawings are the boards' SVGs, rect for rect.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgb,
    Animation, AnimationExt as _, AnyElement, Div, EdgesRefinement, FontWeight, PathBuilder,
    Pixels, Point, Rgba, SharedString, Stateful,
};

use crate::phones::Drawing;

pub const SANS: &str = "Source Sans 3";
pub const MONO: &str = "JetBrains Mono";

pub const FLOOR: u32 = 0x0004_0404;
pub const SURFACE: u32 = 0x000d_0d0e;
pub const ELEVATED: u32 = 0x0016_1718;
pub const CARD_LINE: u32 = 0x001a_1b1c;
pub const RING: u32 = 0x0035_3536;
pub const KEY: u32 = 0x0028_2829;
pub const TEXT: u32 = 0x00f5_f5f5;
pub const SECONDARY: u32 = 0x009a_9a9a;
pub const PENDING: u32 = 0x008a_8a8a;
pub const HINT: u32 = 0x005a_5a5a;
pub const ACCENT: u32 = 0x001d_e9b6;
pub const ACCENT_HOVER: u32 = 0x007f_f5d6;
pub const ACCENT_DEEP: u32 = 0x000d_3d33;
pub const AMBER: u32 = 0x00f5_a524;
pub const AMBER_TEXT: u32 = 0x00f5_c26b;
pub const AMBER_FLOOR: u32 = 0x002a_1f0a;
pub const PAPER: u32 = 0x00e8_e8e3;
pub const SHEEN: u32 = 0x00a8_f7e3;
pub const ERROR: u32 = 0x00ef_4444;

/// CSS's `line-height: normal` for the boards' Source Sans 3 (hhea 1024 + 400).
pub const LINE_HEIGHT: f32 = 1.424;

/// The boards' cubic-bezier(.2,.8,.2,1), near enough.
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(4)
}

pub fn rgba(colour: u32, alpha: f32) -> Rgba {
    Rgba {
        a: alpha,
        ..rgb(colour)
    }
}

/// How far below its line box's top a line's baseline sits.
pub fn ascent(size: f32) -> f32 {
    size * 1.024
}

pub fn mono_ascent(size: f32) -> f32 {
    size * 1.02
}

/// A row whose children share a baseline, given each child's ascent.
/// GPUI's `items_baseline` meets them at their bottom edges instead.
pub fn baseline(parts: impl IntoIterator<Item = (f32, AnyElement)>) -> Div {
    let parts: Vec<_> = parts.into_iter().collect();
    let top = parts.iter().map(|p| p.0).fold(0., f32::max);
    div().flex().items_start().children(
        parts
            .into_iter()
            .map(|(a, e)| div().mt(px(top - a)).child(e)),
    )
}

pub fn text(size: f32, colour: u32, s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(colour))
        .child(s.into())
}

pub fn mono(size: f32, colour: u32, s: impl Into<SharedString>) -> Div {
    text(size, colour, s)
        .font_family(MONO)
        .font_weight(FontWeight::NORMAL)
        .line_height(relative(1.32))
}

/// A border of any width; GPUI's helpers stop at whole pixels.
pub fn border(mut d: Div, width: f32) -> Div {
    let w = Some(px(width).into());
    d.style().border_widths = EdgesRefinement {
        top: w,
        right: w,
        bottom: w,
        left: w,
    };
    d
}

/// Letters spaced EM apart, as `letter-spacing` sets them.
pub fn spaced(s: &str, size: f32, em: f32) -> Div {
    div()
        .flex()
        .gap(px(size * em))
        .pr(px(size * em))
        .text_size(px(size))
        .children(s.chars().map(|c| div().child(c.to_string())))
}

/// The wordmark's outlines with caps 30 high (docs/brand/build.py; its
/// --verify checks them), and their width.
const WORDMARK: &str = "M0 30V0.273H6.318L11.409 14.818Q11.909 16.227 12.318 17.614Q12.727 19 13.136 20.636H13.318Q13.727 19 14.114 17.614Q14.5 16.227 14.955 14.818L20.045 0.273H26.318V30H21.455V16.455Q21.455 15.045 21.568 13.227Q21.682 11.409 21.864 9.614Q22.045 7.818 22.227 6.455H22.045L19.682 14L14.864 27.273H11.318L6.5 14L4.227 6.455H4.045Q4.227 7.818 4.386 9.614Q4.545 11.409 4.659 13.227Q4.773 15.045 4.773 16.455V30ZM54.5 14.182 53.455 17.818H61.045L60 14.182Q59.273 11.818 58.614 9.318Q57.955 6.818 57.318 4.364H57.136Q56.545 6.864 55.886 9.341Q55.227 11.818 54.5 14.182ZM44.545 30 54.227 0.273H60.409L70.091 30H64.545L62.227 21.955H52.227L49.909 30ZM88.318 30V0.273H98.364Q101.455 0.273 103.932 1.091Q106.409 1.909 107.841 3.841Q109.273 5.773 109.273 9.091Q109.273 12.5 107.659 14.591Q106.045 16.682 103.364 17.591L110.455 30H104.545L98.136 18.364H93.591V30ZM93.591 14.182H97.818Q100.864 14.182 102.477 12.886Q104.091 11.591 104.091 9.091Q104.091 6.545 102.477 5.523Q100.864 4.5 97.818 4.5H93.591ZM135.591 14.182 134.545 17.818H142.136L141.091 14.182Q140.364 11.818 139.705 9.318Q139.045 6.818 138.409 4.364H138.227Q137.636 6.864 136.977 9.341Q136.318 11.818 135.591 14.182ZM125.636 30 135.318 0.273H141.5L151.182 30H145.636L143.318 21.955H133.318L131 30ZM172.5 30V4.727H163.909V0.273H186.364V4.727H177.773V30ZM205.864 30V0.273H211.136V12.227H223.182V0.273H228.455V30H223.182V16.818H211.136V30ZM262.091 30.545Q258.227 30.545 255.273 28.659Q252.318 26.773 250.659 23.295Q249 19.818 249 15Q249 10.182 250.659 6.773Q252.318 3.364 255.273 1.545Q258.227 -0.273 262.091 -0.273Q266 -0.273 268.955 1.545Q271.909 3.364 273.568 6.773Q275.227 10.182 275.227 15Q275.227 19.818 273.568 23.295Q271.909 26.773 268.955 28.659Q266 30.545 262.091 30.545ZM262.091 25.955Q265.591 25.955 267.682 22.977Q269.773 20 269.773 15Q269.773 10 267.682 7.159Q265.591 4.318 262.091 4.318Q258.591 4.318 256.5 7.159Q254.409 10 254.409 15Q254.409 20 256.5 22.977Q258.591 25.955 262.091 25.955ZM295.727 30V0.273H301.5L310.409 16.636Q311.227 18.136 311.977 19.864Q312.727 21.591 313.409 23.364H313.591Q313.409 20.955 313.182 18.341Q312.955 15.727 312.955 13.273V0.273H318V30H312.227L303.318 13.636Q301.591 10.5 300.227 6.909H300.045Q300.318 9.227 300.545 11.841Q300.773 14.455 300.773 17V30Z";
const WORDMARK_WIDTH: f32 = 318.;

/// A path of absolute M, L, H, V, Q and Z, scaled by `k` from `origin`.
/// A command's numbers may repeat it; after M they are lines, as in SVG.
fn svg_path(d: &str, k: f32, origin: Point<Pixels>) -> PathBuilder {
    let mut path = PathBuilder::fill();
    let at = |x: f32, y: f32| origin + point(px(x * k), px(y * k));
    let (mut x, mut y) = (0., 0.);
    let mut rest = d;
    while let Some(command) = rest.chars().next() {
        let end = rest[1..]
            .find(|ch: char| ch.is_ascii_alphabetic())
            .map_or(rest.len(), |i| i + 1);
        let nums: Vec<f32> = rest[1..end]
            .split_whitespace()
            .filter_map(|t| t.parse().ok())
            .collect();
        rest = &rest[end..];
        match command {
            'M' | 'L' => {
                for (i, &[px_, py_]) in nums.as_chunks::<2>().0.iter().enumerate() {
                    (x, y) = (px_, py_);
                    if command == 'M' && i == 0 {
                        path.move_to(at(x, y));
                    } else {
                        path.line_to(at(x, y));
                    }
                }
            }
            'Q' => {
                for &[cx, cy, to_x, to_y] in nums.as_chunks::<4>().0 {
                    (x, y) = (to_x, to_y);
                    path.curve_to(at(x, y), at(cx, cy));
                }
            }
            'H' | 'V' => {
                for &value in &nums {
                    if command == 'H' {
                        x = value;
                    } else {
                        y = value;
                    }
                    path.line_to(at(x, y));
                }
            }
            _ => path.close(),
        }
    }
    path
}

/// MARATHON with caps `cap` high.
fn wordmark(cap: f32, colour: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if let Ok(path) = svg_path(WORDMARK, cap / 30., bounds.origin).build() {
                window.paint_path(path, rgb(colour));
            }
        },
    )
    .w(px(cap * WORDMARK_WIDTH / 30.))
    .h(px(cap))
}

/// The horizontal lockup (`docs/brand/BRAND_GUIDE.md`) and the product's
/// name: the wordmark's caps as tall as the M and on its baseline.
pub fn header(pill: Div) -> Div {
    const DISC: f32 = 40.;
    let unit = DISC / 96.;
    let base = 63. * unit;
    let cap = 30. * unit;
    // Regular's caps are 0.66 em: "Flash" at the wordmark's cap height.
    let flash = cap / 0.66;
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(32.))
        .py(px(20.))
        .border_b_1()
        .border_color(rgb(ELEVATED))
        .child(
            div()
                .flex()
                .items_start()
                .child(logo_mark(DISC))
                .child(
                    div()
                        .ml(px(DISC / 4.))
                        .mt(px(base - cap))
                        .child(wordmark(cap, TEXT)),
                )
                .child(
                    text(flash, SECONDARY, "Flash")
                        .ml(px(DISC / 2.))
                        .mt(px(base - ascent(flash))),
                ),
        )
        .child(pill)
}

/// The mark, `size` across: the master's M on its 96 grid.
pub fn logo_mark(size: f32) -> Div {
    const M: [(f32, f32); 12] = [
        (30., 63.),
        (30., 33.),
        (36., 33.),
        (48., 51.),
        (60., 33.),
        (66., 33.),
        (66., 63.),
        (60., 63.),
        (60., 43.),
        (48., 59.),
        (36., 43.),
        (36., 63.),
    ];
    let stop = |c: u32, at: f32| linear_color_stop(rgb(c), at);
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(999.))
        .bg(linear_gradient(
            180.,
            stop(ACCENT, 0.),
            stop(0x0000_bfa5, 1.),
        ))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let k = size / 96.;
                    let mut b = PathBuilder::fill();
                    for (i, &(x, y)) in M.iter().enumerate() {
                        let p = bounds.origin + point(px(x * k), px(y * k));
                        if i == 0 {
                            b.move_to(p);
                        } else {
                            b.line_to(p);
                        }
                    }
                    b.close();
                    if let Ok(path) = b.build() {
                        window.paint_path(path, rgb(0));
                    }
                },
            )
            .size_full(),
        )
}

pub struct Pill {
    pub dot: u32,
    pub pulse: bool,
    pub label: SharedString,
    pub detail: Option<SharedString>,
    pub floor: u32,
    pub colour: u32,
}

pub fn pill(p: Pill) -> Div {
    let colour = p.dot;
    // mf-pulse: a halo 0 to 10 px out, fading, over the first 70 % of 1.8 s.
    // A disc, not a box-shadow: GPUI's spread keeps the dot's 4 px corners.
    let halo = div().absolute().size_full().with_animation(
        "pulse",
        Animation::new(Duration::from_millis(1800)).repeat(),
        move |d, t| {
            let t = (t / 0.7).min(1.);
            let spread = 10. * t;
            d.child(
                div()
                    .absolute()
                    .left(px(-spread))
                    .top(px(-spread))
                    .size(px(8. + 2. * spread))
                    .rounded(px(999.))
                    .bg(rgba(colour, 0.55 * (1. - t))),
            )
        },
    );
    let dot = div()
        .relative()
        .size(px(8.))
        .flex_shrink_0()
        .when(p.pulse, |d| d.child(halo))
        .child(
            div()
                .absolute()
                .size_full()
                .rounded(px(999.))
                .bg(rgb(colour)),
        );
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .bg(rgb(p.floor))
        .px(px(14.))
        .py(px(8.))
        .rounded(px(4.))
        .child(dot)
        .child(text(15., p.colour, p.label))
        .children(p.detail.map(|d| mono(13., SECONDARY, d)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Done,
    Active,
    Pending,
}

pub fn rail_item(id: usize, n: usize, label: SharedString, mark: Mark) -> Stateful<Div> {
    let (colour, circle) = match mark {
        Mark::Done => (
            SECONDARY,
            div()
                .bg(rgb(ACCENT_DEEP))
                .text_color(rgb(ACCENT))
                .child("✓"),
        ),
        Mark::Active => (
            ACCENT,
            div()
                .border_1()
                .border_color(rgb(ACCENT))
                .child(n.to_string()),
        ),
        Mark::Pending => (
            PENDING,
            div()
                .border_1()
                .border_color(rgb(RING))
                .child(n.to_string()),
        ),
    };
    div()
        .id(("step", id))
        .flex()
        .items_center()
        .gap(px(12.))
        .py(px(10.))
        .text_color(rgb(colour))
        .child(
            circle
                // CSS content-box: the 1 px ring sits outside the 24 px.
                .size(px(if mark == Mark::Done { 24. } else { 26. }))
                .flex_shrink_0()
                .rounded(px(999.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.)),
        )
        .child(div().text_size(px(17.)).child(label))
}

pub fn title(h1: impl Into<SharedString>, p: impl Into<SharedString>, width: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(40.))
                .font_weight(FontWeight::EXTRA_LIGHT)
                .child(h1.into()),
        )
        .child(text(17., SECONDARY, p).max_w(px(width)))
}

pub fn primary(id: &'static str, label: impl Into<SharedString>, enabled: bool) -> Stateful<Div> {
    let b = div()
        .id(id)
        .px(px(28.))
        .py(px(14.))
        .rounded(px(4.))
        .text_size(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label.into());
    if enabled {
        b.bg(rgb(ACCENT))
            .text_color(rgb(0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ACCENT_HOVER)))
    } else {
        b.bg(rgb(ELEVATED)).text_color(rgb(HINT))
    }
}

pub fn secondary(id: &'static str, label: impl Into<SharedString>, enabled: bool) -> Stateful<Div> {
    let b = div()
        .id(id)
        .px(px(28.))
        .py(px(14.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(RING))
        .text_size(px(17.))
        .child(label.into());
    if enabled {
        b.text_color(rgb(TEXT))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(SECONDARY)))
    } else {
        b.text_color(rgb(HINT))
    }
}

pub fn link(
    id: &'static str,
    size: f32,
    colour: u32,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    text(size, colour, label)
        .id(id)
        .cursor_pointer()
        .hover(|s| s.text_color(rgb(ACCENT_HOVER)))
}

/// A check row's or file row's leading mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Done,
    Busy,
    Live,
    /// A steady ●: happening now, nothing to wait on.
    Now,
    Next,
    Failed,
}

pub fn icon(i: Icon, size: f32) -> AnyElement {
    let glyph = |g: &'static str, c: u32| {
        div()
            .w(px(18.))
            .flex_shrink_0()
            .text_size(px(size))
            .text_color(rgb(c))
            .child(g)
    };
    match i {
        Icon::Done => glyph("✓", ACCENT).into_any_element(),
        Icon::Next => glyph("○", HINT).into_any_element(),
        Icon::Now => glyph("●", ACCENT).into_any_element(),
        Icon::Failed => glyph("✕", ERROR).into_any_element(),
        Icon::Live => glyph("●", ACCENT)
            .with_animation(
                "live",
                Animation::new(Duration::from_millis(1200)).repeat(),
                |d, t| d.opacity(1. - 0.7 * (1. - (t * TAU).cos()) / 2.),
            )
            .into_any_element(),
        Icon::Busy => spinner().into_any_element(),
    }
}

/// The boards' 18 px ring, a 30-of-44 dash, turning once a second.
fn spinner() -> impl IntoElement {
    div().size(px(18.)).flex_shrink_0().with_animation(
        "spin",
        Animation::new(Duration::from_secs(1)).repeat(),
        |d, t| {
            d.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        let c = bounds.center();
                        let start = t * TAU;
                        let sweep = TAU * 30. / 44.;
                        let mut b = PathBuilder::stroke(px(2.));
                        for i in 0..=24u8 {
                            let a = start + sweep * f32::from(i) / 24.;
                            let p = point(c.x + px(7. * a.cos()), c.y + px(7. * a.sin()));
                            if i == 0 {
                                b.move_to(p);
                            } else {
                                b.line_to(p);
                            }
                        }
                        if let Ok(path) = b.build() {
                            window.paint_path(path, rgb(ACCENT));
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

/// A polyline in a W×H box, as an SVG path's M and L points.
pub fn polyline(w: f32, h: f32, points: &'static [(f32, f32)], width: f32, colour: u32) -> Div {
    div().w(px(w)).h(px(h)).child(
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let mut b = PathBuilder::stroke(px(width));
                for (i, &(x, y)) in points.iter().enumerate() {
                    let p = bounds.origin + point(px(x), px(y));
                    if i == 0 {
                        b.move_to(p);
                    } else {
                        b.line_to(p);
                    }
                }
                if let Ok(path) = b.build() {
                    window.paint_path(path, rgb(colour));
                }
            },
        )
        .size_full(),
    )
}

/// An SVG rect at X, Y, W×H, scaled by S.
#[allow(clippy::many_single_char_names, reason = "an SVG rect's attributes")]
pub fn at(s: f32, x: f32, y: f32, w: f32, h: f32) -> Div {
    div()
        .absolute()
        .left(px(x * s))
        .top(px(y * s))
        .w(px(w * s))
        .h(px(h * s))
}

/// An SVG rect with a 1.5 stroke: the stroke straddles the outline.
#[allow(clippy::many_single_char_names, reason = "an SVG rect's attributes")]
pub fn outline(s: f32, x: f32, y: f32, w: f32, h: f32, r: f32, colour: u32) -> Div {
    let half = 0.75 / s;
    border(
        at(s, x - half, y - half, w + 2. * half, h + 2. * half)
            .rounded(px((r + half) * s))
            .border_color(rgb(colour)),
        1.5,
    )
}

/// A card's 56×72 phone, scaled by S; LIT when its card is chosen.
pub fn phone_drawing(d: Drawing, s: f32, lit: bool) -> Div {
    let line = if lit { ACCENT } else { SECONDARY };
    let screen = if lit { ACCENT_DEEP } else { ELEVATED };
    let keys = |x0: f32, w: f32, y0: f32, alpha: f32| {
        [y0, y0 + 7.]
            .into_iter()
            .flat_map(move |y| (0..4u8).map(move |i| (x0 + (w + 2.) * f32::from(i), y)))
            .map(move |(x, y)| at(s, x, y, w, 4.).bg(rgba(line, alpha)))
            .collect::<Vec<_>>()
    };
    let box_ = div()
        .relative()
        .w(px(56. * s))
        .h(px(72. * s))
        .flex_shrink_0();
    match d {
        Drawing::Keyboard => box_
            .child(outline(s, 4., 2., 48., 68., 6., line))
            .child(at(s, 10., 8., 36., 32.).bg(rgb(screen)))
            .children(keys(10., 6., 48., if lit { 0.7 } else { 0.6 })),
        Drawing::Slab => box_
            .child(outline(s, 12., 2., 32., 68., 5., line))
            .child(at(s, 16., 7., 24., 56.).bg(rgb(screen))),
        Drawing::Epaper => box_
            .child(outline(s, 8., 2., 40., 68., 5., line))
            .child(at(s, 13., 7., 30., 34.).bg(rgb(PAPER)))
            .children(keys(13., 5., 47., 0.6)),
        Drawing::Librem => box_
            .child(outline(s, 12., 2., 32., 68., 4., line))
            .child(at(s, 16., 8., 24., 54.).bg(rgb(screen))),
        Drawing::Handheld => box_
            .child(outline(s, 4., 14., 48., 44., 4., line))
            .child(at(s, 10., 20., 36., 22.).bg(rgb(screen)))
            .child(at(s, 10., 47., 36., 5.).bg(rgba(line, 0.6))),
    }
}

/// Prepare.dc.html's Q25: the volume keys held while the cable goes in.
pub fn download_mode_drawing() -> Div {
    let keys = [52., 76., 100., 124.]
        .into_iter()
        .flat_map(|x| [130., 148.].map(|y| at(1., x, y, 20., 12.).bg(rgb(RING))));
    let held = |id: &'static str, y: f32| {
        at(1., 160., y, 6., 14.)
            .rounded(px(2.))
            .bg(rgb(ACCENT))
            .with_animation(
                id,
                Animation::new(Duration::from_millis(1400)).repeat(),
                |d, t| d.opacity(1. - 0.75 * (1. - (t * TAU).cos()) / 2.),
            )
    };
    let plug = div()
        .absolute()
        .left(px(0.))
        .top(px(0.))
        .size_full()
        .child(
            at(1., 92., 222., 16., 22.)
                .rounded(px(2.))
                .bg(rgb(SECONDARY)),
        )
        .child(at(1., 98., 244., 4., 14.).bg(rgb(SECONDARY)))
        .with_animation(
            "plug",
            Animation::new(Duration::from_millis(2800)).repeat(),
            |d, t| {
                let t = ease_out((t / 0.4).min(1.));
                d.top(px(26. * (1. - t))).opacity(t)
            },
        );
    div()
        .relative()
        .w(px(200.))
        .h(px(260.))
        .child(outline(1., 40., 10., 120., 200., 14., SECONDARY).bg(rgb(SURFACE)))
        .child(at(1., 52., 24., 96., 92.).bg(rgb(FLOOR)))
        .children(keys)
        .child(at(1., 52., 166., 92., 12.).bg(rgb(RING)))
        .child(held("vol-up", 58.))
        .child(held("vol-down", 76.))
        .child(at(1., 172., 68., 40., 16.).child(text(12., ACCENT, "hold")))
        .child(plug)
}

/// Install.dc.html's computer and phone; the line flows while LIVE.
pub fn install_drawing(phone: &'static str, live: bool) -> Div {
    let (stroke, flow) = if live {
        (ACCENT, ACCENT)
    } else {
        (SECONDARY, RING)
    };
    let keys = [420., 440., 460., 480.]
        .into_iter()
        .flat_map(|x| [94., 108.].map(|y| at(1., x, y, 16., 9.).bg(rgb(KEY))));
    let dashes = div()
        .absolute()
        .left(px(182.))
        .top(px(77.))
        .w(px(218.))
        .h(px(2.))
        .overflow_hidden()
        .child(
            div()
                .relative()
                .flex()
                .gap(px(14.))
                .children((0..12).map(|_| div().w(px(6.)).h(px(2.)).bg(rgb(flow))))
                .with_animation(
                    "flow",
                    Animation::new(Duration::from_millis(800)).repeat(),
                    move |d, t| d.left(px(if live { 20. * t - 20. } else { 0. })),
                ),
        );
    div()
        .relative()
        .w(px(560.))
        .h(px(150.))
        .child(outline(1., 20., 30., 150., 96., 4., SECONDARY))
        .child(at(1., 8., 126., 174., 8.).rounded(px(2.)).bg(rgb(RING)))
        .child(
            at(1., 20., 30., 150., 96.)
                .flex()
                .items_center()
                .justify_center()
                .child(text(14., SECONDARY, "This computer")),
        )
        .child(dashes)
        .child(outline(1., 410., 10., 96., 130., 10., stroke).bg(rgb(FLOOR)))
        .child(
            at(1., 420., 22., 76., 62.)
                .bg(rgb(if live { ACCENT_DEEP } else { ELEVATED }))
                .flex()
                .items_center()
                .justify_center()
                .child(text(13., if live { ACCENT } else { SECONDARY }, phone)),
        )
        .children(keys)
}

/// The boards' progress bar; a LIVE one carries the moving sheen.
pub fn progress(height: f32, fraction: f32, live: bool) -> Div {
    let tile = |_| {
        let stop = |c: u32, at: f32| linear_color_stop(rgb(c), at);
        div()
            .flex()
            .flex_shrink_0()
            .w(px(400.))
            .h_full()
            .child(div().w(px(160.)).h_full().bg(rgb(ACCENT)))
            .child(div().w(px(40.)).h_full().bg(linear_gradient(
                90.,
                stop(ACCENT, 0.),
                stop(SHEEN, 1.),
            )))
            .child(div().w(px(40.)).h_full().bg(linear_gradient(
                90.,
                stop(SHEEN, 0.),
                stop(ACCENT, 1.),
            )))
            .child(div().w(px(160.)).h_full().bg(rgb(ACCENT)))
    };
    let fill = div().h_full().w(relative(fraction)).bg(rgb(ACCENT));
    let fill = if live {
        fill.relative().overflow_hidden().child(
            div()
                .absolute()
                .top(px(0.))
                .h_full()
                .flex()
                .children((0..5).map(tile))
                .with_animation(
                    "sheen",
                    Animation::new(Duration::from_millis(1600)).repeat(),
                    |d, t| d.left(px((800. * t - 200.).rem_euclid(400.) - 400.)),
                ),
        )
    } else {
        fill
    };
    div()
        .h(px(height))
        .rounded(px(2.))
        .bg(rgb(ELEVATED))
        .overflow_hidden()
        .child(fill)
}

/// Done.dc.html's tick: drawn in once, with a ring that keeps widening.
pub fn done_mark() -> Div {
    const TICK: [(f32, f32); 3] = [(42., 61.), (55., 74.), (79., 48.)];
    let ring = div()
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .with_animation(
            "ring",
            Animation::new(Duration::from_secs(2))
                .repeat()
                .with_easing(ease_out),
            |d, t| {
                let r = 40. * (0.6 + 0.9 * t);
                d.child(
                    div()
                        .size(px(2. * r))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(rgba(ACCENT, 0.8 * (1. - t))),
                )
            },
        );
    let tick = div().absolute().size_full().with_animation(
        "tick",
        Animation::new(Duration::from_millis(900)),
        |d, t| {
            let t = ease_out(((t * 900. - 200.) / 700.).clamp(0., 1.));
            d.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        let legs = [
                            (TICK[1].0 - TICK[0].0).hypot(TICK[1].1 - TICK[0].1),
                            (TICK[2].0 - TICK[1].0).hypot(TICK[2].1 - TICK[1].1),
                        ];
                        let mut left = t * (legs[0] + legs[1]);
                        let mut b = PathBuilder::stroke(px(3.));
                        b.move_to(bounds.origin + point(px(TICK[0].0), px(TICK[0].1)));
                        for (i, leg) in legs.iter().enumerate() {
                            let part = (left / leg).min(1.);
                            let (from, to) = (TICK[i], TICK[i + 1]);
                            b.line_to(
                                bounds.origin
                                    + point(
                                        px(from.0 + (to.0 - from.0) * part),
                                        px(from.1 + (to.1 - from.1) * part),
                                    ),
                            );
                            left -= leg;
                            if left <= 0. {
                                break;
                            }
                        }
                        if t > 0. {
                            if let Ok(path) = b.build() {
                                window.paint_path(path, rgb(ACCENT));
                            }
                        }
                    },
                )
                .size_full(),
            )
        },
    );
    div()
        .relative()
        .size(px(120.))
        .child(ring)
        .child(
            at(1., 20., 20., 80., 80.)
                .rounded(px(999.))
                .bg(rgb(ACCENT_DEEP)),
        )
        .child(tick)
}
