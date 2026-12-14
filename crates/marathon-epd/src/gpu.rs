//! The engine as GLES 3.1 compute passes, on a surfaceless EGL context.
//!
//! State, net drive and the tables stay in GPU buffers across ticks. A tick is three passes:
//! `tiles.comp` lists the 16×16 tiles that can change, `tcon.comp` steps only those (an indirect
//! dispatch; a settled panel runs none), and on the zero-copy path `emit.comp` writes the drive
//! codes straight into a scanout image in the panel's format.
//!
//! - [`GpuEngine::submit`] (zero-copy): no wait and no readback. It returns a fence for the
//!   atomic commit and the previous tick's stats, read one tick late so the GPU never stalls.
//! - [`GpuEngine::tick`] (readback, the fallback): waits, then reads the drive and the stats
//!   back for the CPU to pack.
//!
//! The target is still uploaded from the CPU each tick.

use std::fmt;
use std::os::fd::{FromRawFd as _, OwnedFd};

use glow::HasContext;
use khronos_egl as egl;

use crate::engine::{drive_len, Dc, Params, Stats};
use crate::link::{Format, Header};
use crate::waveform::Lut;

const TCON: &str = include_str!("tcon.comp");
const TILES: &str = include_str!("tiles.comp");
const EMIT: &str = include_str!("emit.comp");
const EGL_PLATFORM_SURFACELESS_MESA: egl::Enum = 0x31DD;
const EGL_SYNC_NATIVE_FENCE_ANDROID: egl::Enum = 0x3144;
const EGL_SYNC_NATIVE_FENCE_FD_ANDROID: egl::Attrib = 0x3145;
/// -1 as an `EGLAttrib`.
const EGL_NO_NATIVE_FENCE_FD_ANDROID: egl::Attrib = egl::Attrib::MAX;
const EGL_SYNC_FENCE: egl::Enum = 0x30F9;

#[derive(Debug)]
pub enum GpuError {
    /// No usable EGL/GLES 3.1 device.
    Unavailable(egl::Error),
    Gl(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpuError::Unavailable(e) => write!(f, "gpu: egl: {e}"),
            GpuError::Gl(e) => write!(f, "gpu: {e}"),
        }
    }
}

impl std::error::Error for GpuError {}

impl From<egl::Error> for GpuError {
    fn from(e: egl::Error) -> Self {
        GpuError::Unavailable(e)
    }
}

impl From<String> for GpuError {
    fn from(e: String) -> Self {
        GpuError::Gl(e)
    }
}

const STATE: usize = 0;
const DC: usize = 1;
const TARGET: usize = 2;
const DRIVE: usize = 3;
const CODES: usize = 4;
const LENS: usize = 5;
const STATS: usize = 6;
const BUSY: usize = 7;
const TILES_LIST: usize = 8;
const PREV: usize = 9;
const CMD: usize = 10;
/// The second stats buffer: ticks alternate, so one can be read while the next is written.
const STATS_B: usize = 11;
const HEADER: usize = 12;
/// The drive of the tick before the last, for [`GpuEngine::redrive`].
const DRIVE_PREV: usize = 13;

/// Signalled when a submitted tick's scanout is written.
pub struct Fence {
    display: egl::Display,
    sync: egl::Sync,
    native: bool,
}

impl Fence {
    /// A sync file for the atomic commit's `IN_FENCE_FD`, where EGL has
    /// `EGL_ANDROID_native_fence_sync`.
    pub fn fd(&self) -> Option<OwnedFd> {
        if !self.native {
            return None;
        }
        let dup = egl::API.get_proc_address("eglDupNativeFenceFDANDROID")?;
        // SAFETY: the extension's entry point, called with our display and live sync.
        let fd = unsafe {
            let dup: extern "system" fn(egl::EGLDisplay, egl::EGLSync) -> egl::Int =
                std::mem::transmute(dup);
            dup(self.display.as_ptr(), self.sync.as_ptr())
        };
        // SAFETY: a new descriptor from EGL that nothing else owns.
        (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// Blocks until the GPU is done.
    pub fn wait(&self) -> Result<(), GpuError> {
        // SAFETY: our own sync on the display it was made on.
        unsafe {
            egl::API.client_wait_sync(
                self.display,
                self.sync,
                egl::SYNC_FLUSH_COMMANDS_BIT,
                egl::FOREVER,
            )
        }?;
        Ok(())
    }
}

impl Drop for Fence {
    fn drop(&mut self) {
        // SAFETY: our own sync on the display it was made on.
        unsafe { egl::API.destroy_sync(self.display, self.sync) }.ok();
    }
}

pub struct GpuEngine {
    display: egl::Display,
    context: egl::Context,
    gl: glow::Context,
    tcon: glow::Program,
    tiles: glow::Program,
    emit: glow::Program,
    buffers: [glow::Buffer; 14],
    scanout: Vec<glow::Texture>,
    format: Format,
    native_fence: bool,
    /// Params of the last tick: any change reruns every tile once.
    last: Option<Params>,
    rerun: bool,
    ticks: u64,
    pub width: usize,
    pub height: usize,
    pub renderer: String,
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: only called with u32/i8/u8 slices, which have no padding or invalid bit patterns.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

fn int(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

fn uint(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

impl GpuEngine {
    /// # Panics
    /// If `width` is not a multiple of 16.
    pub fn new(width: usize, height: usize, lut: &Lut) -> Result<Self, GpuError> {
        assert!(
            width.is_multiple_of(16),
            "width {width} is not a multiple of 16"
        );
        let api = &egl::API;
        // SAFETY: the surfaceless platform takes no native display.
        let display = unsafe {
            api.get_platform_display(
                EGL_PLATFORM_SURFACELESS_MESA,
                egl::DEFAULT_DISPLAY,
                &[egl::ATTRIB_NONE],
            )
        }?;
        api.initialize(display)?;
        api.bind_api(egl::OPENGL_ES_API)?;
        let native_fence = api
            .query_string(Some(display), egl::EXTENSIONS)?
            .to_string_lossy()
            .split(' ')
            .any(|e| e == "EGL_ANDROID_native_fence_sync");
        // Surfaceless displays may list no configs at all; EGL_KHR_no_config_context covers that.
        let config = match api.choose_first_config(
            display,
            &[egl::RENDERABLE_TYPE, egl::OPENGL_ES3_BIT, egl::NONE],
        )? {
            Some(c) => c,
            // SAFETY: EGL_NO_CONFIG_KHR is the null config handle.
            None => unsafe { egl::Config::from_ptr(std::ptr::null_mut()) },
        };
        let context = api.create_context(
            display,
            config,
            None,
            &[
                egl::CONTEXT_MAJOR_VERSION,
                3,
                egl::CONTEXT_MINOR_VERSION,
                1,
                egl::NONE,
            ],
        )?;
        api.make_current(display, None, None, Some(context))?;
        // SAFETY: the context is current on this thread; EGL returns GLES entry points.
        let gl = unsafe {
            glow::Context::from_loader_function(|s| {
                api.get_proc_address(s)
                    .map_or(std::ptr::null(), |f| f as *const std::ffi::c_void)
            })
        };
        // SAFETY: plain GL object creation and uploads on the current context.
        unsafe {
            let renderer = gl.get_parameter_string(glow::RENDERER);
            let tcon = compile(&gl, TCON)?;
            let tiles = compile(&gl, TILES)?;
            let emit = compile(&gl, EMIT)?;
            let buffers = alloc(&gl, width, height, lut)?;
            gl.bind_buffer(glow::DISPATCH_INDIRECT_BUFFER, Some(buffers[CMD]));
            for program in [tcon, tiles, emit] {
                gl.use_program(Some(program));
                let set = |name: &str, v: u32| {
                    gl.uniform_1_u32(gl.get_uniform_location(program, name).as_ref(), v);
                };
                set("uWords16", uint(width / 16));
                set("uHeight", uint(height));
                set("uWidth", uint(width));
                set("uLutWords", uint(lut.words));
            }
            Ok(Self {
                display,
                context,
                gl,
                tcon,
                tiles,
                emit,
                buffers,
                scanout: Vec::new(),
                format: Format::Link,
                native_fence,
                last: None,
                rerun: true,
                ticks: 0,
                width,
                height,
                renderer,
            })
        }
    }

    /// Scanout images for [`submit`](Self::submit) to write, in `format`, `width`×`height`
    /// XRGB8888. Each would be a KMS framebuffer's dmabuf imported as ABGR8888 through
    /// `EGL_EXT_image_dma_buf_import` on the phone; here they are plain textures.
    ///
    /// # Panics
    /// If `format` is [`Format::Link`] and the panel is not the link's 800×600.
    pub fn set_scanout(&mut self, slots: usize, format: Format) -> Result<(), GpuError> {
        if format == Format::Link {
            assert_eq!(
                (self.width, self.height),
                (crate::link::DSI_W, crate::link::DSI_H)
            );
        }
        let gl = &self.gl;
        // SAFETY: texture objects on the current context.
        unsafe {
            for t in self.scanout.drain(..) {
                gl.delete_texture(t);
            }
            for _ in 0..slots {
                let t = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.tex_storage_2d(
                    glow::TEXTURE_2D,
                    1,
                    glow::RGBA8,
                    int(self.width),
                    int(self.height),
                );
                self.scanout.push(t);
            }
            gl.use_program(Some(self.emit));
            let set = |name: &str, v: u32| {
                gl.uniform_1_u32(gl.get_uniform_location(self.emit, name).as_ref(), v);
            };
            match format {
                Format::Link => set("uFormat", 0),
                Format::Eco(m) => {
                    set("uFormat", 1);
                    set("uBit0", m.bit0);
                    set("uBit1", m.bit1);
                }
            }
        }
        self.format = format;
        Ok(())
    }

    /// # Panics
    /// If `state` does not match the panel size.
    pub fn upload_state(&mut self, state: &[u32], dc: &[Dc]) {
        assert_eq!(state.len(), self.width * self.height);
        self.write(STATE, bytes(state));
        self.write(DC, bytes(dc));
        self.rerun = true;
        self.ticks = 0;
    }

    pub fn download_state(&self, state: &mut [u32], dc: &mut [Dc]) {
        let mut raw = vec![0u8; state.len() * 4];
        self.read(STATE, &mut raw);
        for (s, b) in state.iter_mut().zip(raw.as_chunks::<4>().0) {
            *s = u32::from_le_bytes(*b);
        }
        let mut raw = vec![0u8; dc.len()];
        self.read(DC, &mut raw);
        for (d, b) in dc.iter_mut().zip(raw) {
            *d = b.cast_signed();
        }
    }

    /// Uploads the target and queues one tick, writing its stats into `stats`.
    fn queue(&mut self, target: &[u8], p: &Params, stats: usize) {
        assert_eq!(target.len(), self.width * self.height);
        self.write(TARGET, target);
        let mut reset = [0u32; 5];
        reset[3] = u32::MAX;
        self.write(stats, bytes(&reset));
        let key = Params {
            quiet_bonus: 0,
            ..*p
        };
        let all = std::mem::take(&mut self.rerun) || self.last != Some(key);
        self.last = Some(key);
        let len = int(drive_len(self.width, self.height));
        // SAFETY: a copy between two of our buffers of that size, on the current context.
        unsafe {
            self.gl
                .bind_buffer(glow::COPY_READ_BUFFER, Some(self.buffers[DRIVE]));
            self.gl
                .bind_buffer(glow::COPY_WRITE_BUFFER, Some(self.buffers[DRIVE_PREV]));
            self.gl.copy_buffer_sub_data(
                glow::COPY_READ_BUFFER,
                glow::COPY_WRITE_BUFFER,
                0,
                0,
                len,
            );
            self.gl.bind_buffer_base(
                glow::SHADER_STORAGE_BUFFER,
                uint(STATS),
                Some(self.buffers[stats]),
            );
        }
        self.passes(p, all, false);
    }

    /// The panel scanned a frame once more than the engine stepped: the last tick's
    /// (`before_last` false) or the one before it, whose commit was still pending. Re-applies
    /// its drive to the state (see [`crate::engine::redrive`]); the drive and stats stay as
    /// they are.
    pub fn redrive(&mut self, p: &Params, before_last: bool) {
        let src = if before_last { DRIVE_PREV } else { DRIVE };
        // SAFETY: rebinding our own buffers on the current context.
        unsafe {
            self.gl.bind_buffer_base(
                glow::SHADER_STORAGE_BUFFER,
                uint(DRIVE),
                Some(self.buffers[src]),
            );
        }
        self.passes(p, true, true);
        // SAFETY: as above.
        unsafe {
            self.gl.bind_buffer_base(
                glow::SHADER_STORAGE_BUFFER,
                uint(DRIVE),
                Some(self.buffers[DRIVE]),
            );
        }
    }

    /// The tile pass (every tile with `all`) and the engine pass over its list.
    fn passes(&self, p: &Params, all: bool, redrive: bool) {
        self.write(CMD, bytes(&[0u32, 1, 1]));
        let gl = &self.gl;
        // SAFETY: uniforms and dispatches on the current context with all buffers bound.
        unsafe {
            gl.use_program(Some(self.tiles));
            gl.uniform_1_u32(
                gl.get_uniform_location(self.tiles, "uAll").as_ref(),
                u32::from(all),
            );
            let ntiles = self.width / 16 * self.height.div_ceil(16);
            gl.dispatch_compute(uint(ntiles.div_ceil(64)), 1, 1);
            gl.memory_barrier(glow::SHADER_STORAGE_BARRIER_BIT | glow::COMMAND_BARRIER_BIT);

            gl.use_program(Some(self.tcon));
            let set = |name: &str, v: u32| {
                gl.uniform_1_u32(gl.get_uniform_location(self.tcon, name).as_ref(), v);
            };
            set("uRedrive", u32::from(redrive));
            set("uAllowGrey", u32::from(p.allow_grey));
            set("uQuietFrames", p.quiet_frames);
            set("uQuietBonus", p.quiet_bonus);
            set("uGreyRewindMax", p.grey_rewind_max);
            set("uBinTable", p.bin_table);
            set("uGreyTable", p.grey_table);
            set("uRepay", u32::from(p.repay));
            set("uOvershoot", p.overshoot);
            set("uFreeze", u32::from(p.freeze));
            let seti = |name: &str, v: i32| {
                gl.uniform_1_i32(gl.get_uniform_location(self.tcon, name).as_ref(), v);
            };
            seti("uWhiteDc", p.white_dc);
            seti("uDcCap", p.dc_cap);
            gl.dispatch_compute_indirect(0);
            gl.memory_barrier(glow::SHADER_STORAGE_BARRIER_BIT | glow::BUFFER_UPDATE_BARRIER_BIT);
        }
    }

    /// Dispatches one tick and waits for it.
    ///
    /// # Panics
    /// If `target` does not match the panel size.
    pub fn dispatch(&mut self, target: &[u8], p: &Params) {
        self.queue(target, p, STATS);
        // SAFETY: a plain wait on the current context.
        unsafe { self.gl.finish() };
    }

    /// The readback path: one tick, then the drive and its stats copied back.
    pub fn tick(&mut self, target: &[u8], p: &Params, drive: &mut [u8]) -> Stats {
        self.dispatch(target, p);
        self.read(DRIVE, drive);
        self.stats(STATS)
    }

    /// The zero-copy path: one tick into scanout `slot`, with `header` for [`Format::Link`].
    /// Nothing waits. Returns the fence that signals when `slot` is written, and the stats of the
    /// previous tick (`None` on the first), whose work is done by now.
    ///
    /// # Panics
    /// If `slot` has no scanout image or `target` does not match the panel size.
    pub fn submit(
        &mut self,
        target: &[u8],
        p: &Params,
        slot: usize,
        header: &Header,
    ) -> Result<(Fence, Option<Stats>), GpuError> {
        let (now, prev) = if self.ticks.is_multiple_of(2) {
            (STATS, STATS_B)
        } else {
            (STATS_B, STATS)
        };
        self.queue(target, p, now);
        if self.format == Format::Link {
            self.write(HEADER, &header.encode());
        }
        let gl = &self.gl;
        // SAFETY: the emit pass into our own scanout texture on the current context.
        unsafe {
            gl.use_program(Some(self.emit));
            gl.bind_image_texture(
                0,
                Some(self.scanout[slot]),
                0,
                false,
                0,
                glow::WRITE_ONLY,
                glow::RGBA8,
            );
            gl.dispatch_compute(uint(self.width.div_ceil(64)), uint(self.height), 1);
            gl.memory_barrier(glow::ALL_BARRIER_BITS);
        }
        let fence = self.fence()?;
        let stats = (self.ticks > 0).then(|| self.stats(prev));
        self.ticks += 1;
        Ok((fence, stats))
    }

    fn fence(&self) -> Result<Fence, GpuError> {
        let (ty, attribs): (egl::Enum, &[egl::Attrib]) = if self.native_fence {
            (
                EGL_SYNC_NATIVE_FENCE_ANDROID,
                &[
                    EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
                    EGL_NO_NATIVE_FENCE_FD_ANDROID,
                    egl::ATTRIB_NONE,
                ],
            )
        } else {
            (EGL_SYNC_FENCE, &[egl::ATTRIB_NONE])
        };
        // SAFETY: a fence sync on our display, current context; no OpenCL events involved.
        let sync = unsafe { egl::API.create_sync(self.display, ty, attribs) }?;
        // The native fence only gets its fd once the commands before it are flushed.
        // SAFETY: a plain flush on the current context.
        unsafe { self.gl.flush() };
        Ok(Fence {
            display: self.display,
            sync,
            native: self.native_fence,
        })
    }

    /// How many tiles the last tick ran (a readback, for tests and benchmarks).
    pub fn tiles_run(&self) -> u32 {
        let mut raw = [0u8; 4];
        self.read(CMD, &mut raw);
        u32::from_le_bytes(raw)
    }

    /// Scanout `slot` as XRGB8888 words (a readback, for tests and benchmarks).
    ///
    /// # Panics
    /// If `out` does not match the panel size or `slot` has no scanout image.
    pub fn read_scanout(&self, slot: usize, out: &mut [u32]) -> Result<(), GpuError> {
        assert_eq!(out.len(), self.width * self.height);
        let mut raw = vec![0u8; out.len() * 4];
        let gl = &self.gl;
        // SAFETY: a temporary framebuffer over our own texture, read into a buffer of its size.
        unsafe {
            let fb = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fb));
            gl.framebuffer_texture_2d(
                glow::READ_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(self.scanout[slot]),
                0,
            );
            gl.read_pixels(
                0,
                0,
                int(self.width),
                int(self.height),
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut raw)),
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            gl.delete_framebuffer(fb);
        }
        for (w, b) in out.iter_mut().zip(raw.as_chunks::<4>().0) {
            *w = u32::from_le_bytes(*b);
        }
        Ok(())
    }

    fn stats(&self, idx: usize) -> Stats {
        let mut raw = [0u8; 20];
        self.read(idx, &mut raw);
        let w = |i: usize| {
            u32::from_le_bytes([raw[4 * i], raw[4 * i + 1], raw[4 * i + 2], raw[4 * i + 3]])
        };
        Stats {
            active: w(0),
            pending: w(1),
            driven: w(2),
            row_min: w(3),
            row_max: w(4),
        }
    }

    fn write(&self, idx: usize, data: &[u8]) {
        // SAFETY: buffer `idx` was allocated with at least `data.len()` bytes.
        unsafe {
            self.gl
                .bind_buffer(glow::COPY_WRITE_BUFFER, Some(self.buffers[idx]));
            self.gl
                .buffer_sub_data_u8_slice(glow::COPY_WRITE_BUFFER, 0, data);
        }
    }

    fn read(&self, idx: usize, out: &mut [u8]) {
        let len = int(out.len());
        // SAFETY: maps `len` bytes of a buffer at least that large for reading; the mapping is
        // copied out and released before returning.
        unsafe {
            self.gl
                .bind_buffer(glow::COPY_READ_BUFFER, Some(self.buffers[idx]));
            let p = self
                .gl
                .map_buffer_range(glow::COPY_READ_BUFFER, 0, len, glow::MAP_READ_BIT);
            assert!(!p.is_null(), "glMapBufferRange failed");
            std::ptr::copy_nonoverlapping(p, out.as_mut_ptr(), out.len());
            self.gl.unmap_buffer(glow::COPY_READ_BUFFER);
        }
    }
}

/// Every buffer, sized and filled, bound to its shader binding (the stats' second buffer is
/// bound per tick).
///
/// # Safety
/// `gl` must be current on this thread.
unsafe fn alloc(
    gl: &glow::Context,
    width: usize,
    height: usize,
    lut: &Lut,
) -> Result<[glow::Buffer; 14], GpuError> {
    // SAFETY: the caller guarantees a current context.
    unsafe {
        let mut buffers = Vec::new();
        for _ in 0..14 {
            buffers.push(gl.create_buffer()?);
        }
        let buffers: [glow::Buffer; 14] = buffers
            .try_into()
            .map_err(|v: Vec<_>| GpuError::Gl(format!("{} buffers", v.len())))?;
        let n = width * height;
        let ntiles = width / 16 * height.div_ceil(16);
        let lens: Vec<u32> = lut.lens.iter().map(|&l| u32::from(l)).collect();
        let sizes: [(usize, Vec<u8>); 14] = [
            (STATE, vec![0; n * 4]),
            (DC, vec![0; n]),
            (TARGET, vec![0; n]),
            (DRIVE, vec![0; drive_len(width, height)]),
            (CODES, bytes(&lut.codes).to_vec()),
            (LENS, bytes(&lens).to_vec()),
            (STATS, vec![0; 20]),
            (BUSY, vec![0; ntiles * 4]),
            (TILES_LIST, vec![0; ntiles * 4]),
            (PREV, vec![0; n]),
            (CMD, vec![0; 12]),
            (STATS_B, vec![0; 20]),
            (HEADER, vec![0; 32]),
            (DRIVE_PREV, vec![0; drive_len(width, height)]),
        ];
        for (idx, data) in &sizes {
            let b = buffers[*idx];
            gl.bind_buffer(glow::SHADER_STORAGE_BUFFER, Some(b));
            gl.buffer_data_u8_slice(glow::SHADER_STORAGE_BUFFER, data, glow::DYNAMIC_DRAW);
            if *idx != STATS_B && *idx != DRIVE_PREV {
                gl.bind_buffer_base(glow::SHADER_STORAGE_BUFFER, uint(*idx), Some(b));
            }
        }
        Ok(buffers)
    }
}

/// # Safety
/// `gl` must be current on this thread.
unsafe fn compile(gl: &glow::Context, source: &str) -> Result<glow::Program, GpuError> {
    // SAFETY: the caller guarantees a current context.
    unsafe {
        let shader = gl.create_shader(glow::COMPUTE_SHADER)?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            return Err(GpuError::Gl(format!(
                "compile: {}",
                gl.get_shader_info_log(shader)
            )));
        }
        let program = gl.create_program()?;
        gl.attach_shader(program, shader);
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(GpuError::Gl(format!(
                "link: {}",
                gl.get_program_info_log(program)
            )));
        }
        gl.delete_shader(shader);
        Ok(program)
    }
}

impl Drop for GpuEngine {
    fn drop(&mut self) {
        // SAFETY: deleting our own objects on the still-current context.
        unsafe {
            for b in self.buffers {
                self.gl.delete_buffer(b);
            }
            for t in self.scanout.drain(..) {
                self.gl.delete_texture(t);
            }
            for p in [self.tcon, self.tiles, self.emit] {
                self.gl.delete_program(p);
            }
        }
        let api = &egl::API;
        api.make_current(self.display, None, None, None).ok();
        api.destroy_context(self.display, self.context).ok();
    }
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
    use crate::engine::{idle_state, pack, target, CpuEngine, CLASS_AUTO, CLASS_MONO, STAGE_DONE};
    use crate::link::{self, EcoMap, Sequencer};
    use crate::waveform::EngineWaveform;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 32) as u32
        }
    }

    fn gpu(w: usize, h: usize, lut: &Lut) -> Option<GpuEngine> {
        match GpuEngine::new(w, h, lut) {
            Ok(g) => Some(g),
            // No EGL device (CI containers): the comparison cannot run here.
            Err(GpuError::Unavailable(e)) => {
                eprintln!("skipping GPU test: {e}");
                None
            }
            Err(e) => panic!("{e}"),
        }
    }

    /// Random valid states, random targets with bursts of change, random parameters: the GPU
    /// must match the CPU reference bit for bit on state, net drive, drive bytes and stats.
    #[test]
    fn gpu_matches_cpu_bit_exactly() {
        let wf = EngineWaveform::reference();
        let (w, h) = (160, 96);
        let Some(mut g) = gpu(w, h, &wf.lut) else {
            return;
        };
        eprintln!("renderer: {}", g.renderer);

        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let base = Params::new(&wf, 0);
        let mut cpu = CpuEngine::new(w, h, 15, &base);
        for (s, d) in cpu.state.iter_mut().zip(cpu.dc.iter_mut()) {
            let lvl = rng.next() % 16;
            *s = if rng.next().is_multiple_of(3) {
                idle_state(lvl)
            } else {
                pack(
                    lvl,
                    rng.next() % 16,
                    0,
                    STAGE_DONE,
                    0,
                    rng.next() % 16,
                    rng.next() % 16,
                )
            };
            *d = (rng.next() % 61) as i8 - 30;
        }
        g.upload_state(&cpu.state, &cpu.dc);
        let mut tg: Vec<u8> = (0..w * h)
            .map(|_| target(rng.next() % 16, rng.next().is_multiple_of(2), CLASS_AUTO))
            .collect();
        let (mut dc, mut dg) = (vec![0u8; drive_len(w, h)], vec![0u8; drive_len(w, h)]);
        let mut prev = vec![0u8; drive_len(w, h)];
        let (mut sg, mut dcg) = (vec![0u32; w * h], vec![0i8; w * h]);
        for tick in 0..400 {
            if tick % 7 < 3 {
                for t in &mut tg {
                    if rng.next().is_multiple_of(6) {
                        *t = target(
                            rng.next() % 16,
                            rng.next().is_multiple_of(2),
                            rng.next() % 4,
                        );
                    }
                }
            }
            let p = Params {
                allow_grey: !rng.next().is_multiple_of(4),
                quiet_frames: rng.next() % 16,
                quiet_bonus: if rng.next().is_multiple_of(10) {
                    rng.next() % 40
                } else {
                    0
                },
                grey_rewind_max: rng.next() % 30,
                repay: !rng.next().is_multiple_of(5),
                dc_cap: (rng.next() % 30).cast_signed(),
                overshoot: rng.next() % 4,
                freeze: rng.next().is_multiple_of(25),
                ..base
            };
            prev.copy_from_slice(&dc);
            let a = cpu.tick(&tg, &p, &wf.lut, &mut dc);
            let b = g.tick(&tg, &p, &mut dg);
            assert_eq!(a, b, "stats, tick {tick}");
            assert!(dc == dg, "drive, tick {tick}");
            // The panel scans a frame twice now and then: the last one, or the one before when
            // the last commit missed its vblank.
            if rng.next().is_multiple_of(9) {
                let before_last = rng.next().is_multiple_of(2);
                cpu.redrive(if before_last { &prev } else { &dc }, &p, &wf.lut);
                g.redrive(&p, before_last);
            }
            if tick % 50 == 49 {
                g.download_state(&mut sg, &mut dcg);
                assert!(sg == cpu.state, "state, tick {tick}");
                assert!(dcg == cpu.dc, "dc, tick {tick}");
            }
        }
    }

    #[test]
    fn settled_tiles_are_skipped() {
        let wf = EngineWaveform::reference();
        let (w, h) = (160, 96);
        let Some(mut g) = gpu(w, h, &wf.lut) else {
            return;
        };
        let p = Params::new(&wf, 0);
        let mut cpu = CpuEngine::new(w, h, 15, &p);
        g.upload_state(&cpu.state, &cpu.dc);
        let mut tg = vec![target(15, true, CLASS_AUTO); w * h];
        let (mut dc, mut dg) = (vec![0u8; drive_len(w, h)], vec![0u8; drive_len(w, h)]);
        let mut run = |tg: &[u8], g: &mut GpuEngine| {
            let a = cpu.tick(tg, &p, &wf.lut, &mut dc);
            let b = g.tick(tg, &p, &mut dg);
            assert_eq!(a, b);
            assert_eq!(dc, dg);
            g.tiles_run()
        };
        // A fresh state runs everything once; a settled panel then runs nothing.
        assert_eq!(run(&tg, &mut g), 10 * 6);
        assert_eq!(run(&tg, &mut g), 0);
        // One pixel in tile (2, 1) turns black: that tile alone runs until the pixel has settled
        // (its quiet count saturates 15 ticks after the one that saw the change), then nothing.
        tg[20 * w + 37] = target(0, false, CLASS_MONO);
        let counts: Vec<u32> = (0..20).map(|_| run(&tg, &mut g)).collect();
        assert_eq!(&counts[..16], &[1; 16]);
        assert_eq!(&counts[16..], &[0; 4]);
        // New parameters rerun every tile once.
        let q = Params {
            allow_grey: false,
            ..p
        };
        g.tick(&tg, &q, &mut dg);
        assert_eq!(g.tiles_run(), 60);
    }

    #[test]
    fn zero_copy_scanout_matches_the_cpu_formats() {
        let wf = EngineWaveform::reference();
        let (w, h) = (link::PANEL_W, link::PANEL_H);
        let Some(mut g) = gpu(w, h, &wf.lut) else {
            return;
        };
        let p = Params::new(&wf, 0);
        let mut rng = Rng(7);
        for format in [link::Format::Link, link::Format::Eco(EcoMap::default())] {
            g.set_scanout(2, format).unwrap_or_else(|e| panic!("{e}"));
            let mut cpu = CpuEngine::new(w, h, 15, &p);
            g.upload_state(&cpu.state, &cpu.dc);
            let mut tg = vec![target(15, true, CLASS_AUTO); w * h];
            let mut drive = vec![0u8; drive_len(w, h)];
            let mut wire = vec![0u8; link::FRAME_BYTES];
            let (mut want, mut got) = (vec![0u32; w * h], vec![0u32; w * h]);
            let mut seq = Sequencer::default();
            let mut prev = None;
            for tick in 0..12 {
                if tick % 4 == 0 {
                    for t in &mut tg {
                        if rng.next().is_multiple_of(3) {
                            *t = target(rng.next() % 16, rng.next().is_multiple_of(2), 1);
                        }
                    }
                }
                let header = seq.drive(Some((0, 599)));
                let stats = cpu.tick(&tg, &p, &wf.lut, &mut drive);
                let (fence, late) = g
                    .submit(&tg, &p, tick % 2, &header)
                    .unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(late, prev, "stats one tick late, tick {tick}");
                prev = Some(stats);
                fence.wait().unwrap_or_else(|e| panic!("{e}"));
                match format {
                    link::Format::Link => {
                        link::pack_frame(&header, &drive, &mut wire);
                        link::to_xrgb8888(&wire, &mut want);
                    }
                    link::Format::Eco(m) => link::expand_eco(&drive, m, &mut want),
                }
                g.read_scanout(tick % 2, &mut got)
                    .unwrap_or_else(|e| panic!("{e}"));
                assert!(want == got, "{format:?} scanout, tick {tick}");
            }
        }
    }
}
