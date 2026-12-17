//! E-paper direct drive (the MP01's, `MARATHON_EPD_DIRECT=1`; off by default). The scene renders
//! offscreen (eglfs headless, `mp01-shell-session`), the render thread hands each frame here, and
//! `marathon_epd`'s loop turns it into drive codes on its real-time thread and commits them to
//! the first overlay plane. The kernel (`mediatek_drm.direct_drive`, linux-minimal-mp01
//! `mp01-0044`) scans each commit out once and holds every other pixel.
//!
//! Anything that goes wrong (the kernel switch missing, no panel temperature, an engine or KMS
//! error) hands the panel back to its stock waveforms: the switch off and the scene, in grey, on
//! the primary plane, as eglfs would have put it.

use std::fs;
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use drm::buffer::DrmFourcc;
use drm::control::atomic::AtomicModeReq;
use drm::control::dumbbuffer::{DumbBuffer, DumbMapping};
use drm::control::{
    connector, crtc, framebuffer, plane, property, AtomicCommitFlags, Device as _, Mode,
    ResourceHandle,
};
use drm::{ClientCapability, Device as _, VblankWaitFlags, VblankWaitTarget};
use marathon_epd::drive::{self, Config, CpuTcon, Drive, Msg, Panel, Vblank};
use marathon_epd::engine::{target, CpuEngine, Params, CLASS_AUTO};
use marathon_epd::ghost::GhostConfig;
use marathon_epd::link::{expand_eco, EcoMap};
use marathon_epd::temp::{Thermometer, BANDS};
use marathon_epd::waveform::{EngineWaveform, Waveform};

use crate::log;

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "marathon::epd"]
    extern "Rust" {
        /// `MARATHON_EPD_DIRECT=1`: the scene goes to [`scene`], not to a scanout.
        fn enabled() -> bool;
        /// Render thread, after a frame: the window's pixels as `glReadPixels` gave them,
        /// RGBA8888 rows bottom up.
        fn scene(rgba: &[u8], width: u32, height: u32);
    }
}

const PARAM: &str = "/sys/module/mediatek_drm/parameters/direct_drive";
const PANELS: &str = "/sys/bus/i2c/devices";
/// The TCON thread's `SCHED_FIFO` priority, under the compositor's render thread
/// (`docs/RT_SCHEDULING.md`).
const PRIORITY: i32 = 70;
/// Code buffers in turn on the overlay plane.
const SLOTS: usize = 3;
/// Frames without input before the link goes off.
const HOLD_OFF: u64 = 120;
/// The stock clear the panel gets before the engine takes it over, so it starts white.
const CLEAR_SETTLE: Duration = Duration::from_millis(1500);
const FLIP_TIMEOUT_MS: u16 = 100;

pub(crate) fn enabled() -> bool {
    std::env::var("MARATHON_EPD_DIRECT").is_ok_and(|v| v == "1")
}

/// Through the CPLD's three-state image (epd/tern.rs).
pub(crate) fn three_state() -> bool {
    tern::enabled()
}

/// The card the drive loop holds, for `device::wait_for_drm_master`.
pub(crate) fn card() -> PathBuf {
    std::env::var_os("MARATHON_EPD_CARD")
        .map_or_else(|| PathBuf::from("/dev/dri/mp01-display"), PathBuf::from)
}

/// Where the code bits go in a scanout pixel until the pixel path is calibrated:
/// `MARATHON_EPD_ECO=<bit0 shift>,<bit1 shift>`.
fn eco_map(var: Option<&str>) -> EcoMap {
    var.and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some(EcoMap {
            bit0: a.trim().parse().ok()?,
            bit1: b.trim().parse().ok()?,
        })
    })
    .filter(|m| m.bit0 <= 24 && m.bit1 <= 24)
    .unwrap_or_default()
}

/// The kernel's switch. Written and read back: a kernel without it must never see codes.
fn set_param(path: &Path, on: bool) -> io::Result<()> {
    fs::write(path, if on { "1\n" } else { "0\n" })?;
    let got = fs::read_to_string(path)?;
    if got.trim() == if on { "Y" } else { "N" } {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} reads {}",
            path.display(),
            got.trim()
        )))
    }
}

/// The panel driver's directory: the device with `temperature` and `full_refresh`.
fn panel_dir(root: &Path) -> Option<PathBuf> {
    fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|d| d.join("temperature").exists() && d.join("full_refresh").exists())
}

/// The panel's thermistor, through the panel driver (`mp01-0046`).
struct Sysfs(PathBuf);

impl Thermometer for Sysfs {
    fn celsius(&mut self) -> Option<i32> {
        match fs::read_to_string(&self.0) {
            Ok(t) => t.trim().parse().ok(),
            Err(e) => {
                log::warn("epd", format_args!("{}: {e}", self.0.display()));
                None
            }
        }
    }
}

/// Bayer 4×4, for the binary stand-in: ordered, never error diffusion, so a pixel's stand-in
/// depends on its own value only.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// One pixel's luma, BT.601 in integers.
fn luma(px: [u8; 4]) -> u8 {
    let y = (77 * u32::from(px[0]) + 150 * u32::from(px[1]) + 29 * u32::from(px[2])) >> 8;
    u8::try_from(y).unwrap_or(u8::MAX)
}

/// `glReadPixels` output (rows bottom up) to one luma byte per pixel, rows top down.
fn scene_luma(rgba: &[u8], width: usize, height: usize, out: &mut Vec<u8>) {
    out.clear();
    for row in rgba.chunks_exact(width * 4).take(height).rev() {
        out.extend(row.as_chunks::<4>().0.iter().map(|&px| luma(px)));
    }
}

/// Luma to engine targets: the 4-bit grey and an ordered-dither binary stand-in.
fn targets(luma: &[u8], width: usize, out: &mut [u8]) {
    for (i, (&y, t)) in luma.iter().zip(out.iter_mut()).enumerate() {
        let (x, r) = (i % width, i / width);
        let grey = (u32::from(y) * 15 + 127) / 255;
        let stand = u32::from(y) >= u32::from(BAYER[r % 4][x % 4]) * 16 + 8;
        *t = target(grey, stand, CLASS_AUTO);
    }
}

struct Card(fs::File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Card {}
impl drm::control::Device for Card {}

/// A CPU-mapped XRGB8888 framebuffer. Allocated once for the shell's lifetime.
struct Fb {
    id: framebuffer::Handle,
    map: DumbMapping<'static>,
    pitch: usize,
}

impl Fb {
    fn new(card: &Card, (w, h): (u16, u16)) -> io::Result<Self> {
        let buf: &'static mut DumbBuffer = Box::leak(Box::new(card.create_dumb_buffer(
            (u32::from(w), u32::from(h)),
            DrmFourcc::Xrgb8888,
            32,
        )?));
        let fb = card.add_framebuffer(&*buf, 24, 32)?;
        let pitch = usize::try_from(drm::buffer::Buffer::pitch(&*buf)).unwrap_or(0) / 4;
        let map = card.map_dumb_buffer(buf)?;
        Ok(Self { id: fb, map, pitch })
    }

    /// Writes `px`, `width` words per row, into the buffer's rows.
    fn write(&mut self, px: &[u32], width: usize) {
        for (dst, src) in self
            .map
            .chunks_exact_mut(self.pitch * 4)
            .zip(px.chunks_exact(width))
        {
            for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                *d = s.to_ne_bytes();
            }
        }
    }
}

/// Property ids by name, for one object.
fn props(card: &Card, h: impl ResourceHandle) -> io::Result<Vec<(String, property::Handle)>> {
    let set = card.get_properties(h)?;
    let (ids, _) = set.as_props_and_values();
    ids.iter()
        .map(|&id| {
            Ok((
                card.get_property(id)?.name().to_string_lossy().into_owned(),
                id,
            ))
        })
        .collect()
}

fn prop(list: &[(String, property::Handle)], name: &str) -> io::Result<property::Handle> {
    list.iter()
        .find(|(n, _)| n == name)
        .map(|(_, h)| *h)
        .ok_or_else(|| io::Error::other(format!("no {name} property")))
}

/// `DRM_PLANE_TYPE_*` in the `type` property.
const PLANE_OVERLAY: u64 = 0;
const PLANE_PRIMARY: u64 = 1;

/// The primary and the first overlay plane of `planes` (id, type), in id order: the kernel's
/// drive plane is the first overlay it created.
fn pick_planes(planes: &[(u32, u64)]) -> Option<(u32, u32)> {
    let mut sorted = planes.to_vec();
    sorted.sort_unstable();
    let primary = sorted.iter().find(|p| p.1 == PLANE_PRIMARY)?.0;
    let overlay = sorted.iter().find(|p| p.1 == PLANE_OVERLAY)?.0;
    Some((primary, overlay))
}

/// The one CRTC, its connector and the two planes, with the buffers behind them.
pub(crate) struct Kms {
    card: Card,
    crtc: crtc::Handle,
    pipe: u32,
    connector: connector::Handle,
    primary: plane::Handle,
    overlay: plane::Handle,
    mode: Mode,
    crtc_props: Vec<(String, property::Handle)>,
    conn_props: Vec<(String, property::Handle)>,
    primary_props: Vec<(String, property::Handle)>,
    overlay_props: Vec<(String, property::Handle)>,
    /// All zero: no drive, and black in stock.
    hold: Fb,
    /// The scene in grey, for the stock waveforms.
    scene: Fb,
    codes: Vec<Fb>,
    slot: usize,
    /// A commit is in flight: its flip event has not come.
    pending: bool,
    eco: EcoMap,
}

impl Kms {
    fn open(path: &Path) -> io::Result<Self> {
        let card = Card(fs::OpenOptions::new().read(true).write(true).open(path)?);
        card.set_client_capability(ClientCapability::UniversalPlanes, true)?;
        card.set_client_capability(ClientCapability::Atomic, true)?;
        let res = card.resource_handles()?;
        let (connector, info) = res
            .connectors()
            .iter()
            .filter_map(|&c| Some((c, card.get_connector(c, false).ok()?)))
            .find(|(_, i)| i.state() == connector::State::Connected)
            .ok_or_else(|| io::Error::other("no connected connector"))?;
        let mode = *info
            .modes()
            .first()
            .ok_or_else(|| io::Error::other("connector has no mode"))?;
        let enc = card.get_encoder(
            info.current_encoder()
                .or_else(|| info.encoders().first().copied())
                .ok_or_else(|| io::Error::other("connector has no encoder"))?,
        )?;
        let crtc = *res
            .filter_crtcs(enc.possible_crtcs())
            .first()
            .ok_or_else(|| io::Error::other("no CRTC for the encoder"))?;
        let pipe =
            u32::try_from(res.crtcs().iter().position(|&c| c == crtc).unwrap_or(0)).unwrap_or(0);
        let mut planes: Vec<(u32, u64)> = Vec::new();
        for p in card.plane_handles()? {
            let pi = card.get_plane(p)?;
            if !res.filter_crtcs(pi.possible_crtcs()).contains(&crtc) {
                continue;
            }
            let set = card.get_properties(p)?;
            let (ids, vals) = set.as_props_and_values();
            for (id, v) in ids.iter().zip(vals) {
                if card.get_property(*id)?.name().to_bytes() == b"type" {
                    planes.push((u32::from(p), *v));
                }
            }
        }
        let (primary, overlay) = pick_planes(&planes)
            .and_then(|(p, o)| {
                Some((
                    drm::control::from_u32::<plane::Handle>(p)?,
                    drm::control::from_u32::<plane::Handle>(o)?,
                ))
            })
            .ok_or_else(|| io::Error::other("no primary and overlay plane"))?;
        let size = mode.size();
        let codes = (0..SLOTS)
            .map(|_| Fb::new(&card, size))
            .collect::<io::Result<Vec<_>>>()?;
        let mut hold = Fb::new(&card, size)?;
        let width = usize::from(size.0);
        hold.write(&vec![0; width * usize::from(size.1)], width);
        Ok(Self {
            crtc_props: props(&card, crtc)?,
            conn_props: props(&card, connector)?,
            primary_props: props(&card, primary)?,
            overlay_props: props(&card, overlay)?,
            hold,
            scene: Fb::new(&card, size)?,
            codes,
            card,
            crtc,
            pipe,
            connector,
            primary,
            overlay,
            mode,
            slot: 0,
            pending: false,
            eco: eco_map(std::env::var("MARATHON_EPD_ECO").ok().as_deref()),
        })
    }

    fn size(&self) -> (usize, usize) {
        let (w, h) = self.mode.size();
        (usize::from(w), usize::from(h))
    }

    fn vrefresh(&self) -> u32 {
        self.mode.vrefresh().max(1)
    }

    fn place(
        &self,
        req: &mut AtomicModeReq,
        plane: plane::Handle,
        fb: Option<framebuffer::Handle>,
    ) -> io::Result<()> {
        let list = if plane == self.primary {
            &self.primary_props
        } else {
            &self.overlay_props
        };
        let (w, h) = self.mode.size();
        let (w, h) = (u64::from(w), u64::from(h));
        let set = |req: &mut AtomicModeReq, name: &str, v: u64| -> io::Result<()> {
            req.add_raw_property(plane.into(), prop(list, name)?, v);
            Ok(())
        };
        let Some(fb) = fb else {
            set(req, "FB_ID", 0)?;
            return set(req, "CRTC_ID", 0);
        };
        set(req, "FB_ID", u64::from(u32::from(fb)))?;
        set(req, "CRTC_ID", u64::from(u32::from(self.crtc)))?;
        for (name, v) in [
            ("SRC_X", 0),
            ("SRC_Y", 0),
            ("SRC_W", w << 16),
            ("SRC_H", h << 16),
        ] {
            set(req, name, v)?;
        }
        for (name, v) in [("CRTC_X", 0), ("CRTC_Y", 0), ("CRTC_W", w), ("CRTC_H", h)] {
            set(req, name, v)?;
        }
        Ok(())
    }

    /// The CRTC on, `primary` on the primary plane, the overlay off: blocking, with a modeset.
    fn modeset(&mut self, primary: framebuffer::Handle) -> io::Result<()> {
        let blob = self.card.create_property_blob(&self.mode)?;
        let mut req = AtomicModeReq::new();
        req.add_raw_property(
            self.connector.into(),
            prop(&self.conn_props, "CRTC_ID")?,
            u64::from(u32::from(self.crtc)),
        );
        req.add_property(self.crtc, prop(&self.crtc_props, "MODE_ID")?, blob);
        req.add_raw_property(self.crtc.into(), prop(&self.crtc_props, "ACTIVE")?, 1);
        self.place(&mut req, self.primary, Some(primary))?;
        self.place(&mut req, self.overlay, None)?;
        self.drain()?;
        self.card
            .atomic_commit(AtomicCommitFlags::ALLOW_MODESET, req)
    }

    fn active(&mut self, on: bool) -> io::Result<()> {
        let mut req = AtomicModeReq::new();
        req.add_raw_property(
            self.crtc.into(),
            prop(&self.crtc_props, "ACTIVE")?,
            u64::from(on),
        );
        self.drain()?;
        self.card
            .atomic_commit(AtomicCommitFlags::ALLOW_MODESET, req)
    }

    /// Packed codes onto the overlay plane for the next vblank.
    fn commit_codes(&mut self, codes: &[u8]) -> io::Result<()> {
        let (w, h) = self.size();
        self.slot = (self.slot + 1) % self.codes.len();
        let mut words = vec![0; w * h];
        expand_eco(codes, self.eco, &mut words);
        self.codes[self.slot].write(&words, w);
        let mut req = AtomicModeReq::new();
        self.place(&mut req, self.overlay, Some(self.codes[self.slot].id))?;
        // Idle, the loop sleeps without waiting for its last flip: a commit before it lands is
        // refused (EBUSY), and its late event would be taken for this one's.
        self.drain()?;
        self.card.atomic_commit(
            AtomicCommitFlags::NONBLOCK | AtomicCommitFlags::PAGE_FLIP_EVENT,
            req,
        )?;
        self.pending = true;
        Ok(())
    }

    /// The scene, one luma byte per pixel, in grey on the primary plane and the overlay off.
    fn show_scene(&mut self, luma: &[u8]) -> io::Result<()> {
        let (w, h) = self.size();
        if luma.len() == w * h {
            let words: Vec<u32> = luma
                .iter()
                .map(|&y| u32::from_ne_bytes([y, y, y, 0]))
                .collect();
            self.scene.write(&words, w);
        }
        let mut req = AtomicModeReq::new();
        self.place(&mut req, self.primary, Some(self.scene.id))?;
        self.place(&mut req, self.overlay, None)?;
        self.drain()?;
        self.card.atomic_commit(AtomicCommitFlags::empty(), req)
    }

    /// Scanout words on the primary plane, the overlay off: blocking, so one per vblank.
    fn show_words(&mut self, words: &[u32]) -> io::Result<()> {
        let (w, _) = self.size();
        self.slot = (self.slot + 1) % self.codes.len();
        self.codes[self.slot].write(words, w);
        let mut req = AtomicModeReq::new();
        self.place(&mut req, self.primary, Some(self.codes[self.slot].id))?;
        self.place(&mut req, self.overlay, None)?;
        self.drain()?;
        self.card.atomic_commit(AtomicCommitFlags::empty(), req)
    }

    fn wait_vblank(&mut self) -> io::Result<()> {
        self.card
            .wait_vblank(
                VblankWaitTarget::Relative(1),
                VblankWaitFlags::empty(),
                self.pipe,
                0,
            )
            .map(|_| ())
    }

    /// The primary plane on the hold buffer, as a second guard to the kernel's.
    fn show_hold(&mut self) -> io::Result<()> {
        let mut req = AtomicModeReq::new();
        self.place(&mut req, self.primary, Some(self.hold.id))?;
        self.place(&mut req, self.overlay, None)?;
        self.drain()?;
        self.card.atomic_commit(AtomicCommitFlags::empty(), req)
    }

    /// Waits up to `ms` for DRM events; true if the in-flight commit's flip came.
    fn events(&mut self, ms: u16) -> io::Result<bool> {
        let mut fds = [pollfd(&self.card)];
        // SAFETY: one valid pollfd for the card's fd, which outlives the call.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 1, i32::from(ms)) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        if n == 0 {
            return Ok(false);
        }
        let mut flipped = false;
        for e in self.card.receive_events()? {
            if let drm::control::Event::PageFlip(f) = e {
                flipped |= f.crtc == self.crtc;
            }
        }
        if flipped {
            self.pending = false;
        }
        Ok(flipped)
    }

    /// Lets an in-flight commit land before a blocking one.
    fn drain(&mut self) -> io::Result<()> {
        if self.pending && !self.events(FLIP_TIMEOUT_MS)? {
            return Err(io::Error::other("page flip timed out"));
        }
        Ok(())
    }

    fn vblank(&mut self) -> io::Result<Vblank> {
        if self.pending {
            if self.events(FLIP_TIMEOUT_MS)? {
                return Ok(Vblank { latched: true });
            }
            return Err(io::Error::other("page flip timed out"));
        }
        self.card.wait_vblank(
            VblankWaitTarget::Relative(1),
            VblankWaitFlags::empty(),
            self.pipe,
            0,
        )?;
        Ok(Vblank { latched: false })
    }
}

fn pollfd(card: &Card) -> libc::pollfd {
    use std::os::fd::AsRawFd as _;
    libc::pollfd {
        fd: card.as_fd().as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    }
}

/// What the render thread and the TCON thread share.
struct Shared {
    kms: Mutex<Kms>,
    /// The panel is on its stock waveforms: the scene goes to the primary plane.
    stock: AtomicBool,
    /// The last scene, one luma byte per pixel, for a hand-back to stock.
    luma: Mutex<Vec<u8>>,
    param: PathBuf,
}

impl Shared {
    fn kms(&self) -> MutexGuard<'_, Kms> {
        self.kms.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Back to the stock waveforms: the kernel's switch off, the scene on the primary plane.
    fn to_stock(&self, why: &dyn std::fmt::Display) {
        log::warn("epd", format_args!("stock waveforms: {why}"));
        self.stock.store(true, Ordering::Release);
        if let Err(e) = set_param(&self.param, false) {
            log::warn("epd", format_args!("direct_drive off: {e}"));
        }
        let luma = self
            .luma
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut kms = self.kms();
        kms.pending = false;
        if let Err(e) = kms.active(true).and_then(|()| kms.show_scene(&luma)) {
            log::warn("epd", format_args!("scene to the primary plane: {e}"));
        }
    }
}

/// The drive loop's display side.
struct KmsPanel(Arc<Shared>);

impl Panel for KmsPanel {
    type Frame = Vec<u8>;

    fn vblank(&mut self) -> io::Result<Vblank> {
        self.0.kms().vblank()
    }

    fn commit(&mut self, frame: Vec<u8>) -> io::Result<()> {
        self.0.kms().commit_codes(&frame)
    }

    fn link(&mut self, on: bool) -> io::Result<()> {
        self.0.kms().active(on)
    }

    fn stock(&mut self, on: bool) -> io::Result<()> {
        if on {
            self.0
                .to_stock(&"the panel's temperature is out of range or unread");
            return Ok(());
        }
        set_param(&self.0.param, true)?;
        self.0.kms().show_hold()?;
        self.0.stock.store(false, Ordering::Release);
        log::warn("epd", "direct drive");
        Ok(())
    }
}

struct Direct {
    shared: Arc<Shared>,
    /// To the drive loop, once it runs.
    tx: Mutex<Option<Sender<Msg>>>,
    width: usize,
    height: usize,
    /// The last targets sent: an unchanged frame is not sent.
    last: Mutex<Vec<u8>>,
    /// Headless eglfs has no vsync: frames are paced to the panel's here.
    period: Duration,
    frame_at: Mutex<Option<Instant>>,
}

static DIRECT: OnceLock<Direct> = OnceLock::new();

/// Takes the display over, off the GUI thread: the clear takes a second and a half.
pub(crate) fn start() {
    if !enabled() {
        return;
    }
    if tern::enabled() {
        tern::start(&card());
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("EpdStart".into())
        .spawn(|| try_start(Path::new(PARAM), Path::new(PANELS), &card()));
    if let Err(e) = spawned {
        log::warn("epd", format_args!("no start thread: {e}"));
    }
}

/// Opens the card, then hands the panel to the drive loop: cleared to white on the stock
/// path, which the engine then believes it shows. Up to the drive loop starting, any failure
/// leaves the panel on its stock waveforms with the scene on the primary plane.
fn try_start(param: &Path, panels: &Path, card: &Path) {
    let kms = match Kms::open(card) {
        Ok(k) => k,
        Err(e) => {
            log::warn(
                "epd",
                format_args!("{}: {e}; nothing can show the scene", card.display()),
            );
            return;
        }
    };
    let (width, height) = kms.size();
    let period = Duration::from_secs(1) / kms.vrefresh();
    let shared = Arc::new(Shared {
        kms: Mutex::new(kms),
        stock: AtomicBool::new(false),
        luma: Mutex::new(vec![255; width * height]),
        param: param.to_owned(),
    });
    let direct = DIRECT.get_or_init(|| Direct {
        shared: Arc::clone(&shared),
        tx: Mutex::new(None),
        width,
        height,
        last: Mutex::new(Vec::new()),
        period,
        frame_at: Mutex::new(None),
    });
    if let Err(e) = handover(direct, panels, period) {
        shared.to_stock(&e);
    }
}

fn handover(d: &Direct, panels: &Path, period: Duration) -> io::Result<()> {
    let shared = &d.shared;
    let (width, height) = (d.width, d.height);
    // A kernel without the switch must never be sent codes.
    set_param(&shared.param, false)?;
    let dir = panel_dir(panels).ok_or_else(|| io::Error::other("no panel temperature"))?;
    {
        let mut kms = shared.kms();
        kms.scene.write(&vec![0x00FF_FFFF; width * height], width);
        let fb = kms.scene.id;
        kms.modeset(fb)?;
    }
    fs::write(dir.join("full_refresh"), "1\n")?;
    std::thread::sleep(CLEAR_SETTLE);

    // The loop starts in direct drive and hands back to stock itself when the panel's
    // temperature is out of range or unread.
    set_param(&shared.param, true)?;
    shared.kms().show_hold()?;
    let (tx, rx) = mpsc::channel();
    let panel = KmsPanel(Arc::clone(shared));
    let thermo = Sysfs(dir.join("temperature"));
    let make = move || {
        let grey = &Waveform::reference().tables[1];
        let wf = EngineWaveform::new(&Waveform::fast(&BANDS, grey), 0, 1);
        let p = Params::new(&wf, 0);
        let tcon = CpuTcon::new(CpuEngine::new(width, height, 15, &p), wf.lut.clone());
        let cfg = Config {
            width,
            height,
            wf,
            bands: BANDS.to_vec(),
            // The kernel turns the plane off at a vblank with no new commit: never re-scanned.
            rescans: false,
            hold_off: HOLD_OFF,
            period,
            ghost: GhostConfig::default(),
        };
        Ok(Drive::new(
            panel,
            tcon,
            cfg,
            Box::new(thermo),
            vec![target(15, true, CLASS_AUTO); width * height],
        ))
    };
    let (thread, rt) = drive::spawn(PRIORITY, rx, make)?;
    if let Err(e) = rt {
        log::warn("epd", format_args!("SCHED_FIFO {PRIORITY}: {e}"));
    }
    let watched = Arc::clone(shared);
    std::thread::Builder::new()
        .name("EpdWatch".into())
        .spawn(move || match thread.join() {
            Ok(Ok(())) => watched.to_stock(&"the drive loop ended"),
            Ok(Err(e)) => watched.to_stock(&e),
            Err(_) => watched.to_stock(&"the drive loop panicked"),
        })?;
    *d.tx.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
    log::warn("epd", format_args!("direct drive, {width}x{height}"));
    // What the shell drew while the panel cleared.
    let luma = shared
        .luma
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    feed(d, &luma);
    Ok(())
}

fn send(m: Msg) {
    if let Some(tx) = DIRECT
        .get()
        .and_then(|d| d.tx.lock().unwrap_or_else(PoisonError::into_inner).clone())
    {
        tx.send(m).ok();
    }
}

/// A finger or key went down: the loop wakes before the content changes.
pub(crate) fn input() {
    if tern::enabled() {
        return;
    }
    send(Msg::Input);
}

/// Most of the screen changed at once.
pub(crate) fn replaced() {
    if tern::enabled() {
        return;
    }
    send(Msg::Replaced);
}

/// The display goes off (finish, drain, link off) or comes back.
pub(crate) fn screen(on: bool) {
    if tern::enabled() {
        tern::screen(on);
        return;
    }
    send(if on { Msg::Input } else { Msg::Doze });
}

/// A scene to the drive loop, once it runs, unless it is the one it has.
fn feed(d: &Direct, luma: &[u8]) {
    let Some(tx) = d.tx.lock().unwrap_or_else(PoisonError::into_inner).clone() else {
        return;
    };
    let mut t = vec![0; d.width * d.height];
    targets(luma, d.width, &mut t);
    let mut last = d.last.lock().unwrap_or_else(PoisonError::into_inner);
    if *last != t {
        last.clone_from(&t);
        drop(last);
        tx.send(Msg::Target(t)).ok();
    }
}

fn scene(rgba: &[u8], width: u32, height: u32) {
    if tern::enabled() {
        tern::scene(rgba, width, height);
        return;
    }
    let Some(d) = DIRECT.get() else { return };
    {
        let mut at = d.frame_at.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(prev) = *at {
            std::thread::sleep(d.period.saturating_sub(prev.elapsed()));
        }
        *at = Some(Instant::now());
    }
    let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else {
        return;
    };
    if w != d.width || h != d.height || rgba.len() < w * h * 4 {
        log::warn(
            "epd",
            format_args!("scene {w}x{h}, panel {}x{}", d.width, d.height),
        );
        return;
    }
    let mut luma = Vec::with_capacity(w * h);
    scene_luma(rgba, w, h, &mut luma);
    d.shared
        .luma
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone_from(&luma);
    if d.shared.stock.load(Ordering::Acquire) {
        if let Err(e) = d.shared.kms().show_scene(&luma) {
            log::warn("epd", format_args!("scene: {e}"));
        }
    } else {
        feed(d, &luma);
    }
}

mod tern;

#[cfg(test)]
#[allow(clippy::panic, clippy::cast_possible_truncation, reason = "tests")]
mod tests {
    use super::*;
    use marathon_epd::engine::CLASS_MONO;

    #[test]
    fn readback_rows_are_flipped_to_top_down() {
        // 2x2: bottom row black, top row white.
        let rgba = [
            0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        ];
        let mut out = Vec::new();
        scene_luma(&rgba, 2, 2, &mut out);
        assert_eq!(out, [255, 255, 0, 0]);
    }

    #[test]
    fn luma_weights_green_most() {
        assert_eq!(luma([255, 255, 255, 0]), 255);
        assert_eq!(luma([0, 0, 0, 0]), 0);
        assert!(luma([0, 255, 0, 0]) > luma([255, 0, 0, 0]));
        assert!(luma([255, 0, 0, 0]) > luma([0, 0, 255, 0]));
    }

    #[test]
    fn rails_map_to_rails_and_mid_grey_dithers_half() {
        let w = 8;
        let mut t = vec![0; w * 8];
        targets(&vec![255; w * 8], w, &mut t);
        assert!(t.iter().all(|&b| b == target(15, true, CLASS_AUTO)));
        targets(&vec![0; w * 8], w, &mut t);
        assert!(t.iter().all(|&b| b == target(0, false, CLASS_AUTO)));
        targets(&vec![128; w * 8], w, &mut t);
        let white = t.iter().filter(|&&b| b & 16 != 0).count();
        assert_eq!(white, t.len() / 2);
        assert!(t
            .iter()
            .all(|&b| b & 15 == 8 && b >> 5 & 3 == CLASS_AUTO as u8));
        assert_ne!(CLASS_MONO, CLASS_AUTO);
    }

    #[test]
    fn the_drive_plane_is_the_first_overlay() {
        // Primary 31, overlays 37 and 34, cursor 40, in the kernel's id order.
        let planes = [
            (37, PLANE_OVERLAY),
            (31, PLANE_PRIMARY),
            (40, 2),
            (34, PLANE_OVERLAY),
        ];
        assert_eq!(pick_planes(&planes), Some((31, 34)));
        assert_eq!(pick_planes(&[(31, PLANE_PRIMARY), (40, 2)]), None);
    }

    #[test]
    fn the_switch_must_read_back() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let p = dir.path().join("direct_drive");
        // A plain file reads back what was written ("1"), never the kernel's "Y": refused.
        assert!(set_param(&p, true).is_err());
        assert!(set_param(&dir.path().join("missing/direct_drive"), false).is_err());
    }

    #[test]
    fn eco_override_parses_and_bounds() {
        assert_eq!(eco_map(Some("0, 16")), EcoMap { bit0: 0, bit1: 16 });
        assert_eq!(eco_map(Some("40,8")), EcoMap::default());
        assert_eq!(eco_map(Some("8")), EcoMap::default());
        assert_eq!(eco_map(None), EcoMap::default());
    }

    #[test]
    fn the_thermometer_reads_the_panel_and_fails_closed() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let t = dir.path().join("temperature");
        fs::write(&t, "-3\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Sysfs(t.clone()).celsius(), Some(-3));
        fs::write(&t, "junk").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Sysfs(t).celsius(), None);
        assert_eq!(Sysfs(dir.path().join("gone")).celsius(), None);
    }
}
