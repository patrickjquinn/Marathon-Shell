//! On-device neural-network inference through `LiteRT` (TensorFlow Lite),
//! on the CPU (`XNNPACK`) or the GPU (the GPU delegate over `OpenCL`).
//! `libtensorflowlite_c.so` is loaded at run time, so callers can fall back
//! when the runtime is not installed.

use std::ffi::{c_char, c_void, CStr, CString};
use std::fmt;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;

use libloading::Library;

const LIBRARY: &str = "libtensorflowlite_c.so";

const GPU_FLAG_ENABLE_QUANT: i64 = 1 << 0;
const GPU_FLAG_CL_ONLY: i64 = 1 << 1;
const GPU_PREFERENCE_SUSTAINED_SPEED: i32 = 1;
const GPU_PRIORITY_MAX_PRECISION: i32 = 1;
const GPU_PRIORITY_MIN_LATENCY: i32 = 2;

/// `TfLiteGpuDelegateOptionsV2` (`tensorflow/lite/delegates/gpu/delegate_options.h`).
#[repr(C)]
struct GpuOptions {
    is_precision_loss_allowed: i32,
    inference_preference: i32,
    inference_priority1: i32,
    inference_priority2: i32,
    inference_priority3: i32,
    experimental_flags: i64,
    max_delegated_partitions: i32,
    serialization_dir: *const c_char,
    model_token: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct QuantParams {
    scale: f32,
    zero_point: i32,
}

type Ptr = *mut c_void;

struct Api {
    model_create: unsafe extern "C" fn(*const c_char) -> Ptr,
    model_delete: unsafe extern "C" fn(Ptr),
    options_create: unsafe extern "C" fn() -> Ptr,
    options_delete: unsafe extern "C" fn(Ptr),
    options_set_threads: unsafe extern "C" fn(Ptr, i32),
    options_add_delegate: unsafe extern "C" fn(Ptr, Ptr),
    interpreter_create: unsafe extern "C" fn(Ptr, Ptr) -> Ptr,
    interpreter_delete: unsafe extern "C" fn(Ptr),
    allocate_tensors: unsafe extern "C" fn(Ptr) -> i32,
    input_count: unsafe extern "C" fn(Ptr) -> i32,
    input_tensor: unsafe extern "C" fn(Ptr, i32) -> Ptr,
    output_count: unsafe extern "C" fn(Ptr) -> i32,
    output_tensor: unsafe extern "C" fn(Ptr, i32) -> Ptr,
    invoke: unsafe extern "C" fn(Ptr) -> i32,
    tensor_type: unsafe extern "C" fn(Ptr) -> i32,
    tensor_num_dims: unsafe extern "C" fn(Ptr) -> i32,
    tensor_dim: unsafe extern "C" fn(Ptr, i32) -> i32,
    tensor_byte_size: unsafe extern "C" fn(Ptr) -> usize,
    tensor_data: unsafe extern "C" fn(Ptr) -> Ptr,
    tensor_name: unsafe extern "C" fn(Ptr) -> *const c_char,
    tensor_quant: unsafe extern "C" fn(Ptr) -> QuantParams,
    gpu_options_default: unsafe extern "C" fn() -> GpuOptions,
    gpu_create: unsafe extern "C" fn(*const GpuOptions) -> Ptr,
    gpu_delete: unsafe extern "C" fn(Ptr),
    _lib: Library,
}

impl Api {
    fn load() -> Result<Self, Error> {
        // SAFETY: loading LiteRT runs no initialisers with preconditions.
        let lib = unsafe { Library::new(LIBRARY) }.map_err(|e| Error::Load(e.to_string()))?;
        macro_rules! sym {
            ($name:literal) => {
                // SAFETY: each field's type is the symbol's C signature in
                // tensorflow/lite/core/c/c_api.h or delegates/gpu/delegate.h,
                // and the library is kept alive in `_lib`.
                *unsafe { lib.get(concat!($name, "\0").as_bytes()) }
                    .map_err(|e| Error::Load(format!("{}: {e}", $name)))?
            };
        }
        Ok(Self {
            model_create: sym!("TfLiteModelCreateFromFile"),
            model_delete: sym!("TfLiteModelDelete"),
            options_create: sym!("TfLiteInterpreterOptionsCreate"),
            options_delete: sym!("TfLiteInterpreterOptionsDelete"),
            options_set_threads: sym!("TfLiteInterpreterOptionsSetNumThreads"),
            options_add_delegate: sym!("TfLiteInterpreterOptionsAddDelegate"),
            interpreter_create: sym!("TfLiteInterpreterCreate"),
            interpreter_delete: sym!("TfLiteInterpreterDelete"),
            allocate_tensors: sym!("TfLiteInterpreterAllocateTensors"),
            input_count: sym!("TfLiteInterpreterGetInputTensorCount"),
            input_tensor: sym!("TfLiteInterpreterGetInputTensor"),
            output_count: sym!("TfLiteInterpreterGetOutputTensorCount"),
            output_tensor: sym!("TfLiteInterpreterGetOutputTensor"),
            invoke: sym!("TfLiteInterpreterInvoke"),
            tensor_type: sym!("TfLiteTensorType"),
            tensor_num_dims: sym!("TfLiteTensorNumDims"),
            tensor_dim: sym!("TfLiteTensorDim"),
            tensor_byte_size: sym!("TfLiteTensorByteSize"),
            tensor_data: sym!("TfLiteTensorData"),
            tensor_name: sym!("TfLiteTensorName"),
            tensor_quant: sym!("TfLiteTensorQuantizationParams"),
            gpu_options_default: sym!("TfLiteGpuDelegateOptionsV2Default"),
            gpu_create: sym!("TfLiteGpuDelegateV2Create"),
            gpu_delete: sym!("TfLiteGpuDelegateV2Delete"),
            _lib: lib,
        })
    }
}

#[derive(Debug)]
pub enum Error {
    Load(String),
    Model(String),
    Delegate,
    Interpreter,
    Allocate,
    Invoke,
    Shape { expected: usize, got: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(e) => write!(f, "cannot load {LIBRARY}: {e}"),
            Self::Model(p) => write!(f, "cannot read model {p}"),
            Self::Delegate => f.write_str("the GPU delegate failed to initialise"),
            Self::Interpreter => f.write_str("cannot create the interpreter"),
            Self::Allocate => {
                f.write_str("tensor allocation failed (an op the delegate cannot run?)")
            }
            Self::Invoke => f.write_str("inference failed"),
            Self::Shape { expected, got } => write!(f, "tensor holds {expected} bytes, got {got}"),
        }
    }
}

impl std::error::Error for Error {}

/// Where the model runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// XNNPACK on this many CPU threads.
    Cpu { threads: i32 },
    /// The GPU delegate on `OpenCL`, in fp16 or fp32.
    Gpu { fp16: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementType {
    Float32,
    Float16,
    Int32,
    Int64,
    UInt8,
    Int8,
    Int16,
    Bool,
    Other(i32),
}

impl ElementType {
    fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Float32,
            2 => Self::Int32,
            3 => Self::UInt8,
            4 => Self::Int64,
            6 => Self::Bool,
            7 => Self::Int16,
            9 => Self::Int8,
            10 => Self::Float16,
            other => Self::Other(other),
        }
    }
}

/// A model loaded and ready to run on one backend.
pub struct Interpreter {
    api: Arc<Api>,
    model: NonNull<c_void>,
    options: NonNull<c_void>,
    delegate: Option<NonNull<c_void>>,
    raw: Option<NonNull<c_void>>,
}

// SAFETY: the TFLite C API objects have no thread affinity; `&mut self`
// serialises use, as the C API requires.
unsafe impl Send for Interpreter {}

impl Interpreter {
    pub fn new(model: &Path, backend: Backend) -> Result<Self, Error> {
        let api = Arc::new(Api::load()?);
        let path = CString::new(model.as_os_str().as_encoded_bytes())
            .map_err(|_nul| Error::Model(model.display().to_string()))?;
        // SAFETY: path is a valid C string; every pointer below comes from
        // the library and is released exactly once in Drop or on error.
        unsafe {
            let m = NonNull::new((api.model_create)(path.as_ptr()))
                .ok_or_else(|| Error::Model(model.display().to_string()))?;
            let options = NonNull::new((api.options_create)()).ok_or(Error::Interpreter)?;
            let mut this = Self {
                api: Arc::clone(&api),
                model: m,
                options,
                delegate: None,
                raw: None,
            };
            match backend {
                Backend::Cpu { threads } => (api.options_set_threads)(options.as_ptr(), threads),
                Backend::Gpu { fp16 } => this.add_gpu(fp16)?,
            }
            let interp = (api.interpreter_create)(m.as_ptr(), options.as_ptr());
            this.raw = Some(NonNull::new(interp).ok_or(Error::Interpreter)?);
            if (api.allocate_tensors)(interp) != 0 {
                return Err(Error::Allocate);
            }
            Ok(this)
        }
    }

    unsafe fn add_gpu(&mut self, fp16: bool) -> Result<(), Error> {
        // SAFETY: the caller holds a live options object; the delegate is
        // deleted in Drop after the interpreter that uses it.
        unsafe {
            let mut o = (self.api.gpu_options_default)();
            o.is_precision_loss_allowed = i32::from(fp16);
            o.inference_preference = GPU_PREFERENCE_SUSTAINED_SPEED;
            o.inference_priority1 = if fp16 {
                GPU_PRIORITY_MIN_LATENCY
            } else {
                GPU_PRIORITY_MAX_PRECISION
            };
            o.experimental_flags = GPU_FLAG_ENABLE_QUANT | GPU_FLAG_CL_ONLY;
            let d = NonNull::new((self.api.gpu_create)(&raw const o)).ok_or(Error::Delegate)?;
            self.delegate = Some(d);
            (self.api.options_add_delegate)(self.options.as_ptr(), d.as_ptr());
        }
        Ok(())
    }

    fn raw_interpreter(&self) -> Ptr {
        self.raw.map_or(std::ptr::null_mut(), NonNull::as_ptr)
    }

    pub fn inputs(&self) -> usize {
        // SAFETY: live interpreter.
        usize::try_from(unsafe { (self.api.input_count)(self.raw_interpreter()) }).unwrap_or(0)
    }

    pub fn outputs(&self) -> usize {
        // SAFETY: live interpreter.
        usize::try_from(unsafe { (self.api.output_count)(self.raw_interpreter()) }).unwrap_or(0)
    }

    pub fn input(&mut self, index: usize) -> Option<TensorMut<'_>> {
        let i = i32::try_from(index).ok()?;
        // SAFETY: live interpreter; the index is checked by the library.
        let t = NonNull::new(unsafe { (self.api.input_tensor)(self.raw_interpreter(), i) })?;
        Some(TensorMut(Tensor {
            api: &self.api,
            raw: t,
        }))
    }

    pub fn output(&self, index: usize) -> Option<Tensor<'_>> {
        let i = i32::try_from(index).ok()?;
        // SAFETY: as for `input`.
        let t = NonNull::new(unsafe { (self.api.output_tensor)(self.raw_interpreter(), i) })?;
        Some(Tensor {
            api: &self.api,
            raw: t,
        })
    }

    pub fn invoke(&mut self) -> Result<(), Error> {
        // SAFETY: live interpreter with allocated tensors.
        if unsafe { (self.api.invoke)(self.raw_interpreter()) } == 0 {
            Ok(())
        } else {
            Err(Error::Invoke)
        }
    }
}

impl Drop for Interpreter {
    fn drop(&mut self) {
        // SAFETY: each object was created by the library and is deleted
        // once, the interpreter before the delegate it uses.
        unsafe {
            if let Some(i) = self.raw {
                (self.api.interpreter_delete)(i.as_ptr());
            }
            if let Some(d) = self.delegate {
                (self.api.gpu_delete)(d.as_ptr());
            }
            (self.api.options_delete)(self.options.as_ptr());
            (self.api.model_delete)(self.model.as_ptr());
        }
    }
}

/// A tensor of a live interpreter.
pub struct Tensor<'a> {
    api: &'a Api,
    raw: NonNull<c_void>,
}

impl Tensor<'_> {
    pub fn element_type(&self) -> ElementType {
        // SAFETY: live tensor.
        ElementType::from_raw(unsafe { (self.api.tensor_type)(self.raw.as_ptr()) })
    }

    pub fn shape(&self) -> Vec<usize> {
        // SAFETY: live tensor; dims are read within its rank.
        unsafe {
            let n = (self.api.tensor_num_dims)(self.raw.as_ptr());
            (0..n)
                .map(|d| usize::try_from((self.api.tensor_dim)(self.raw.as_ptr(), d)).unwrap_or(0))
                .collect()
        }
    }

    pub fn name(&self) -> String {
        // SAFETY: live tensor; the name is a NUL-terminated string or null.
        unsafe {
            let p = (self.api.tensor_name)(self.raw.as_ptr());
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }

    /// Scale and zero point of a quantised tensor (scale 0 when it is not).
    pub fn quantization(&self) -> (f32, i32) {
        // SAFETY: live tensor.
        let q = unsafe { (self.api.tensor_quant)(self.raw.as_ptr()) };
        (q.scale, q.zero_point)
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the data pointer covers byte_size bytes while the
        // interpreter lives and is not invoked, which the borrow ensures.
        unsafe {
            let p = (self.api.tensor_data)(self.raw.as_ptr());
            let n = (self.api.tensor_byte_size)(self.raw.as_ptr());
            if p.is_null() {
                &[]
            } else {
                std::slice::from_raw_parts(p.cast::<u8>(), n)
            }
        }
    }

    /// The values as f32, dequantising 8-bit tensors.
    pub fn to_f32(&self) -> Vec<f32> {
        let b = self.bytes();
        let (scale, zero) = self.quantization();
        #[allow(
            clippy::cast_precision_loss,
            reason = "8-bit values and zero points are exact in f32"
        )]
        match self.element_type() {
            ElementType::Float32 => b
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_ne_bytes(*c))
                .collect(),
            ElementType::UInt8 => b
                .iter()
                .map(|&v| (f32::from(v) - zero as f32) * scale)
                .collect(),
            ElementType::Int8 => b
                .iter()
                .map(|&v| (f32::from(i8::from_ne_bytes([v])) - zero as f32) * scale)
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// An input tensor, which can be written.
pub struct TensorMut<'a>(Tensor<'a>);

impl<'a> std::ops::Deref for TensorMut<'a> {
    type Target = Tensor<'a>;
    fn deref(&self) -> &Tensor<'a> {
        &self.0
    }
}

impl TensorMut<'_> {
    pub fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        let t = &self.0;
        // SAFETY: live tensor; its data pointer covers byte_size bytes, and
        // `&mut self` keeps every other view of it from existing.
        unsafe {
            let len = (t.api.tensor_byte_size)(t.raw.as_ptr());
            let dst = (t.api.tensor_data)(t.raw.as_ptr()).cast::<u8>();
            if dst.is_null() || len != data.len() {
                return Err(Error::Shape {
                    expected: len,
                    got: data.len(),
                });
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), dst, len);
        }
        Ok(())
    }
}
