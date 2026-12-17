//! Drive through the MP01 CPLD's three-state image (`MARATHON_EPD_E=1`, with
//! `MARATHON_EPD_DIRECT=1`). The CPLD keeps the last frame it took and drives the pixels that
//! change in it: ink (0x000000) towards black, paper (0xffffff) towards white. Frames go out on
//! the primary plane, scanned continuously like any picture, never once and then dropped.
//!
//! The engine drives while the CPLD's slot holds that image (`/run/mp01-cpld-slot`, from
//! mp01-cpld-slot) or a supervised test window has it (`/var/lib/mp01-eco/nonstock`), as seen
//! at each turn-on. Otherwise the panel is on its stock waveforms and gets the scene in grey.
//!
//! By default (`N` 0) the frame is the scene's black/white sides: the CPLD drives a pixel when
//! its value changes, for as long as its waveform mode says, and takes a change only once it has
//! stayed on screen for a while (on unit 2, more than 12 frames). So a pixel keeps each value it
//! is sent for `LOCK` frames (18), the value it still owes goes out when that ends, and the panel
//! never keeps a change that was cut short. After about a screen of changed pixels, or 5 minutes
//! of drive, every pixel goes to black, then white, then back to the scene. `N` > 0 times drives
//! in the engine instead (`N` steps of `STEP` vblanks, a mid-drive reversal driven back by the
//! steps it had), for a CPLD that applies codes per scan; v37 does not.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::{scene_luma, Kms, BAYER};
use crate::log;

const SLOT: &str = "/run/mp01-cpld-slot";
const WINDOW: &str = "/var/lib/mp01-eco/nonstock";
const INK: u32 = 0;
const PAPER: u32 = 0x00FF_FFFF;
/// About one full screen of changed pixels (Glider's MED threshold scaled to 800x600).
const CLEAR_PIXELS: u64 = 470_000;
const CLEAR_EVERY: Duration = Duration::from_secs(300);

pub(crate) fn enabled() -> bool {
    super::enabled() && std::env::var("MARATHON_EPD_E").is_ok_and(|v| v == "1")
}

/// The slot holds the three-state image. It loads at the panel's next power-up, and the
/// engine's black/white frames show as such under stock until then.
fn live() -> bool {
    std::fs::read_to_string(SLOT).is_ok_and(|s| s.trim() == "e2") || Path::new(WINDOW).exists()
}

fn env_u32(name: &str, default: u32, max: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|v| {
            let v = v.trim();
            v.strip_prefix("0x")
                .map_or_else(|| v.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
        })
        .filter(|&v| v <= max)
        .unwrap_or(default)
}

/// Per pixel: the side the panel is believed to be on, and the drive left (+ white, − black).
pub(crate) struct Tern {
    n: i8,
    side: Vec<bool>,
    left: Vec<i8>,
    /// N 0: frames a pixel keeps the value it was last sent, so the CPLD's drive of that change
    /// runs to the end before the next one.
    lock: u8,
}

impl Tern {
    pub(crate) fn new(len: usize, n: u8, lock: u8) -> Self {
        Self {
            n: i8::try_from(n.min(60)).unwrap_or(9),
            side: vec![true; len],
            left: vec![0; len],
            lock,
        }
    }

    /// The panel shows `white` now (a stock picture), nothing in flight.
    pub(crate) fn reset(&mut self, white: &[bool]) {
        self.side.copy_from_slice(white);
        self.left.fill(0);
    }

    /// One step towards `white`: the codes for it in `out`, as scanout words. True while any
    /// pixel drives.
    pub(crate) fn step(&mut self, white: &[bool], hold: u32, out: &mut [u32]) -> bool {
        let n = self.n;
        if n == 0 {
            // The CPLD times each drive itself, from the change. A pixel changes at most once per
            // `lock` frames, so no change lands on a drive still running; one still owed goes out
            // when its lock ends. True while any pixel is locked or owed.
            let mut busy = false;
            for (((side, left), &want), o) in self
                .side
                .iter_mut()
                .zip(self.left.iter_mut())
                .zip(white)
                .zip(out.iter_mut())
            {
                if *left > 0 {
                    *left -= 1;
                } else if want != *side {
                    *side = want;
                    *left = i8::try_from(self.lock.min(120)).unwrap_or(0);
                }
                *o = if *side { PAPER } else { INK };
                busy |= *left > 0 || want != *side;
            }
            return busy;
        }
        let mut busy = false;
        for (((side, left), &want), o) in self
            .side
            .iter_mut()
            .zip(self.left.iter_mut())
            .zip(white)
            .zip(out.iter_mut())
        {
            if *left == 0 {
                if want != *side {
                    *side = want;
                    *left = if want { n } else { -n };
                }
            } else if (*left > 0) != want {
                // Turned back mid-drive: drive back what it had.
                let had = n - left.abs();
                *side = want;
                *left = if want { had } else { -had };
            }
            *o = match (*left).signum() {
                1 => PAPER,
                -1 => INK,
                _ => hold,
            };
            *left -= (*left).signum();
            busy |= *o != hold;
        }
        busy
    }
}

/// Luma to sides: ordered dither (the matrix is fixed to the panel, so a still grey is a still
/// mix), with hysteresis: a pixel changes side only once its luma is `margin` past its threshold,
/// so anti-aliased and animated edges do not toggle from frame to frame.
fn sides(luma: &[u8], width: usize, margin: u8, prev: &[bool], out: &mut [bool]) {
    let margin = i32::from(margin);
    for (i, ((&luma, &was), side)) in luma.iter().zip(prev).zip(out.iter_mut()).enumerate() {
        let threshold = i32::from(BAYER[(i / width) % 4][(i % width) % 4]) * 16 + 8;
        let luma = i32::from(luma);
        // Clamped so the rails always win: 0 is black and 255 white from either side.
        *side = if was {
            luma >= (threshold - margin).max(1)
        } else {
            luma >= (threshold + margin).min(255)
        };
    }
}

struct State {
    on: bool,
    live: bool,
    luma: Vec<u8>,
    white: Vec<bool>,
    fresh: bool,
}

struct E {
    kms: Mutex<Kms>,
    st: Mutex<State>,
    cv: Condvar,
    width: usize,
    height: usize,
    hold: u32,
    step: u32,
    /// N 0: how long the CPLD takes to finish the last change before the link may go off.
    settle: Duration,
    direct: bool,
    /// Luma a pixel must move past its dither threshold before it changes side.
    hyst: u8,
}

static E_: OnceLock<Arc<E>> = OnceLock::new();

pub(crate) fn start(card: &Path) {
    let card: PathBuf = card.to_owned();
    let spawned = std::thread::Builder::new()
        .name("EpdTern".into())
        .spawn(move || {
            if let Err(e) = run(&card) {
                log::warn("epd", format_args!("three-state drive stopped: {e}"));
            }
        });
    if let Err(e) = spawned {
        log::warn("epd", format_args!("no three-state thread: {e}"));
    }
}

fn open(card: &Path) -> std::io::Result<(Arc<E>, u8)> {
    let mut kms = Kms::open(card)?;
    // A kernel direct-drive switch left on would scan each frame once: never here.
    super::set_param(Path::new(super::PARAM), false).ok();
    let (width, height) = kms.size();
    let hold = env_u32("MARATHON_EPD_E_HOLD", 0xff, 0xff) * 0x0001_0101;
    let step = env_u32("MARATHON_EPD_E_STEP", 1, 60).max(1);
    let n = u8::try_from(env_u32("MARATHON_EPD_E_N", 0, 60)).unwrap_or(9);
    let white = vec![0x00FF_FFFF; width * height];
    kms.scene.write(&white, width);
    let fb = kms.scene.id;
    kms.modeset(fb)?;
    kms.hold.write(&vec![hold; width * height], width);
    let e = Arc::new(E {
        kms: Mutex::new(kms),
        st: Mutex::new(State {
            on: true,
            live: false,
            luma: vec![255; width * height],
            white: vec![true; width * height],
            fresh: false,
        }),
        cv: Condvar::new(),
        width,
        height,
        hold,
        step,
        settle: Duration::from_millis(u64::from(env_u32("MARATHON_EPD_E_SETTLE_MS", 600, 3000))),
        direct: n == 0,
        hyst: u8::try_from(env_u32("MARATHON_EPD_E_HYST", 24, 120)).unwrap_or(24),
    });
    E_.set(Arc::clone(&e)).ok();
    log::warn(
        "epd",
        format_args!("three-state drive, {width}x{height}, hold {hold:06x}, {n} steps of {step}"),
    );
    Ok((e, n))
}

fn run(card: &Path) -> std::io::Result<()> {
    let (e, n) = open(card)?;
    let (width, height, hold) = (e.width, e.height, e.hold);
    let lock = u8::try_from(env_u32("MARATHON_EPD_E_LOCK", 18, 120)).unwrap_or(18);
    let mut tern = Tern::new(width * height, n, lock);
    let mut words = vec![hold; width * height];
    let mut want = vec![true; width * height];
    let mut scene_want = vec![true; width * height];
    let mut idle = true;
    // N 0: a balanced clear (every pixel to black, then to white, then back to the scene) after
    // CLEAR_PIXELS changed pixels or CLEAR_EVERY of drive, whichever comes first.
    let mut changed: u64 = 0;
    let mut cleared = Instant::now();
    let mut clear: (u8, u32) = (0, 0);
    let phase = u32::from(lock) + 4;
    loop {
        {
            let mut st = e.st.lock().unwrap_or_else(PoisonError::into_inner);
            while !(st.live && (st.fresh || !idle)) {
                if st.live && st.fresh {
                    break;
                }
                st =
                    e.cv.wait_timeout(st, Duration::from_secs(1))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                if st.live && !st.on {
                    st.live = false;
                }
                if !st.live {
                    // A window ended or none is open: what the engine believes is stale.
                    tern.reset(&st.white);
                    idle = true;
                    changed = 0;
                    cleared = Instant::now();
                    clear = (0, 0);
                }
            }
            if st.fresh {
                changed += scene_want
                    .iter()
                    .zip(&st.white)
                    .filter(|(a, b)| a != b)
                    .count() as u64;
                scene_want.copy_from_slice(&st.white);
                st.fresh = false;
            }
        }
        if e.direct && clear.0 == 0 && (changed >= CLEAR_PIXELS || cleared.elapsed() >= CLEAR_EVERY)
        {
            log::warn(
                "epd",
                format_args!("balanced clear after {changed} changed pixels"),
            );
            clear = (1, phase);
            changed = 0;
        }
        match clear.0 {
            1 => want.fill(false),
            2 => want.fill(true),
            _ => want.copy_from_slice(&scene_want),
        }
        if clear.0 != 0 {
            clear.1 -= 1;
            if clear.1 == 0 {
                clear = if clear.0 == 1 { (2, phase) } else { (0, 0) };
                if clear.0 == 0 {
                    cleared = Instant::now();
                }
            }
        }
        let busy = tern.step(&want, e.hold, &mut words);
        let mut kms = e.kms.lock().unwrap_or_else(PoisonError::into_inner);
        let res = kms.show_words(&words);
        drop(kms);
        if let Err(err) = res {
            log::warn("epd", format_args!("three-state frame: {err}"));
        }
        for _ in 1..e.step {
            let mut kms = e.kms.lock().unwrap_or_else(PoisonError::into_inner);
            kms.wait_vblank().ok();
        }
        // The frame after the last drive is all hold (or, at N 0, the sides), and it stays.
        idle = !busy && clear.0 == 0;
    }
}

pub(crate) fn scene(rgba: &[u8], width: u32, height: u32) {
    let Some(e) = E_.get() else { return };
    let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else {
        return;
    };
    if w != e.width || h != e.height || rgba.len() < w * h * 4 {
        return;
    }
    let mut luma = Vec::with_capacity(w * h);
    scene_luma(rgba, w, h, &mut luma);
    let mut st = e.st.lock().unwrap_or_else(PoisonError::into_inner);
    let mut white = vec![false; w * h];
    sides(&luma, w, e.hyst, &st.white, &mut white);
    if st.live {
        if st.white != white {
            st.white = white;
            st.fresh = true;
            e.cv.notify_all();
        }
        st.luma = luma;
        return;
    }
    st.white = white;
    let on = st.on;
    st.luma.clone_from(&luma);
    drop(st);
    if on {
        let mut kms = e.kms.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(err) = kms.show_scene(&luma) {
            log::warn("epd", format_args!("scene: {err}"));
        }
    }
}

pub(crate) fn screen(on: bool) {
    let Some(e) = E_.get() else { return };
    let mut st = e.st.lock().unwrap_or_else(PoisonError::into_inner);
    if st.on == on {
        return;
    }
    st.on = on;
    if on {
        // The first frame after the link comes up is the one the CPLD takes: in a window, hold
        // (or at N 0 the scene's sides).
        st.live = live();
        st.fresh = st.live;
        let live = st.live;
        let luma = st.luma.clone();
        let sides: Vec<u32> = st
            .white
            .iter()
            .map(|&w| if w { PAPER } else { INK })
            .collect();
        drop(st);
        let mut kms = e.kms.lock().unwrap_or_else(PoisonError::into_inner);
        let res = if live && e.direct {
            // N 0: the scene's own sides from the first frame, so nothing is drawn twice.
            kms.show_words(&sides).and_then(|()| kms.active(true))
        } else if live {
            kms.show_hold().and_then(|()| kms.active(true))
        } else {
            kms.active(true).and_then(|()| kms.show_scene(&luma))
        };
        if let Err(err) = res {
            log::warn("epd", format_args!("screen on: {err}"));
        }
        log::warn(
            "epd",
            format_args!(
                "screen on, three-state {}",
                if live { "live" } else { "off" }
            ),
        );
    } else {
        let live = st.live;
        st.live = false;
        drop(st);
        let mut kms = e.kms.lock().unwrap_or_else(PoisonError::into_inner);
        let res = if live && e.direct {
            // The last frame stays: any change now would start a drive the blank cuts short.
            drop(kms);
            std::thread::sleep(e.settle);
            e.kms
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .active(false)
        } else if live {
            kms.show_hold()
                .and_then(|()| kms.wait_vblank())
                .and_then(|()| kms.active(false))
        } else {
            kms.active(false)
        };
        if let Err(err) = res {
            log::warn("epd", format_args!("screen off: {err}"));
        }
    }
    e.cv.notify_all();
}

#[cfg(test)]
#[allow(clippy::panic, reason = "tests")]
mod tests {
    use super::*;

    const H: u32 = 0x80_8080;

    #[test]
    fn a_change_drives_n_steps_then_holds() {
        let mut t = Tern::new(2, 3, 0);
        t.reset(&[true, true]);
        let mut out = [0; 2];
        let want = [false, true];
        for _ in 0..3 {
            assert!(t.step(&want, H, &mut out));
            assert_eq!(out, [INK, H]);
        }
        assert!(!t.step(&want, H, &mut out));
        assert_eq!(out, [H, H]);
    }

    #[test]
    fn a_reversal_drives_back_what_it_had() {
        let mut t = Tern::new(1, 9, 0);
        t.reset(&[true]);
        let mut out = [0; 1];
        for _ in 0..4 {
            t.step(&[false], H, &mut out);
            assert_eq!(out, [INK]);
        }
        let mut back = 0;
        while t.step(&[true], H, &mut out) {
            assert_eq!(out, [PAPER]);
            back += 1;
        }
        assert_eq!(back, 4);
        assert_eq!(out, [H]);
    }

    #[test]
    fn at_n_zero_a_pixel_holds_each_value_for_its_lock() {
        let mut t = Tern::new(1, 0, 2);
        let mut out = [0; 1];
        assert!(t.step(&[false], H, &mut out));
        assert_eq!(out, [INK]);
        // Back to white at once: still ink until the lock ends, then white.
        assert!(t.step(&[true], H, &mut out));
        assert_eq!(out, [INK]);
        assert!(t.step(&[true], H, &mut out));
        assert_eq!(out, [INK]);
        assert!(t.step(&[true], H, &mut out));
        assert_eq!(out, [PAPER]);
        t.step(&[true], H, &mut out);
        assert!(!t.step(&[true], H, &mut out));
        assert_eq!(out, [PAPER]);
    }

    #[test]
    fn rails_dither_to_rails() {
        let mut o = [false; 16];
        sides(&[255; 16], 4, 24, &[false; 16], &mut o);
        assert!(o.iter().all(|&b| b));
        sides(&[0; 16], 4, 24, &[true; 16], &mut o);
        assert!(o.iter().all(|&b| !b));
    }

    #[test]
    fn an_edge_near_its_threshold_keeps_its_side() {
        // Pixel 0 of the matrix has threshold 8.
        let mut o = [false; 1];
        sides(&[20], 1, 24, &[false], &mut o);
        assert!(!o[0], "black stays black until 8 + 24");
        sides(&[0], 1, 24, &[true], &mut o);
        assert!(!o[0], "black luma always goes black");
        sides(&[5], 1, 24, &[true], &mut o);
        assert!(o[0], "white stays white near the threshold");
        sides(&[40], 1, 24, &[false], &mut o);
        assert!(o[0]);
        sides(&[200], 1, 24, &[true], &mut o);
        assert!(o[0]);
    }
}
