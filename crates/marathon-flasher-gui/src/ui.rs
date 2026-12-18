// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The pieces docs/design/flasher/*.dc.html are built from: its colours,
//! type, rows and drawings. The drawings are the boards' SVGs, rect for rect.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    canvas, div, point, prelude::*, px, relative, rgb, Animation, AnimationExt as _, AnyElement,
    BoxShadow, Div, EdgesRefinement, FontWeight, Hsla, PathBuilder, Rgba, SharedString, Stateful,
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

pub fn text(size: f32, colour: u32, s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(colour))
        .child(s.into())
}

pub fn mono(size: f32, colour: u32, s: impl Into<SharedString>) -> Div {
    text(size, colour, s)
        .font_family(MONO)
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

pub fn header(pill: Div) -> Div {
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
                .items_baseline()
                .gap(px(12.))
                .child(spaced("MARATHON", 22., 0.32).font_weight(FontWeight::SEMIBOLD))
                .child(text(18., SECONDARY, "Flasher")),
        )
        .child(pill)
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
    let dot = div().size(px(8.)).rounded(px(999.)).bg(rgb(p.dot));
    let dot = if p.pulse {
        let colour = p.dot;
        dot.with_animation(
            "pulse",
            Animation::new(Duration::from_millis(1800)).repeat(),
            move |d, t| {
                let t = (t / 0.7).min(1.);
                d.shadow(vec![BoxShadow {
                    color: Hsla::from(rgba(colour, 0.55 * (1. - t))),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(10. * t),
                    inset: false,
                }])
            },
        )
        .into_any_element()
    } else {
        dot.into_any_element()
    };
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
                .size(px(26.))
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
