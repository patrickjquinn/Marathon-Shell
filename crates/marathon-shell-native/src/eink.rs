//! The e-paper panel's waveform ladder: `marathon_eink`'s policy on a thread
//! of its own, fed by the shell's input filter, the on-screen keyboard and
//! the scene graph's frames, writing the panel driver's interim sysfs ABI
//! (`refresh_mode`, `full_refresh`). udev/70-marathon-shell.rules lets the
//! video group write them. A mode write is a two-byte I2C transfer, so it
//! goes out within the frame that asked for it.

use std::fs::{self, File, OpenOptions};
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use marathon_eink::{Action, Input, Policy, Tuning, Waveform};

use crate::log;

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "marathon::eink"]
    extern "Rust" {
        /// A finger or button went down at `x`, `y` (device pixels).
        fn press(x: f32, y: f32);
        fn motion(x: f32, y: f32);
        fn release();
        fn scroll();
        /// A key was typed, on a keyboard or the on-screen one.
        fn key();
        /// The refresh key: clear the panel's ghosts.
        fn refresh();
        /// Render thread, before a frame: in `fast`, waits until the last
        /// frame is a pacing period old, so content changes no faster than
        /// the waveform finishes them.
        fn pace();
        /// Render thread, after a frame was presented.
        fn frame();
        /// GUI thread: how long the next frame waits, in ms, for the scene
        /// to settle after a wake or an unlock.
        fn held_ms() -> u32;
        /// Whether the panel has a waveform policy.
        fn active() -> bool;
        /// GUI thread: a client redrew `share` (0 to 1) of the screen.
        fn damage(share: f32);
    }
}

enum Msg {
    Input(Input),
    Resting(Waveform),
    AutoClear(bool),
    /// The display is up for the sleep screen, which the policy, with the
    /// screen off, leaves alone.
    ClearAsleep,
}

struct Engine {
    tx: Sender<Msg>,
    pace: Duration,
    /// Off unless set: every frame, in every waveform, stays this long.
    hold: Duration,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();
/// The panel is in `fast`, from any thread.
static FAST: AtomicBool = AtomicBool::new(false);
/// When the last frame began, while pacing.
static LAST_FRAME: Mutex<Option<Instant>> = Mutex::new(None);
/// When the last frame was presented.
static PRESENTED: Mutex<Option<Instant>> = Mutex::new(None);
/// The panel's thermistor, readable while the display is up.
static THERMISTOR: OnceLock<PathBuf> = OnceLock::new();
/// Its last reading in °C; `i32::MIN` before the first.
static CELSIUS: AtomicI32 = AtomicI32::new(i32::MIN);

fn env_parse<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

fn env_ms(name: &str, default: u64) -> Duration {
    Duration::from_millis(
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default),
    )
}

/// The driver's attributes, on whichever device has both.
struct Panel {
    mode: File,
    clear: File,
}

impl Panel {
    fn find(root: &Path) -> Option<Self> {
        let dir = fs::read_dir(root)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|d| d.join("refresh_mode").exists() && d.join("full_refresh").exists())?;
        let open = |name: &str| {
            OpenOptions::new()
                .write(true)
                .open(dir.join(name))
                .map_err(|e| log::warn("eink", format_args!("{}/{name}: {e}", dir.display())))
                .ok()
        };
        let panel = Self {
            mode: open("refresh_mode")?,
            clear: open("full_refresh")?,
        };
        THERMISTOR.set(dir.join("temperature")).ok();
        log::warn(
            "eink",
            format_args!("refresh controls at {}", dir.display()),
        );
        Some(panel)
    }

    fn apply(&self, action: Action) {
        let (file, text, what) = match action {
            Action::Waveform(w) => (&self.mode, format!("{}\n", w.name()), "refresh_mode"),
            Action::Clear => (&self.clear, "1\n".to_owned(), "full_refresh"),
        };
        if let Err(e) = file.write_at(text.as_bytes(), 0) {
            log::warn("eink", format_args!("{what}: {e}"));
        }
    }
}

fn run(panel: &Panel, rx: &Receiver<Msg>, mut policy: Policy) {
    loop {
        let now = Instant::now();
        for action in policy.poll(now) {
            panel.apply(action);
            if let Action::Waveform(w) = action {
                FAST.store(w == Waveform::Fast, Ordering::Relaxed);
                crate::display::panel_waveform(w);
            }
        }
        let msg = match policy.deadline(now) {
            Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(msg) => Some(msg),
                Err(_) => return,
            },
        };
        for msg in msg.into_iter().chain(rx.try_iter()) {
            match msg {
                Msg::Input(input) => policy.handle(input, Instant::now()),
                Msg::Resting(w) => {
                    policy.set_resting(w);
                }
                Msg::AutoClear(on) => policy.set_auto_clear(on),
                Msg::ClearAsleep => panel.apply(Action::Clear),
            }
        }
    }
}

/// Starts the policy on the panel under `root` (/sys/bus/i2c/devices);
/// false when no panel has the refresh controls.
pub(crate) fn start(root: &Path) -> bool {
    let Some(panel) = Panel::find(root) else {
        log::warn("eink", "no refresh controls: rendering policy only");
        return false;
    };
    // The two numbers a camera on the panel has to settle.
    let tuning = Tuning {
        settle: env_ms("MARATHON_EINK_SETTLE_MS", 350),
        idle_clear: Duration::from_millis(crate::device::VALUES.eink_idle_clear_ms()),
        ..Tuning::default()
    };
    let (tx, rx) = mpsc::channel();
    let policy = Policy::new(tuning, Waveform::Quality);
    let spawned = std::thread::Builder::new()
        .name("Eink".into())
        .spawn(move || run(&panel, &rx, policy));
    if let Err(e) = spawned {
        log::warn("eink", format_args!("no policy thread: {e}"));
        return false;
    }
    ENGINE
        .set(Engine {
            tx,
            pace: env_ms("MARATHON_EINK_PACE_MS", 50),
            hold: marathon_eink::frame_period(
                env_parse("MARATHON_EINK_MIN_FRAME_VBLANKS").unwrap_or(0),
                env_parse("MARATHON_OUTPUT_HZ").unwrap_or(60.0),
            ),
        })
        .is_ok()
}

fn send(msg: Msg) {
    if let Some(engine) = ENGINE.get() {
        engine.tx.send(msg).ok();
    }
}

fn input(input: Input) {
    send(Msg::Input(input));
}

pub(crate) fn set_resting(w: Waveform) {
    send(Msg::Resting(w));
}

pub(crate) fn set_auto_clear(on: bool) {
    send(Msg::AutoClear(on));
}

pub(crate) fn screen(on: bool) {
    input(Input::Screen { on });
    if on {
        hold(WAKE_HOLD);
    }
    crate::epd::screen(on);
}

/// Most of the screen changed at once: cleared once it rests.
pub(crate) fn replaced() {
    input(Input::Replaced);
    crate::epd::replaced();
}

/// The lock screen went away.
pub(crate) fn unlocked() {
    input(Input::Unlocked);
    crate::epd::replaced();
    hold(UNLOCK_HOLD);
}

pub(crate) fn refresh() {
    input(Input::Clear);
}

/// The sleep screen is drawn: clear it onto the panel, which keeps it.
pub(crate) fn sleep() {
    input(Input::Sleep);
}

/// Clears the sleep screen's ghosts while the display is up to update it.
pub(crate) fn clear_asleep() {
    send(Msg::ClearAsleep);
}

fn press(x: f32, y: f32) {
    input(Input::Press { x, y });
    crate::epd::input();
}

fn motion(x: f32, y: f32) {
    input(Input::Move { x, y });
}

fn release() {
    input(Input::Release);
}

fn scroll() {
    input(Input::Scroll);
}

fn key() {
    input(Input::Key);
    crate::epd::input();
}

fn active() -> bool {
    ENGINE.get().is_some()
}

fn damage(share: f32) {
    input(Input::Damage { share });
}

fn frame() {
    *PRESENTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    input(Input::Frame);
}

// The panel draws a wake or an unlock once it has settled, not each step
// on the way (measured on the MP01: 4 frames over 0.3 s, 8 over 0.55 s).
const WAKE_HOLD: Duration = Duration::from_millis(450);
const UNLOCK_HOLD: Duration = Duration::from_millis(700);

static HOLD: Mutex<Option<Instant>> = Mutex::new(None);

fn hold(span: Duration) {
    if ENGINE.get().is_some() {
        let until = Instant::now() + span;
        let mut held = HOLD.lock().unwrap_or_else(PoisonError::into_inner);
        *held = (*held).max(Some(until));
    }
}

fn held_ms() -> u32 {
    let held = *HOLD.lock().unwrap_or_else(PoisonError::into_inner);
    held.map_or(0, |until| {
        u32::try_from(until.saturating_duration_since(Instant::now()).as_millis())
            .unwrap_or(u32::MAX)
    })
}

/// The panel's temperature: read while the display is up, else the last
/// reading.
pub(crate) fn temperature() -> Option<i32> {
    let read = THERMISTOR
        .get()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| text.trim().parse().ok());
    if let Some(celsius) = read {
        CELSIUS.store(celsius, Ordering::Relaxed);
    }
    Some(CELSIUS.load(Ordering::Relaxed)).filter(|c| *c != i32::MIN)
}

pub(crate) fn presented() -> Option<Instant> {
    *PRESENTED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pace() {
    let Some(engine) = ENGINE.get() else { return };
    let period = if engine.hold.is_zero() {
        if FAST.load(Ordering::Relaxed) {
            engine.pace
        } else {
            Duration::ZERO
        }
    } else {
        engine.hold
    };
    let mut last = LAST_FRAME.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(prev) = *last {
        std::thread::sleep(marathon_eink::pace(prev.elapsed(), period));
    }
    *last = Some(Instant::now());
}
