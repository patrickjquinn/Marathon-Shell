//! The TCON loop, on a thread of its own at real-time priority and never on the GUI thread. While
//! the panel has work it wakes on every vblank, accounts for the frame the panel just scanned,
//! and commits the next one; idle, it sleeps on its message channel and sends nothing (0 Hz).
//!
//! - **Exactly-once accounting**: behind a scanner that drives whatever it re-scans (the stock
//!   CPLD, `rescans`), a vblank at which no new frame went on screen drove the last one again,
//!   so the engine re-applies that frame ([`Tcon::redrive`]). Behind the link v2 bridge a
//!   re-scan is refused and changes nothing.
//! - **Temperature**: read at wake and every [`TEMP_EVERY`]; with no reading or too cold
//!   ([`crate::temp::select`]), in-flight work finishes and the panel goes back to its stock
//!   waveforms ([`Panel::stock`]).
//! - **Ghosts**: [`crate::ghost`]'s clears are passes through white, applied by overriding the
//!   target of the tiles concerned until they reach it.
//! - **Doze**: [`Msg::Doze`] finishes transitions, drains, then turns the link off
//!   ([`crate::sched`]).

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::engine::{drive_len, target, CpuEngine, Params, Stats, CLASS_MONO};
use crate::ghost::{Clear, Ghost, GhostConfig};
use crate::sched::{Action, Scheduler};
use crate::temp::{self, Band, Thermometer};
use crate::waveform::{EngineWaveform, Lut};

/// Tile side, as in `tiles.comp`.
pub const TILE: usize = 16;
pub const TEMP_EVERY: Duration = Duration::from_secs(60);

/// From the GUI thread to the loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// New content, one [`crate::engine::target`] byte per pixel.
    Target(Vec<u8>),
    /// A finger or key went down: wake before the content changes.
    Input,
    AllowGrey(bool),
    /// A run of fast drive (scroll, fling, video) starts or ends.
    FastRun,
    /// Most of the screen changed at once.
    Replaced,
    /// The display is going off.
    Doze,
}

pub struct Vblank {
    /// The last commit went on screen at this vblank.
    pub latched: bool,
}

/// The display side: a CRTC whose scanout the panel's scanner reads.
pub trait Panel {
    type Frame;
    /// Blocks until the next vblank.
    fn vblank(&mut self) -> io::Result<Vblank>;
    /// Queues `frame` for the next vblank.
    fn commit(&mut self, frame: Self::Frame) -> io::Result<()>;
    /// Turns the link (CRTC) on or off.
    fn link(&mut self, on: bool) -> io::Result<()>;
    /// Hands the panel to its stock waveforms, or takes it back for direct drive.
    fn stock(&mut self, on: bool) -> io::Result<()>;
}

/// The engine side: [`CpuTcon`], or the GPU.
pub trait Tcon {
    type Frame;
    /// How many ticks late [`tick`](Self::tick)'s stats are.
    const LATE: u64;
    fn tick(&mut self, target: &[u8], p: &Params) -> io::Result<(Self::Frame, Option<Stats>)>;
    /// A frame that drives nothing.
    fn hold(&mut self) -> Self::Frame;
    /// The panel drove the last tick's frame again, or with `before_last` the one before it.
    fn redrive(&mut self, p: &Params, before_last: bool);
}

pub struct CpuTcon {
    pub engine: CpuEngine,
    lut: Lut,
    drive: Vec<u8>,
    prev: Vec<u8>,
}

impl CpuTcon {
    pub fn new(engine: CpuEngine, lut: Lut) -> Self {
        let n = drive_len(engine.width, engine.height);
        Self {
            engine,
            lut,
            drive: vec![0; n],
            prev: vec![0; n],
        }
    }
}

impl Tcon for CpuTcon {
    type Frame = Vec<u8>;
    const LATE: u64 = 0;

    fn tick(&mut self, target: &[u8], p: &Params) -> io::Result<(Vec<u8>, Option<Stats>)> {
        std::mem::swap(&mut self.prev, &mut self.drive);
        let s = self.engine.tick(target, p, &self.lut, &mut self.drive);
        Ok((self.drive.clone(), Some(s)))
    }

    fn hold(&mut self) -> Vec<u8> {
        vec![0; self.drive.len()]
    }

    fn redrive(&mut self, p: &Params, before_last: bool) {
        let d = if before_last { &self.prev } else { &self.drive };
        self.engine.redrive(d, p, &self.lut);
    }
}

/// What a [`GpuTcon`] hands the panel.
#[cfg(feature = "gles")]
pub enum GpuFrame {
    /// Zero-copy: scanout image `slot`, written once `fence` signals.
    Scanout {
        slot: usize,
        fence: crate::gpu::Fence,
    },
    /// The readback fallback, and hold frames: XRGB8888 words for a CPU-mapped buffer.
    Words(Vec<u32>),
}

/// The GPU engine, on the zero-copy path or (`zero_copy` false) the readback fallback.
#[cfg(feature = "gles")]
pub struct GpuTcon {
    pub engine: crate::gpu::GpuEngine,
    pub zero_copy: bool,
    format: crate::link::Format,
    seq: crate::link::Sequencer,
    slots: usize,
    slot: usize,
    drive: Vec<u8>,
}

#[cfg(feature = "gles")]
impl GpuTcon {
    /// `slots` scanout images in `format`, written in turn.
    pub fn new(
        mut engine: crate::gpu::GpuEngine,
        format: crate::link::Format,
        slots: usize,
        zero_copy: bool,
    ) -> Result<Self, crate::gpu::GpuError> {
        engine.set_scanout(slots, format)?;
        let n = drive_len(engine.width, engine.height);
        Ok(Self {
            engine,
            zero_copy,
            format,
            seq: crate::link::Sequencer::default(),
            slots,
            slot: 0,
            drive: vec![0; n],
        })
    }

    fn words(&self, h: &crate::link::Header) -> Vec<u32> {
        use crate::link::{expand_eco, pack_frame, to_xrgb8888, Format, FRAME_BYTES};
        let mut out = vec![0; self.engine.width * self.engine.height];
        match self.format {
            Format::Link => {
                let mut wire = vec![0; FRAME_BYTES];
                pack_frame(h, &self.drive, &mut wire);
                to_xrgb8888(&wire, &mut out);
            }
            Format::Eco(m) => expand_eco(&self.drive, m, &mut out),
        }
        out
    }
}

#[cfg(feature = "gles")]
impl Tcon for GpuTcon {
    type Frame = GpuFrame;
    const LATE: u64 = 1;

    fn tick(&mut self, target: &[u8], p: &Params) -> io::Result<(GpuFrame, Option<Stats>)> {
        // Rows driven are known a tick late: the window covers the panel.
        let last = u32::try_from(self.engine.height - 1).unwrap_or(u32::MAX);
        let h = self.seq.drive(Some((0, last)));
        if !self.zero_copy {
            let s = self.engine.tick(target, p, &mut self.drive);
            return Ok((GpuFrame::Words(self.words(&h)), Some(s)));
        }
        self.slot = (self.slot + 1) % self.slots;
        let (fence, stats) = self
            .engine
            .submit(target, p, self.slot, &h)
            .map_err(io::Error::other)?;
        let slot = self.slot;
        Ok((GpuFrame::Scanout { slot, fence }, stats))
    }

    fn hold(&mut self) -> GpuFrame {
        self.drive.fill(0);
        let h = self.seq.drain();
        GpuFrame::Words(self.words(&h))
    }

    fn redrive(&mut self, p: &Params, before_last: bool) {
        self.engine.redrive(p, before_last);
    }
}

/// Which frames are where: the tick each commit carried (`None`: a hold frame).
#[derive(Debug, Default)]
struct Ledger {
    pending: bool,
    last: Option<u64>,
    before: Option<u64>,
}

impl Ledger {
    fn committed(&mut self, tick: Option<u64>) {
        self.before = self.last;
        self.last = tick;
        self.pending = true;
    }

    /// A vblank: if the panel drove a tick's frame again, whether that was the one before the
    /// last tick (`ticks` ticks so far).
    fn vblank(&mut self, latched: bool, ticks: u64) -> Option<bool> {
        if latched {
            self.pending = false;
            return None;
        }
        let shown = if self.pending { self.before } else { self.last }?;
        Some(shown + 1 != ticks)
    }
}

pub struct Config {
    pub width: usize,
    pub height: usize,
    /// The fast path's waveform, one band per [`Band`] ([`crate::waveform::Waveform::fast`]).
    pub wf: EngineWaveform,
    pub bands: Vec<Band>,
    /// The scanner drives a frame it scans again (the stock CPLD); the bridge refuses it.
    pub rescans: bool,
    pub hold_off: u64,
    pub period: Duration,
    pub ghost: GhostConfig,
}

pub struct Drive<P, T> {
    pub panel: P,
    pub tcon: T,
    cfg: Config,
    sched: Scheduler,
    ledger: Ledger,
    ghost: Ghost,
    thermo: Box<dyn Thermometer + Send>,
    band: Option<usize>,
    temp_at: Instant,
    stock: bool,
    allow_grey: bool,
    content: Vec<u8>,
    target: Vec<u8>,
    flash: Vec<bool>,
    flash_from: Option<u64>,
    ticks: u64,
    epoch: Instant,
}

impl<P: Panel, T: Tcon<Frame = P::Frame>> Drive<P, T> {
    /// `content`: what the panel shows now, settled.
    pub fn new(
        panel: P,
        tcon: T,
        cfg: Config,
        thermo: Box<dyn Thermometer + Send>,
        content: Vec<u8>,
    ) -> Self {
        let tiles = cfg.width / TILE * cfg.height.div_ceil(TILE);
        Self {
            panel,
            tcon,
            sched: Scheduler::new(cfg.hold_off),
            ledger: Ledger::default(),
            ghost: Ghost::new(cfg.ghost, tiles),
            thermo,
            band: None,
            temp_at: Instant::now(),
            stock: false,
            allow_grey: true,
            target: content.clone(),
            content,
            flash: vec![false; tiles],
            flash_from: None,
            ticks: 0,
            epoch: Instant::now(),
            cfg,
        }
    }

    fn now(&self) -> u64 {
        let p = self.cfg.period.as_nanos().max(1);
        u64::try_from(self.epoch.elapsed().as_nanos() / p).unwrap_or(u64::MAX)
    }

    fn params(&self) -> Params {
        Params {
            allow_grey: self.allow_grey,
            ..Params::new(&self.cfg.wf, self.band.unwrap_or(0))
        }
    }

    /// Runs until `rx` disconnects while idle.
    pub fn run(&mut self, rx: &Receiver<Msg>) -> io::Result<()> {
        self.read_temp()?;
        loop {
            if self.sched.running() {
                let vb = self.panel.vblank()?;
                if self.cfg.rescans {
                    if let Some(before_last) = self.ledger.vblank(vb.latched, self.ticks) {
                        self.tcon.redrive(&self.params(), before_last);
                    }
                } else if vb.latched {
                    self.ledger.pending = false;
                }
            } else {
                // Not waiting for vblanks: whatever was queued has gone on screen.
                self.ledger.pending = false;
                let msg = match self.sched.deadline() {
                    Some(at) => {
                        let frames = u32::try_from(at.saturating_sub(self.now())).unwrap_or(0);
                        match rx.recv_timeout(self.cfg.period * frames) {
                            Ok(m) => Some(m),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => return Ok(()),
                        }
                    }
                    None => match rx.recv() {
                        Ok(m) => Some(m),
                        Err(_) => return Ok(()),
                    },
                };
                if let Some(m) = msg {
                    self.handle(m)?;
                }
            }
            for m in rx.try_iter() {
                self.handle(m)?;
            }
            if self.ledger.pending && self.sched.running() {
                // The last commit has not gone on screen: nothing new can be queued yet.
                continue;
            }
            let action = self.sched.vblank(self.now());
            self.act(action)?;
        }
    }

    fn handle(&mut self, m: Msg) -> io::Result<()> {
        let now = self.now();
        match m {
            Msg::Target(t) => {
                assert_eq!(t.len(), self.content.len());
                let w = self.cfg.width;
                let tiles_x = w / TILE;
                let mut changed = vec![false; self.flash.len()];
                for (i, (a, b)) in self.content.iter().zip(&t).enumerate() {
                    if a != b {
                        changed[i / w / TILE * tiles_x + i % w / TILE] = true;
                    }
                }
                self.ghost
                    .changed((0..changed.len()).filter(|&i| changed[i]));
                self.content = t;
                self.retarget();
                self.damage(now)?;
            }
            Msg::Input => {
                if self.stock {
                    self.read_temp()?;
                }
                if !self.stock && self.sched.input(now) {
                    self.panel.link(true)?;
                    self.read_temp()?;
                }
            }
            Msg::AllowGrey(on) => {
                self.allow_grey = on;
                self.damage(now)?;
            }
            Msg::FastRun => {
                if let Some(c) = self.ghost.fast_run() {
                    self.clear(&c, now)?;
                }
            }
            Msg::Replaced => {
                if let Some(c) = self.ghost.replaced() {
                    self.clear(&c, now)?;
                }
            }
            Msg::Doze => self.sched.doze(),
        }
        Ok(())
    }

    fn damage(&mut self, now: u64) -> io::Result<()> {
        if !self.stock && self.sched.damage(now) {
            self.panel.link(true)?;
        }
        Ok(())
    }

    fn clear(&mut self, c: &Clear, now: u64) -> io::Result<()> {
        match c {
            Clear::Full => self.flash.fill(true),
            Clear::Tiles(t) => t.iter().for_each(|&i| self.flash[i] = true),
        }
        self.flash_from = Some(self.ticks);
        self.retarget();
        self.damage(now)
    }

    /// The engine's target: the content, with flashed tiles white.
    fn retarget(&mut self) {
        self.target.copy_from_slice(&self.content);
        let (w, h) = (self.cfg.width, self.cfg.height);
        let tiles_x = w / TILE;
        let white = target(15, true, CLASS_MONO);
        for (t, _) in self.flash.iter().enumerate().filter(|(_, &f)| f) {
            let (x0, y0) = (t % tiles_x * TILE, t / tiles_x * TILE);
            for y in y0..(y0 + TILE).min(h) {
                self.target[y * w + x0..y * w + x0 + TILE].fill(white);
            }
        }
    }

    fn act(&mut self, action: Action) -> io::Result<()> {
        match action {
            Action::Tick {
                quiet_bonus,
                freeze,
            } => {
                let p = Params {
                    quiet_bonus,
                    freeze,
                    ..self.params()
                };
                let (frame, stats) = self.tcon.tick(&self.target, &p)?;
                self.panel.commit(frame)?;
                self.ledger.committed(Some(self.ticks));
                self.ticks += 1;
                if let Some(s) = stats {
                    let of = self.ticks - 1 - T::LATE.min(self.ticks - 1);
                    if self.flash_from.is_some_and(|f| of >= f) && s.active == 0 {
                        self.flash_from = None;
                        self.flash.fill(false);
                        self.retarget();
                        self.damage(self.now())?;
                    }
                    self.sched.ticked(&s, self.allow_grey);
                }
                if self.temp_at.elapsed() >= TEMP_EVERY {
                    self.read_temp()?;
                }
            }
            Action::Drain => {
                let hold = self.tcon.hold();
                self.panel.commit(hold)?;
                self.ledger.committed(None);
                if let Some(c) = self.ghost.idle() {
                    self.clear(&c, self.now())?;
                }
            }
            Action::LinkOff => {
                self.panel.link(false)?;
                if self.band.is_none() && !self.stock {
                    self.stock = true;
                    self.panel.stock(true)?;
                }
            }
            Action::Sleep => {}
        }
        Ok(())
    }

    /// Picks the band; out of range, finishes what is in flight and hands over to stock.
    fn read_temp(&mut self) -> io::Result<()> {
        self.temp_at = Instant::now();
        self.band = temp::select(&self.cfg.bands, self.thermo.celsius());
        if self.band.is_none() && !self.stock {
            if self.sched.running() {
                self.sched.doze();
            } else {
                self.stock = true;
                self.panel.stock(true)?;
            }
        } else if self.band.is_some() && self.stock {
            self.stock = false;
            self.panel.stock(false)?;
            self.damage(self.now())?;
        }
        Ok(())
    }
}

/// The calling thread under `SCHED_FIFO` at `priority`, like the compositor's render thread
/// (`docs/RT_SCHEDULING.md`).
pub fn set_fifo(priority: i32) -> io::Result<()> {
    // SAFETY: sched_param is plain integers (musl pads it with private fields), so all zeroes is
    // a valid value.
    let mut param: libc::sched_param = unsafe { std::mem::zeroed() };
    param.sched_priority = priority;
    // SAFETY: the calling thread's own handle and a parameter it outlives.
    let e = unsafe {
        libc::pthread_setschedparam(
            libc::pthread_self(),
            libc::SCHED_FIFO | libc::SCHED_RESET_ON_FORK,
            &raw const param,
        )
    };
    if e == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(e))
    }
}

/// Starts the loop on its own thread at `SCHED_FIFO` `priority`. `make` builds it there, since a
/// GL context belongs to the thread that made it. Returns the thread and whether real-time
/// scheduling was granted; without it the loop still runs, under `SCHED_OTHER`.
pub fn spawn<P, T, F>(
    priority: i32,
    rx: Receiver<Msg>,
    make: F,
) -> io::Result<(JoinHandle<io::Result<()>>, io::Result<()>)>
where
    P: Panel,
    T: Tcon<Frame = P::Frame>,
    F: FnOnce() -> io::Result<Drive<P, T>> + Send + 'static,
{
    let (tx, rt) = mpsc::sync_channel(1);
    let thread = std::thread::Builder::new()
        .name("EpdTcon".into())
        .spawn(move || {
            tx.send(set_fifo(priority)).ok();
            make()?.run(&rx)
        })?;
    let rt = rt
        .recv()
        .unwrap_or_else(|_| Err(io::Error::other("tcon thread exited")));
    Ok((thread, rt))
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
    use crate::engine::{level, CLASS_AUTO};
    use crate::temp::BANDS;
    use crate::waveform::Waveform;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Ev {
        Commit(Vec<u8>),
        Link(bool),
        Stock(bool),
    }

    #[derive(Default)]
    struct Fake {
        log: Vec<Ev>,
        /// Vblanks (counted from 0) at which the last commit does not go on screen.
        missed: Vec<u64>,
        vblanks: u64,
        /// Sends a message from the GUI thread's side at this vblank.
        send_at: Option<(u64, mpsc::Sender<Msg>, Msg)>,
    }

    impl Panel for Fake {
        type Frame = Vec<u8>;
        fn vblank(&mut self) -> io::Result<Vblank> {
            let n = self.vblanks;
            self.vblanks += 1;
            if self.send_at.as_ref().is_some_and(|(at, _, _)| *at == n) {
                if let Some((_, tx, m)) = self.send_at.take() {
                    tx.send(m).ok();
                }
            }
            Ok(Vblank {
                latched: !self.missed.contains(&n),
            })
        }
        fn commit(&mut self, frame: Vec<u8>) -> io::Result<()> {
            self.log.push(Ev::Commit(frame));
            Ok(())
        }
        fn link(&mut self, on: bool) -> io::Result<()> {
            self.log.push(Ev::Link(on));
            Ok(())
        }
        fn stock(&mut self, on: bool) -> io::Result<()> {
            self.log.push(Ev::Stock(on));
            Ok(())
        }
    }

    struct Fixed(Option<i32>);
    impl Thermometer for Fixed {
        fn celsius(&mut self) -> Option<i32> {
            self.0
        }
    }

    const W: usize = 32;
    const H: usize = 16;

    fn drive(celsius: Option<i32>, rescans: bool, ghost: GhostConfig) -> Drive<Fake, CpuTcon> {
        let grey = &Waveform::reference().tables[1];
        let wf = EngineWaveform::new(&Waveform::fast(&BANDS, grey), 0, 1);
        let p = Params::new(&wf, 2);
        let mut e = CpuEngine::new(W, H, 15, &p);
        e.threads = 1;
        let tcon = CpuTcon::new(e, wf.lut.clone());
        let cfg = Config {
            width: W,
            height: H,
            wf,
            bands: BANDS.to_vec(),
            rescans,
            hold_off: 1_000_000,
            period: Duration::from_micros(10),
            ghost,
        };
        Drive::new(
            Fake::default(),
            tcon,
            cfg,
            Box::new(Fixed(celsius)),
            vec![target(15, true, CLASS_AUTO); W * H],
        )
    }

    fn no_ghost() -> GhostConfig {
        GhostConfig {
            white_wrap: false,
            tile_budget: 0,
            clear_every: 0,
        }
    }

    /// Codes the pixel got, frame by frame, from the committed frames.
    fn codes(log: &[Ev], px: usize) -> Vec<u8> {
        log.iter()
            .filter_map(|e| match e {
                Ev::Commit(f) => Some((f[px / 4] >> (6 - 2 * (px % 4))) & 3),
                _ => None,
            })
            .collect()
    }

    fn blacks(codes: &[u8]) -> usize {
        codes.iter().map(|&c| usize::from(c == 1)).sum()
    }

    fn run(d: &mut Drive<Fake, CpuTcon>, msgs: Vec<Msg>) {
        let (tx, rx) = mpsc::channel();
        for m in msgs {
            tx.send(m).unwrap_or_else(|e| panic!("{e}"));
        }
        drop(tx);
        d.run(&rx).unwrap_or_else(|e| panic!("{e}"));
    }

    fn black_at(px: usize) -> Vec<u8> {
        let mut t = vec![target(15, true, CLASS_AUTO); W * H];
        t[px] = target(0, false, CLASS_MONO);
        t
    }

    #[test]
    fn drives_a_change_then_drains_and_sleeps() {
        let mut d = drive(Some(21), true, no_ghost());
        run(&mut d, vec![Msg::Target(black_at(37))]);
        assert_eq!(d.panel.log[0], Ev::Link(true));
        // 12 frames at 21 degC, one idle tick, the drain: nothing more until new input.
        let c = codes(&d.panel.log, 37);
        assert_eq!(c, [vec![1; 12], vec![0, 0]].concat());
        assert_eq!(codes(&d.panel.log, 36), vec![0; 14]);
        assert_eq!(level(d.tcon.engine.state[37]), 0);
    }

    #[test]
    fn colder_bands_drive_longer_and_no_reading_means_stock() {
        let mut d = drive(Some(8), true, no_ghost());
        run(&mut d, vec![Msg::Target(black_at(3))]);
        assert_eq!(blacks(&codes(&d.panel.log, 3)), 16);
        let mut d = drive(None, true, no_ghost());
        run(&mut d, vec![Msg::Input, Msg::Target(black_at(3))]);
        assert_eq!(d.panel.log, vec![Ev::Stock(true)]);
        let mut d = drive(Some(2), true, no_ghost());
        run(&mut d, vec![Msg::Target(black_at(3))]);
        assert_eq!(d.panel.log, vec![Ev::Stock(true)]);
    }

    #[test]
    fn a_missed_vblank_is_accounted_where_the_scanner_rescans() {
        // Vblank 3: the fourth commit is late, so the panel drives the third frame again. The
        // engine counts it, and the pixel gets 12 frames of ink, not 13.
        let mut d = drive(Some(21), true, no_ghost());
        d.panel.missed = vec![3];
        run(&mut d, vec![Msg::Target(black_at(5))]);
        let c = codes(&d.panel.log, 5);
        assert_eq!(blacks(&c), 11);
        assert_eq!(d.tcon.engine.dc[5], 0);
        assert_eq!(level(d.tcon.engine.state[5]), 0);
        // The bridge refuses the re-scan: all 12 frames are committed.
        let mut d = drive(Some(21), false, no_ghost());
        d.panel.missed = vec![3];
        run(&mut d, vec![Msg::Target(black_at(5))]);
        assert_eq!(blacks(&codes(&d.panel.log, 5)), 12);
    }

    #[test]
    fn a_fast_run_starts_on_white() {
        let ghost = GhostConfig {
            white_wrap: true,
            ..no_ghost()
        };
        let mut d = drive(Some(21), true, ghost);
        // Pixel 9 is black; a fast run starts: everything passes through white, then back.
        d.content = black_at(9);
        d.retarget();
        d.tcon.engine.state[9] = crate::engine::idle_state(0);
        d.tcon.engine.dc[9] = 0;
        run(&mut d, vec![Msg::FastRun]);
        let c = codes(&d.panel.log, 9);
        let first_black = c.iter().position(|&c| c == 1).unwrap_or(99);
        assert_eq!(&c[..12], &[2; 12]);
        assert!(first_black >= 12);
        assert_eq!(blacks(&c), 12);
        assert_eq!(level(d.tcon.engine.state[9]), 0);
    }

    #[test]
    fn doze_finishes_the_transition_before_the_link_goes_off() {
        let mut d = drive(Some(21), true, no_ghost());
        let (tx, rx) = mpsc::channel();
        // The display goes off 5 frames into the transition.
        d.panel.send_at = Some((4, tx.clone(), Msg::Doze));
        tx.send(Msg::Target(black_at(7)))
            .unwrap_or_else(|e| panic!("{e}"));
        drop(tx);
        d.run(&rx).unwrap_or_else(|e| panic!("{e}"));
        let c = codes(&d.panel.log, 7);
        assert_eq!(blacks(&c), 12);
        assert_eq!(c.last(), Some(&0));
        assert_eq!(d.panel.log.last(), Some(&Ev::Link(false)));
        // Frozen from the doze on: nothing new starts after it.
        assert!(
            d.panel
                .log
                .iter()
                .filter(|e| matches!(e, Ev::Commit(_)))
                .count()
                <= 14
        );
    }

    #[test]
    fn spawned_loop_runs_off_thread() {
        let (tx, rx) = mpsc::channel();
        let (thread, rt) = spawn(10, rx, || Ok(drive(Some(21), true, no_ghost())))
            .unwrap_or_else(|e| panic!("{e}"));
        // Real-time scheduling needs a privilege a test runner may not have.
        eprintln!("SCHED_FIFO: {rt:?}");
        tx.send(Msg::Target(black_at(1)))
            .unwrap_or_else(|e| panic!("{e}"));
        drop(tx);
        assert!(thread.join().is_ok_and(|r| r.is_ok()));
    }

    #[cfg(feature = "gles")]
    #[test]
    fn gpu_tcon_paths_match_the_cpu() {
        use crate::gpu::{GpuEngine, GpuError};
        use crate::link::{expand_eco, EcoMap, Format};
        let wf = EngineWaveform::reference();
        let p = Params::new(&wf, 0);
        let fmt = Format::Eco(EcoMap::default());
        let mut want = vec![0u32; W * H];
        let mut got = vec![0u32; W * H];
        for zero_copy in [true, false] {
            let g = match GpuEngine::new(W, H, &wf.lut) {
                Ok(g) => g,
                Err(GpuError::Unavailable(e)) => {
                    eprintln!("skipping GPU test: {e}");
                    return;
                }
                Err(e) => panic!("{e}"),
            };
            let mut gt = GpuTcon::new(g, fmt, 2, zero_copy).unwrap_or_else(|e| panic!("{e}"));
            let mut e = CpuEngine::new(W, H, 15, &p);
            e.threads = 1;
            gt.engine.upload_state(&e.state, &e.dc);
            let mut ct = CpuTcon::new(e, wf.lut.clone());
            let tg = black_at(21);
            for tick in 0..14 {
                let (cf, cs) = ct.tick(&tg, &p).unwrap_or_else(|e| panic!("{e}"));
                let (gf, gs) = gt.tick(&tg, &p).unwrap_or_else(|e| panic!("{e}"));
                if !zero_copy {
                    assert_eq!(gs, cs);
                }
                expand_eco(&cf, EcoMap::default(), &mut want);
                match gf {
                    GpuFrame::Scanout { slot, fence } => {
                        fence.wait().unwrap_or_else(|e| panic!("{e}"));
                        gt.engine
                            .read_scanout(slot, &mut got)
                            .unwrap_or_else(|e| panic!("{e}"));
                    }
                    GpuFrame::Words(w) => got = w,
                }
                assert!(want == got, "zero-copy {zero_copy}, tick {tick}");
                if tick == 3 {
                    ct.redrive(&p, true);
                    gt.redrive(&p, true);
                }
            }
            assert!(matches!(gt.hold(), GpuFrame::Words(w) if w.iter().all(|&x| x == 0)));
        }
    }
}
