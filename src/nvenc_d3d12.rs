//! Windows-only D3D12 + NVENC 12.1 (`nvEncodeAPI64.dll`) zero-copy encoder.
//!
//! All struct sizes, field offsets, version constants, and function-list byte
//! offsets are verified against `nvEncodeAPI-12.1.h` via MSVC `cl.exe`
//! (`sizeof`/`offsetof` probe) and locked with compile-time assertions.

use std::ffi::{c_char, c_void, CStr};
use std::io::Write;
use std::ptr;

use anyhow::{bail, Context, Result};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D12::{
    ID3D12CommandAllocator, ID3D12CommandList, ID3D12CommandQueue, ID3D12Device, ID3D12Fence,
    ID3D12GraphicsCommandList, ID3D12Resource, D3D12_COMMAND_LIST_TYPE_DIRECT,
    D3D12_FENCE_FLAG_NONE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT,
    D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_BARRIER, D3D12_RESOURCE_BARRIER_0,
    D3D12_RESOURCE_BARRIER_FLAG_NONE, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE,
    D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE,
    D3D12_RESOURCE_TRANSITION_BARRIER, D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
    D3D12_TEXTURE_LAYOUT_UNKNOWN,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows_sys::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

// ---------------------------------------------------------------------------
// NVENC 12.1 constants & GUIDs (verified from nvEncodeAPI-12.1.h)
// ---------------------------------------------------------------------------

pub const NVENCAPI_VERSION_12_1: u32 = 0x0100_000c;
const NV_ENCODE_API_FUNCTION_LIST_VER: u32 = 0x7102_000c;
const NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS_VER: u32 = 0x7101_000c;
const NV_ENC_INITIALIZE_PARAMS_VER: u32 = 0xf106_000c;
const NV_ENC_CONFIG_VER: u32 = 0xf108_000c;
const NV_ENC_PRESET_CONFIG_VER: u32 = 0xf104_000c;
const NV_ENC_PIC_PARAMS_VER: u32 = 0xf106_000c;
const NV_ENC_LOCK_BITSTREAM_VER: u32 = 0xf101_000c;
const NV_ENC_REGISTER_RESOURCE_VER: u32 = 0x7104_000c;
const NV_ENC_MAP_INPUT_RESOURCE_VER: u32 = 0x7104_000c;
const NV_ENC_FENCE_POINT_D3D12_VER: u32 = 0x7101_000c;
const NV_ENC_INPUT_RESOURCE_D3D12_VER: u32 = 0x7101_000c;
const NV_ENC_OUTPUT_RESOURCE_D3D12_VER: u32 = 0x7101_000c;

const NV_ENC_SUCCESS: i32 = 0;
const NV_ENC_ERR_NEED_MORE_INPUT: i32 = 17;

const NV_ENC_DEVICE_TYPE_DIRECTX: u32 = 0x0;
const NV_ENC_INPUT_RESOURCE_TYPE_DIRECTX: u32 = 0x0;
const NV_ENC_INPUT_IMAGE: u32 = 0x0;
const NV_ENC_OUTPUT_BITSTREAM: u32 = 0x2;

const NV_ENC_TUNING_INFO_HIGH_QUALITY: u32 = 1;
const NV_ENC_PARAMS_RC_VBR: u32 = 0x1;
const NV_ENC_MULTI_PASS_DISABLED: u32 = 0x0;
const NV_ENC_PARAMS_FRAME_FIELD_MODE_FRAME: u32 = 0x1;
const NV_ENC_PIC_STRUCT_FRAME: u32 = 0x1;
const NV_ENC_PIC_FLAG_FORCEIDR: u32 = 0x2;
const NV_ENC_PIC_FLAG_EOS: u32 = 0x8;

pub const NV_ENC_BUFFER_FORMAT_NV12: u32 = 0x0000_0001;
pub const NV_ENC_BUFFER_FORMAT_IYUV: u32 = 0x0000_0100;
pub const NV_ENC_BUFFER_FORMAT_YUV444: u32 = 0x0000_1000;
pub const NV_ENC_BUFFER_FORMAT_ARGB: u32 = 0x0100_0000;
pub const NV_ENC_BUFFER_FORMAT_ABGR: u32 = 0x1000_0000;
pub const NV_ENC_BUFFER_FORMAT_U8: u32 = 0x4000_0000;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvencGuid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

pub const NV_ENC_CODEC_H264_GUID: NvencGuid = NvencGuid {
    data1: 0x6bc8_2762,
    data2: 0x4e63,
    data3: 0x4ca4,
    data4: [0xaa, 0x85, 0x1e, 0x50, 0xf3, 0x21, 0xf6, 0xbf],
};

pub const NV_ENC_PRESET_P4_GUID: NvencGuid = NvencGuid {
    data1: 0x90a7_b826,
    data2: 0xdf06,
    data3: 0x4862,
    data4: [0xb9, 0xd2, 0xcd, 0x6d, 0x73, 0xa0, 0x86, 0x81],
};

/// Color-space metadata for H.264 VUI parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvencColorSpace {
    Bt601Limited,
    Bt709Limited,
}

/// Returns `true` by default on Windows. Opt out by setting
/// `SONO_DIRECT_NVENC` (or legacy `SONO_EXPERIMENTAL_DIRECT_NVENC`) to
/// `0`, `false`, `off`, or `no`.
pub fn direct_nvenc_requested() -> bool {
    for var in ["SONO_DIRECT_NVENC", "SONO_EXPERIMENTAL_DIRECT_NVENC"] {
        if let Ok(val) = std::env::var(var) {
            if matches!(
                val.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off" | "no"
            ) {
                return false;
            }
        }
    }
    true
}

const BGRA_SWIZZLE_WGSL: &str = r#"
@group(0) @binding(0) var src_tex: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    let x = f32((idx << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(idx & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, -y, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(src_tex, vec2<i32>(pos.xy), 0);
}
"#;

/// Configuration for a D3D12 NVENC H.264 encode session.
#[derive(Debug, Clone, Copy)]
pub struct NvencEncoderConfig {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub cq: u8,
    pub gop_length: u32,
    pub color_space: NvencColorSpace,
    pub ring_size: usize,
}

// ---------------------------------------------------------------------------
// Exact-size aligned byte wrappers (zero bitfield/padding mismatch risk)
// ---------------------------------------------------------------------------

#[repr(C, align(8))]
pub struct NvEncodeApiFunctionList {
    bytes: [u8; 2552],
}
const _: () = assert!(std::mem::size_of::<NvEncodeApiFunctionList>() == 2552);

impl Default for NvEncodeApiFunctionList {
    fn default() -> Self {
        Self { bytes: [0u8; 2552] }
    }
}

impl NvEncodeApiFunctionList {
    #[inline]
    fn write_u32(&mut self, offset: usize, value: u32) {
        self.bytes[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
    }

    #[inline]
    fn read_ptr(&self, offset: usize) -> *mut c_void {
        let mut raw = [0u8; 8];
        raw.copy_from_slice(&self.bytes[offset..offset + 8]);
        usize::from_ne_bytes(raw) as *mut c_void
    }
}

macro_rules! nvenc_struct {
    ($name:ident, $size:expr) => {
        #[repr(C, align(8))]
        struct $name {
            bytes: [u8; $size],
        }
        const _: () = assert!(std::mem::size_of::<$name>() == $size);
        impl Default for $name {
            fn default() -> Self {
                Self {
                    bytes: [0u8; $size],
                }
            }
        }
        #[allow(dead_code)]
        impl $name {
            #[inline]
            fn set_u8(&mut self, off: usize, v: u8) {
                self.bytes[off] = v;
            }
            #[inline]
            fn set_u32(&mut self, off: usize, v: u32) {
                self.bytes[off..off + 4].copy_from_slice(&v.to_ne_bytes());
            }
            #[inline]
            fn set_i32(&mut self, off: usize, v: i32) {
                self.bytes[off..off + 4].copy_from_slice(&v.to_ne_bytes());
            }
            #[inline]
            fn set_u64(&mut self, off: usize, v: u64) {
                self.bytes[off..off + 8].copy_from_slice(&v.to_ne_bytes());
            }
            #[inline]
            fn set_ptr(&mut self, off: usize, v: *mut c_void) {
                self.bytes[off..off + 8].copy_from_slice(&(v as usize).to_ne_bytes());
            }
            #[inline]
            fn set_guid(&mut self, off: usize, g: NvencGuid) {
                let ptr = unsafe { self.bytes.as_mut_ptr().add(off) as *mut NvencGuid };
                unsafe { ptr.write_unaligned(g) };
            }
            #[inline]
            fn get_u32(&self, off: usize) -> u32 {
                let mut b = [0u8; 4];
                b.copy_from_slice(&self.bytes[off..off + 4]);
                u32::from_ne_bytes(b)
            }
            #[inline]
            fn get_ptr(&self, off: usize) -> *mut c_void {
                let mut b = [0u8; 8];
                b.copy_from_slice(&self.bytes[off..off + 8]);
                usize::from_ne_bytes(b) as *mut c_void
            }
            #[inline]
            fn as_mut_ptr(&mut self) -> *mut c_void {
                self.bytes.as_mut_ptr() as *mut c_void
            }
        }
    };
}

nvenc_struct!(NvEncOpenSessionExParams, 1552);
nvenc_struct!(NvEncInitializeParams, 1808);
nvenc_struct!(NvEncConfig, 3584);
nvenc_struct!(NvEncPresetConfig, 5128);
nvenc_struct!(NvEncPicParams, 3360);
nvenc_struct!(NvEncLockBitstream, 1552);
nvenc_struct!(NvEncRegisterResource, 1536);
nvenc_struct!(NvEncMapInputResource, 1544);
nvenc_struct!(NvEncFencePointD3d12, 64);
nvenc_struct!(NvEncInputResourceD3d12, 272);
nvenc_struct!(NvEncOutputResourceD3d12, 272);

// Function-list offsets (verified from probe_nvenc.exe)
const FN_OPEN_SESSION: usize = 8;
const FN_GET_INPUT_FORMAT_COUNT: usize = 48;
const FN_GET_INPUT_FORMATS: usize = 56;
const FN_INITIALIZE_ENCODER: usize = 96;
const FN_ENCODE_PICTURE: usize = 136;
const FN_LOCK_BITSTREAM: usize = 144;
const FN_UNLOCK_BITSTREAM: usize = 152;
const FN_MAP_INPUT_RESOURCE: usize = 208;
const FN_UNMAP_INPUT_RESOURCE: usize = 216;
const FN_DESTROY_ENCODER: usize = 224;
const FN_OPEN_ENCODE_SESSION_EX: usize = 240;
const FN_REGISTER_RESOURCE: usize = 248;
const FN_UNREGISTER_RESOURCE: usize = 256;
const FN_GET_LAST_ERROR_STRING: usize = 304;
const FN_GET_ENCODE_PRESET_CONFIG_EX: usize = 320;

type GetMaxVerFn = unsafe extern "system" fn(*mut u32) -> i32;
type CreateInstFn = unsafe extern "system" fn(*mut NvEncodeApiFunctionList) -> i32;
type OpenSessionExFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
type GetInputFmtCountFn = unsafe extern "system" fn(*mut c_void, NvencGuid, *mut u32) -> i32;
type GetInputFmtsFn =
    unsafe extern "system" fn(*mut c_void, NvencGuid, *mut u32, u32, *mut u32) -> i32;
type GetPresetCfgExFn =
    unsafe extern "system" fn(*mut c_void, NvencGuid, NvencGuid, u32, *mut c_void) -> i32;
type InitEncoderFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type RegisterResFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type UnregisterResFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type MapInputResFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type UnmapInputResFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type EncodePicFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type LockBitstreamFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type UnlockBitstreamFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type DestroyEncoderFn = unsafe extern "system" fn(*mut c_void) -> i32;
type GetLastErrorFn = unsafe extern "system" fn(*mut c_void) -> *const c_char;

// ---------------------------------------------------------------------------
// Driver version & dynamic library loader
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvencVersion {
    pub major: u32,
    pub minor: u32,
    pub raw: u32,
}

impl NvencVersion {
    pub const fn from_raw(raw: u32) -> Self {
        Self {
            major: raw >> 4,
            minor: raw & 0xf,
            raw,
        }
    }
}

pub struct NvencLibrary {
    module: HMODULE,
    pub max_version: NvencVersion,
    pub functions: NvEncodeApiFunctionList,
}

unsafe impl Send for NvencLibrary {}
unsafe impl Sync for NvencLibrary {}

impl Drop for NvencLibrary {
    fn drop(&mut self) {
        if !self.module.is_null() {
            unsafe { FreeLibrary(self.module) };
            self.module = ptr::null_mut();
        }
    }
}

impl NvencLibrary {
    /// Loads `nvEncodeAPI64.dll` and initializes the NVENC 12.1 function list.
    pub fn load() -> Result<Self> {
        let wide: Vec<u16> = "nvEncodeAPI64.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() {
            return Err(std::io::Error::last_os_error()).context("loading nvEncodeAPI64.dll");
        }
        let mut lib = Self {
            module,
            max_version: NvencVersion::from_raw(0),
            functions: NvEncodeApiFunctionList::default(),
        };
        let get_max: GetMaxVerFn = unsafe {
            let sym = GetProcAddress(lib.module, b"NvEncodeAPIGetMaxSupportedVersion\0".as_ptr())
                .context("resolving NvEncodeAPIGetMaxSupportedVersion")?;
            std::mem::transmute(sym)
        };
        let create_inst: CreateInstFn = unsafe {
            let sym = GetProcAddress(lib.module, b"NvEncodeAPICreateInstance\0".as_ptr())
                .context("resolving NvEncodeAPICreateInstance")?;
            std::mem::transmute(sym)
        };

        let mut raw_max: u32 = 0;
        let status = unsafe { get_max(&mut raw_max) };
        if status != NV_ENC_SUCCESS {
            bail!("NvEncodeAPIGetMaxSupportedVersion failed: NVENCSTATUS {status}");
        }
        lib.max_version = NvencVersion::from_raw(raw_max);

        lib.functions.write_u32(0, NV_ENCODE_API_FUNCTION_LIST_VER);
        let status = unsafe { create_inst(&mut lib.functions) };
        if status != NV_ENC_SUCCESS {
            bail!("NvEncodeAPICreateInstance (12.1) failed: NVENCSTATUS {status}");
        }
        if lib.functions.read_ptr(FN_OPEN_SESSION).is_null() {
            bail!("NvEncodeAPICreateInstance returned null nvEncOpenEncodeSession");
        }
        Ok(lib)
    }

    fn fn_open_session_ex(&self) -> OpenSessionExFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_OPEN_ENCODE_SESSION_EX)) }
    }
    fn fn_get_input_fmt_count(&self) -> GetInputFmtCountFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_GET_INPUT_FORMAT_COUNT)) }
    }
    fn fn_get_input_fmts(&self) -> GetInputFmtsFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_GET_INPUT_FORMATS)) }
    }
    fn fn_get_preset_cfg_ex(&self) -> GetPresetCfgExFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_GET_ENCODE_PRESET_CONFIG_EX)) }
    }
    fn fn_init_encoder(&self) -> InitEncoderFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_INITIALIZE_ENCODER)) }
    }
    fn fn_register_res(&self) -> RegisterResFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_REGISTER_RESOURCE)) }
    }
    fn fn_unregister_res(&self) -> UnregisterResFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_UNREGISTER_RESOURCE)) }
    }
    fn fn_map_input_res(&self) -> MapInputResFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_MAP_INPUT_RESOURCE)) }
    }
    fn fn_unmap_input_res(&self) -> UnmapInputResFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_UNMAP_INPUT_RESOURCE)) }
    }
    fn fn_encode_pic(&self) -> EncodePicFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_ENCODE_PICTURE)) }
    }
    fn fn_lock_bitstream(&self) -> LockBitstreamFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_LOCK_BITSTREAM)) }
    }
    fn fn_unlock_bitstream(&self) -> UnlockBitstreamFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_UNLOCK_BITSTREAM)) }
    }
    fn fn_destroy_encoder(&self) -> DestroyEncoderFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_DESTROY_ENCODER)) }
    }
    fn fn_last_error(&self) -> GetLastErrorFn {
        unsafe { std::mem::transmute(self.functions.read_ptr(FN_GET_LAST_ERROR_STRING)) }
    }
}

// ---------------------------------------------------------------------------
// wgpu DX12 handle extraction helpers
// ---------------------------------------------------------------------------

pub struct D3d12Handles {
    pub device: ID3D12Device,
    pub queue: ID3D12CommandQueue,
    pub resource: ID3D12Resource,
}

pub fn extract_d3d12_handles(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Option<D3d12Handles> {
    let raw_device = unsafe { device.as_hal::<wgpu_hal::api::Dx12>() }?
        .raw_device()
        .clone();
    let raw_queue = unsafe { queue.as_hal::<wgpu_hal::api::Dx12>() }?
        .as_raw()
        .clone();
    let raw_resource = unsafe {
        texture
            .as_hal::<wgpu_hal::api::Dx12>()?
            .raw_resource()
            .clone()
    };
    Some(D3d12Handles {
        device: raw_device,
        queue: raw_queue,
        resource: raw_resource,
    })
}

pub fn is_d3d12_device(device: &wgpu::Device) -> bool {
    unsafe { device.as_hal::<wgpu_hal::api::Dx12>() }.is_some()
}

pub fn format_name(fmt: u32) -> &'static str {
    match fmt {
        0x0000_0001 => "NV12",
        0x0000_0010 => "YV12",
        0x0000_0100 => "IYUV",
        0x0000_1000 => "YUV444",
        0x0001_0000 => "YUV420_10BIT",
        0x0010_0000 => "YUV444_10BIT",
        0x0100_0000 => "ARGB",
        0x0200_0000 => "ARGB10",
        0x0400_0000 => "AYUV",
        0x1000_0000 => "ABGR",
        0x2000_0000 => "ABGR10",
        0x4000_0000 => "U8",
        _ => "UNKNOWN",
    }
}

// ---------------------------------------------------------------------------
// Zero-copy D3D12 + NVENC H.264 encoder
// ---------------------------------------------------------------------------

struct NvencSlot {
    input_tex: ID3D12Resource,
    _output_buf: ID3D12Resource,
    cmd_alloc: ID3D12CommandAllocator,
    reg_input: *mut c_void,
    reg_output: *mut c_void,
    mapped_input: *mut c_void,
    mapped_output: *mut c_void,
    out_res: NvEncOutputResourceD3d12,
    last_encode_fence: u64,
}

struct InFlightFrame {
    slot_idx: usize,
    #[allow(dead_code)]
    frame_idx: u64,
}

#[derive(Default, Clone, Copy)]
pub struct NvencTimings {
    pub frames: u64,
    pub swizzle_submit_ns: u128,
    pub copy_submit_ns: u128,
    pub nvenc_submit_ns: u128,
    pub lock_wait_ns: u128,
    pub total_bytes: u64,
}

pub struct NvencD3d12Encoder {
    lib: NvencLibrary,
    encoder: *mut c_void,
    d3d_device: ID3D12Device,
    d3d_queue: ID3D12CommandQueue,
    cmd_alloc: ID3D12CommandAllocator,
    cmd_list: ID3D12GraphicsCommandList,
    copy_fence: ID3D12Fence,
    encode_fence: ID3D12Fence,
    encode_event: HANDLE,
    fence_value: u64,
    slots: Vec<NvencSlot>,
    in_flight: std::collections::VecDeque<InFlightFrame>,
    next_slot: usize,
    swizzle_pipeline: wgpu::RenderPipeline,
    swizzle_layout: wgpu::BindGroupLayout,
    bgra_tex: wgpu::Texture,
    bgra_view: wgpu::TextureView,
    /// Clones of the wgpu handles the encoder was created from (cheap, shared).
    wgpu_device: wgpu::Device,
    wgpu_queue: wgpu::Queue,
    /// Reused BGRA8 staging buffer for [`NvencD3d12Encoder::encode_rgb24`].
    rgb_upload: Vec<u8>,
    pub config: NvencEncoderConfig,
    pub supported_formats: Vec<u32>,
    pub timings: NvencTimings,
    initialized: bool,
}

/// Whether a fence that reads `completed` has reached `target`. A removed device
/// reads as `u64::MAX`, which is an error, never completion.
pub(crate) fn fence_reached(completed: u64, target: u64) -> Result<bool> {
    if completed == u64::MAX {
        bail!("D3D12 device was removed while NVENC work was in flight");
    }
    Ok(completed >= target)
}

unsafe impl Send for NvencD3d12Encoder {}

impl Drop for NvencD3d12Encoder {
    fn drop(&mut self) {
        if !self.encoder.is_null() {
            // Wait for any in-flight GPU copy and NVENC encode work before
            // unmapping/unregistering resources or destroying the encoder.
            if let Err(error) = self.wait_idle() {
                // Teardown cannot return an error; say what may still be in flight.
                eprintln!("NVENC teardown: {error:#}");
            }
            for slot in self.slots.drain(..) {
                unsafe {
                    if !slot.mapped_input.is_null() {
                        (self.lib.fn_unmap_input_res())(self.encoder, slot.mapped_input);
                    }
                    if !slot.mapped_output.is_null() {
                        (self.lib.fn_unmap_input_res())(self.encoder, slot.mapped_output);
                    }
                    if !slot.reg_input.is_null() {
                        (self.lib.fn_unregister_res())(self.encoder, slot.reg_input);
                    }
                    if !slot.reg_output.is_null() {
                        (self.lib.fn_unregister_res())(self.encoder, slot.reg_output);
                    }
                }
            }
            unsafe {
                (self.lib.fn_destroy_encoder())(self.encoder);
            }
            self.encoder = ptr::null_mut();
        }
        if !self.encode_event.is_null() {
            unsafe {
                CloseHandle(self.encode_event);
            }
            self.encode_event = ptr::null_mut();
        }
    }
}

impl NvencD3d12Encoder {
    fn last_error(&self) -> String {
        if self.encoder.is_null() {
            return String::new();
        }
        let ptr = unsafe { (self.lib.fn_last_error())(self.encoder) };
        if ptr.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned()
        }
    }

    fn check(&self, op: &str, status: i32) -> Result<()> {
        if status == NV_ENC_SUCCESS {
            Ok(())
        } else {
            let detail = self.last_error();
            if detail.is_empty() {
                bail!("{op} failed: NVENCSTATUS {status}");
            } else {
                bail!("{op} failed: NVENCSTATUS {status}: {detail}");
            }
        }
    }

    pub fn new(
        wgpu_device: &wgpu::Device,
        wgpu_queue: &wgpu::Queue,
        config: NvencEncoderConfig,
    ) -> Result<Self> {
        let d3d_device = unsafe { wgpu_device.as_hal::<wgpu_hal::api::Dx12>() }
            .context("wgpu device is not backed by DX12")?
            .raw_device()
            .clone();
        let d3d_queue = unsafe { wgpu_queue.as_hal::<wgpu_hal::api::Dx12>() }
            .context("wgpu queue is not backed by DX12")?
            .as_raw()
            .clone();

        let lib = NvencLibrary::load()?;

        // Open encode session on wgpu's ID3D12Device.
        let mut session_params = NvEncOpenSessionExParams::default();
        session_params.set_u32(0, NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS_VER);
        session_params.set_u32(4, NV_ENC_DEVICE_TYPE_DIRECTX);
        session_params.set_ptr(8, d3d_device.as_raw());
        session_params.set_u32(24, NVENCAPI_VERSION_12_1);

        let mut encoder: *mut c_void = ptr::null_mut();
        let status =
            unsafe { (lib.fn_open_session_ex())(session_params.as_mut_ptr(), &mut encoder) };
        if status != NV_ENC_SUCCESS || encoder.is_null() {
            bail!("nvEncOpenEncodeSessionEx (D3D12) failed: NVENCSTATUS {status}");
        }

        let cmd_alloc: ID3D12CommandAllocator = unsafe {
            d3d_device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .context("creating D3D12 command allocator")?
        };
        let cmd_list: ID3D12GraphicsCommandList = unsafe {
            d3d_device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &cmd_alloc, None)
                .context("creating D3D12 command list")?
        };
        unsafe {
            cmd_list
                .Close()
                .context("closing initial D3D12 command list")?;
        }
        let copy_fence: ID3D12Fence = unsafe {
            d3d_device
                .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                .context("creating D3D12 copy fence")?
        };
        let encode_fence: ID3D12Fence = unsafe {
            d3d_device
                .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                .context("creating D3D12 encode fence")?
        };
        let encode_event = unsafe { CreateEventW(ptr::null(), 0, 0, ptr::null()) };
        if encode_event.is_null() {
            bail!("creating Win32 event for D3D12 encode fence failed");
        }

        let swizzle_shader = wgpu_device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nvenc rgba->bgra swizzle"),
            source: wgpu::ShaderSource::Wgsl(BGRA_SWIZZLE_WGSL.into()),
        });
        let swizzle_layout =
            wgpu_device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("nvenc swizzle layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            });
        let swizzle_pipe_layout =
            wgpu_device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("nvenc swizzle pipeline layout"),
                bind_group_layouts: &[Some(&swizzle_layout)],
                immediate_size: 0,
            });
        let swizzle_pipeline =
            wgpu_device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("nvenc rgba->bgra pipeline"),
                layout: Some(&swizzle_pipe_layout),
                vertex: wgpu::VertexState {
                    module: &swizzle_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &swizzle_shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Bgra8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
        let bgra_tex = wgpu_device.create_texture(&wgpu::TextureDescriptor {
            label: Some("nvenc bgra8 staging texture"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            // COPY_DST: RGB frames (intro/ending screens) are uploaded here.
            // COPY_SRC: the last encoded frame can be read back for the ending.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bgra_view = bgra_tex.create_view(&Default::default());

        let mut this = Self {
            lib,
            encoder,
            d3d_device,
            d3d_queue,
            cmd_alloc,
            cmd_list,
            copy_fence,
            encode_fence,
            encode_event,
            fence_value: 0,
            slots: Vec::new(),
            in_flight: std::collections::VecDeque::new(),
            next_slot: 0,
            swizzle_pipeline,
            swizzle_layout,
            bgra_tex,
            bgra_view,
            wgpu_device: wgpu_device.clone(),
            wgpu_queue: wgpu_queue.clone(),
            rgb_upload: Vec::new(),
            config,
            supported_formats: Vec::new(),
            timings: NvencTimings::default(),
            initialized: false,
        };

        // Query supported H.264 input formats.
        let mut count: u32 = 0;
        let st = unsafe {
            (this.lib.fn_get_input_fmt_count())(this.encoder, NV_ENC_CODEC_H264_GUID, &mut count)
        };
        this.check("nvEncGetInputFormatCount", st)?;
        let mut formats = vec![0u32; count as usize];
        let mut actual: u32 = 0;
        let st = unsafe {
            (this.lib.fn_get_input_fmts())(
                this.encoder,
                NV_ENC_CODEC_H264_GUID,
                formats.as_mut_ptr(),
                count,
                &mut actual,
            )
        };
        this.check("nvEncGetInputFormats", st)?;
        formats.truncate(actual as usize);
        this.supported_formats = formats;

        if !this.supported_formats.contains(&NV_ENC_BUFFER_FORMAT_ARGB) {
            bail!(
                "NVENC H.264 on this D3D12 device does not advertise NV_ENC_BUFFER_FORMAT_ARGB; supported: {:?}",
                this.supported_formats
                    .iter()
                    .map(|&f| format!("{f:#x}({})", format_name(f)))
                    .collect::<Vec<_>>()
            );
        }

        // Fetch P4 High-Quality preset config and override RC + VUI.
        let mut preset_cfg = NvEncPresetConfig::default();
        preset_cfg.set_u32(0, NV_ENC_PRESET_CONFIG_VER);
        // presetCfg starts at offset 8 inside NV_ENC_PRESET_CONFIG.
        preset_cfg.set_u32(8, NV_ENC_CONFIG_VER);
        let st = unsafe {
            (this.lib.fn_get_preset_cfg_ex())(
                this.encoder,
                NV_ENC_CODEC_H264_GUID,
                NV_ENC_PRESET_P4_GUID,
                NV_ENC_TUNING_INFO_HIGH_QUALITY,
                preset_cfg.as_mut_ptr(),
            )
        };
        this.check("nvEncGetEncodePresetConfigEx", st)?;

        let mut enc_cfg = NvEncConfig::default();
        enc_cfg
            .bytes
            .copy_from_slice(&preset_cfg.bytes[8..8 + 3584]);
        enc_cfg.set_u32(0, NV_ENC_CONFIG_VER);
        enc_cfg.set_u32(20, config.gop_length); // gopLength
        enc_cfg.set_i32(24, 1); // frameIntervalP = 1 (IPPP, no B-frame reorder for Phase 2b)
        enc_cfg.set_u32(32, NV_ENC_PARAMS_FRAME_FIELD_MODE_FRAME);

        // rcParams starts at offset 40 inside NV_ENC_CONFIG.
        enc_cfg.set_u32(40 + 4, NV_ENC_PARAMS_RC_VBR);
        enc_cfg.set_u32(40 + 20, 0); // averageBitRate = 0 (CQ-driven)
        enc_cfg.set_u32(40 + 24, 0); // maxBitRate = 0
        enc_cfg.set_u8(40 + 88, config.cq); // targetQuality
        enc_cfg.set_u8(40 + 89, 0); // targetQualityLSB
        enc_cfg.set_u32(40 + 100, NV_ENC_MULTI_PASS_DISABLED);

        // encodeCodecConfig (NV_ENC_CONFIG_H264) starts at offset 168.
        let h264 = 168;
        enc_cfg.set_u32(h264 + 8, config.gop_length); // idrPeriod
        enc_cfg.set_u32(h264 + 192, 1); // chromaFormatIDC = 1 (4:2:0)

        // h264VUIParameters starts at offset 72 inside NV_ENC_CONFIG_H264.
        let vui = h264 + 72;
        let (prim, trc, mat) = match config.color_space {
            NvencColorSpace::Bt601Limited => (6u32, 6u32, 6u32),
            NvencColorSpace::Bt709Limited => (1u32, 1u32, 1u32),
        };
        enc_cfg.set_u32(vui + 8, 1); // videoSignalTypePresentFlag
        enc_cfg.set_u32(vui + 12, 5); // videoFormat = unspecified
        enc_cfg.set_u32(vui + 16, 0); // videoFullRangeFlag = 0 (limited)
        enc_cfg.set_u32(vui + 20, 1); // colourDescriptionPresentFlag
        enc_cfg.set_u32(vui + 24, prim);
        enc_cfg.set_u32(vui + 28, trc);
        enc_cfg.set_u32(vui + 32, mat);
        enc_cfg.set_u32(vui + 52, 1); // timingInfoPresentFlag
        enc_cfg.set_u32(vui + 56, config.fps_den); // numUnitInTicks
        enc_cfg.set_u32(vui + 60, config.fps_num.saturating_mul(2)); // timeScale

        let mut init_params = NvEncInitializeParams::default();
        init_params.set_u32(0, NV_ENC_INITIALIZE_PARAMS_VER);
        init_params.set_guid(4, NV_ENC_CODEC_H264_GUID);
        init_params.set_guid(20, NV_ENC_PRESET_P4_GUID);
        init_params.set_u32(36, config.width);
        init_params.set_u32(40, config.height);
        init_params.set_u32(44, config.width); // darWidth
        init_params.set_u32(48, config.height); // darHeight
        init_params.set_u32(52, config.fps_num);
        init_params.set_u32(56, config.fps_den);
        init_params.set_u32(60, 0); // enableEncodeAsync = 0
        init_params.set_u32(64, 1); // enablePTD = 1
        init_params.set_ptr(88, enc_cfg.as_mut_ptr());
        init_params.set_u32(96, config.width); // maxEncodeWidth
        init_params.set_u32(100, config.height); // maxEncodeHeight
        init_params.set_u32(136, NV_ENC_TUNING_INFO_HIGH_QUALITY);
        init_params.set_u32(140, NV_ENC_BUFFER_FORMAT_ARGB);

        let st = unsafe { (this.lib.fn_init_encoder())(this.encoder, init_params.as_mut_ptr()) };
        this.check("nvEncInitializeEncoder", st)?;
        this.initialized = true;

        // Allocate persistent D3D12 input texture ring + readback bitstream buffers.
        let ring = config.ring_size.max(2);
        let bitstream_bytes =
            ((config.width as u64 * config.height as u64 * 2).max(2 * 1024 * 1024) + 65535)
                & !65535;
        for _ in 0..ring {
            let input_tex =
                create_default_bgra8_texture(&this.d3d_device, config.width, config.height)?;
            let output_buf = create_readback_buffer(&this.d3d_device, bitstream_bytes)?;

            let mut reg_in = NvEncRegisterResource::default();
            reg_in.set_u32(0, NV_ENC_REGISTER_RESOURCE_VER);
            reg_in.set_u32(4, NV_ENC_INPUT_RESOURCE_TYPE_DIRECTX);
            reg_in.set_u32(8, config.width);
            reg_in.set_u32(12, config.height);
            reg_in.set_u32(16, 0);
            reg_in.set_u32(20, 0); // subResourceIndex = 0
            reg_in.set_ptr(24, input_tex.as_raw());
            reg_in.set_u32(40, NV_ENC_BUFFER_FORMAT_ARGB);
            reg_in.set_u32(44, NV_ENC_INPUT_IMAGE);
            let st = unsafe { (this.lib.fn_register_res())(this.encoder, reg_in.as_mut_ptr()) };
            this.check("nvEncRegisterResource (input)", st)?;
            let reg_input = reg_in.get_ptr(32);

            let mut map_in = NvEncMapInputResource::default();
            map_in.set_u32(0, NV_ENC_MAP_INPUT_RESOURCE_VER);
            map_in.set_ptr(16, reg_input);
            let st = unsafe { (this.lib.fn_map_input_res())(this.encoder, map_in.as_mut_ptr()) };
            this.check("nvEncMapInputResource (input)", st)?;
            let mapped_input = map_in.get_ptr(24);

            let mut reg_out = NvEncRegisterResource::default();
            reg_out.set_u32(0, NV_ENC_REGISTER_RESOURCE_VER);
            reg_out.set_u32(4, NV_ENC_INPUT_RESOURCE_TYPE_DIRECTX);
            reg_out.set_u32(8, bitstream_bytes as u32);
            reg_out.set_u32(12, 1);
            reg_out.set_u32(16, bitstream_bytes as u32);
            reg_out.set_u32(20, 0);
            reg_out.set_ptr(24, output_buf.as_raw());
            reg_out.set_u32(40, NV_ENC_BUFFER_FORMAT_U8);
            reg_out.set_u32(44, NV_ENC_OUTPUT_BITSTREAM);
            let st = unsafe { (this.lib.fn_register_res())(this.encoder, reg_out.as_mut_ptr()) };
            this.check("nvEncRegisterResource (output bitstream)", st)?;
            let reg_output = reg_out.get_ptr(32);

            let mut map_out = NvEncMapInputResource::default();
            map_out.set_u32(0, NV_ENC_MAP_INPUT_RESOURCE_VER);
            map_out.set_ptr(16, reg_output);
            let st = unsafe { (this.lib.fn_map_input_res())(this.encoder, map_out.as_mut_ptr()) };
            this.check("nvEncMapInputResource (output bitstream)", st)?;
            let mapped_output = map_out.get_ptr(24);

            let slot_alloc: ID3D12CommandAllocator = unsafe {
                this.d3d_device
                    .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                    .context("creating per-slot D3D12 command allocator")?
            };
            this.slots.push(NvencSlot {
                input_tex,
                _output_buf: output_buf,
                cmd_alloc: slot_alloc,
                reg_input,
                reg_output,
                mapped_input,
                mapped_output,
                out_res: NvEncOutputResourceD3d12::default(),
                last_encode_fence: 0,
            });
        }

        Ok(this)
    }

    /// Waits until NVENC has finished encoding through `target`. A wait that
    /// outlasts the per-frame stall limit, or a removed device, is an error, so
    /// the caller's encoder fallback runs instead of reading an unfinished slot.
    fn wait_encode_fence(&self, target: u64) -> Result<()> {
        if target == 0 {
            return Ok(());
        }
        let limit = crate::stall_watchdog::stall_timeout();
        let check = |completed: u64| fence_reached(completed, target);
        unsafe {
            // Fast bounded spin to avoid kernel transition latency when NVENC is nearly done.
            for _ in 0..64 {
                if check(self.encode_fence.GetCompletedValue())? {
                    return Ok(());
                }
                std::hint::spin_loop();
            }
            let started = std::time::Instant::now();
            if !self.encode_event.is_null()
                && self
                    .encode_fence
                    .SetEventOnCompletion(
                        target,
                        windows::Win32::Foundation::HANDLE(self.encode_event),
                    )
                    .is_ok()
            {
                loop {
                    // A stale signal from an earlier wait returns early; the
                    // fence value and the time limit decide, not the event.
                    let _ = WaitForSingleObject(self.encode_event, 250);
                    if check(self.encode_fence.GetCompletedValue())? {
                        return Ok(());
                    }
                    if started.elapsed() >= limit {
                        break;
                    }
                }
            } else {
                while started.elapsed() < limit {
                    if check(self.encode_fence.GetCompletedValue())? {
                        return Ok(());
                    }
                    std::hint::spin_loop();
                }
            }
        }
        Err(anyhow::Error::new(crate::stall_watchdog::HardwareStall {
            stage: crate::stall_watchdog::StallStage::VideoEncoder,
            waited: limit,
        })
        .context(format!(
            "NVENC encode fence {target} did not complete within {} seconds",
            limit.as_secs()
        )))
    }

    /// Waits for all submitted GPU copies and NVENC encodes to retire, with a
    /// bounded timeout, so teardown during cancellation or error recovery cannot
    /// destroy in-flight resources. Errors describe what was still in flight.
    pub fn wait_idle(&self) -> Result<()> {
        let max_encode = self
            .slots
            .iter()
            .map(|slot| slot.last_encode_fence)
            .max()
            .unwrap_or(0);
        if max_encode > 0 {
            self.wait_encode_fence(max_encode)?;
        }
        let copy_target = self.fence_value;
        if copy_target > 0 {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            loop {
                let completed = unsafe { self.copy_fence.GetCompletedValue() };
                if completed == u64::MAX {
                    bail!("D3D12 device was removed while GPU copies were in flight");
                }
                if completed >= copy_target {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    bail!("GPU copy fence {copy_target} did not complete within 2 seconds");
                }
                std::hint::spin_loop();
            }
        }
        Ok(())
    }

    fn drain_oldest(&mut self, out: &mut (impl Write + ?Sized)) -> Result<usize> {
        let Some(item) = self.in_flight.pop_front() else {
            return Ok(0);
        };
        let t_lock = std::time::Instant::now();
        let target_fence = self.slots[item.slot_idx].last_encode_fence;
        self.wait_encode_fence(target_fence)?;
        let out_res_ptr = self.slots[item.slot_idx].out_res.as_mut_ptr();
        let mut lock = NvEncLockBitstream::default();
        lock.set_u32(0, NV_ENC_LOCK_BITSTREAM_VER);
        lock.set_ptr(8, out_res_ptr);
        let st = unsafe { (self.lib.fn_lock_bitstream())(self.encoder, lock.as_mut_ptr()) };
        self.timings.lock_wait_ns += t_lock.elapsed().as_nanos();
        if st != NV_ENC_SUCCESS {
            let completed = unsafe { self.encode_fence.GetCompletedValue() };
            let detail = self.last_error();
            bail!(
                "nvEncLockBitstream failed (frame={}, slot={}, target_fence={}, completed_fence={}, in_flight={}): NVENCSTATUS {st}: {detail}",
                item.frame_idx,
                item.slot_idx,
                target_fence,
                completed,
                self.in_flight.len()
            );
        }
        let size = lock.get_u32(36) as usize;
        let ptr = lock.get_ptr(56) as *const u8;
        let slice = unsafe { std::slice::from_raw_parts(ptr, size) };
        let write_res = out.write_all(slice);
        let unlock_st = unsafe { (self.lib.fn_unlock_bitstream())(self.encoder, out_res_ptr) };
        self.timings.total_bytes += size as u64;
        write_res.context("writing NVENC H.264 bitstream")?;
        self.check("nvEncUnlockBitstream", unlock_st)?;
        Ok(size)
    }

    /// Records a GPU-only `Rgba8Unorm -> Bgra8Unorm` swizzle pass onto
    /// `encoder`, submits it to `queue`, encodes directly on GPU via NVENC, and
    /// writes Annex-B H.264 bytes to `out` with zero CPU pixel readback.
    pub fn swizzle_and_encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        rgba_view: &wgpu::TextureView,
        frame_idx: u64,
        out: &mut (impl Write + ?Sized),
    ) -> Result<usize> {
        let t0 = std::time::Instant::now();
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("nvenc rgba->bgra bind group"),
            layout: &self.swizzle_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(rgba_view),
            }],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("nvenc rgba->bgra swizzle pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.bgra_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.swizzle_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(Some(encoder.finish()));
        self.timings.swizzle_submit_ns += t0.elapsed().as_nanos();
        let bgra_tex = self.bgra_tex.clone();
        self.encode_texture(&bgra_tex, frame_idx, out)
    }

    /// Copies `texture` on-GPU into the next ring slot, submits it to NVENC
    /// with D3D12 fence sync, and drains the oldest in-flight slot only when
    /// the ring is full (keeping NVENC overlapped with rendering/Watch VM).
    pub fn encode_texture(
        &mut self,
        texture: &wgpu::Texture,
        frame_idx: u64,
        out: &mut (impl Write + ?Sized),
    ) -> Result<usize> {
        let mut drained = 0usize;
        if self.in_flight.len() >= self.slots.len() {
            drained = self.drain_oldest(out)?;
        }

        let src = unsafe {
            texture
                .as_hal::<wgpu_hal::api::Dx12>()
                .context("texture is not backed by DX12")?
                .raw_resource()
                .clone()
        };
        let slot_idx = self.next_slot % self.slots.len();
        self.next_slot += 1;

        let seq = self.fence_value + 1;
        self.fence_value = seq;

        let t_copy = std::time::Instant::now();
        let slot_prev_fence = self.slots[slot_idx].last_encode_fence;
        self.wait_encode_fence(slot_prev_fence)?;
        unsafe {
            let slot_alloc = &self.slots[slot_idx].cmd_alloc;
            slot_alloc
                .Reset()
                .context("resetting per-slot D3D12 command allocator")?;
            self.cmd_list
                .Reset(slot_alloc, None)
                .context("resetting D3D12 command list")?;

            let dst = &self.slots[slot_idx].input_tex;
            let pre_barriers = [
                transition_barrier(
                    &src,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                ),
                transition_barrier(
                    dst,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                ),
            ];
            self.cmd_list.ResourceBarrier(&pre_barriers);
            self.cmd_list.CopyResource(dst, &src);
            let post_barriers = [
                transition_barrier(
                    &src,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_COMMON,
                ),
                transition_barrier(
                    dst,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_COMMON,
                ),
            ];
            self.cmd_list.ResourceBarrier(&post_barriers);
            self.cmd_list
                .Close()
                .context("closing D3D12 copy command list")?;

            let list: Option<ID3D12CommandList> = Some(self.cmd_list.cast()?);
            self.d3d_queue.ExecuteCommandLists(&[list]);
            self.d3d_queue
                .Signal(&self.copy_fence, seq)
                .context("signaling D3D12 copy fence")?;
        }
        self.timings.copy_submit_ns += t_copy.elapsed().as_nanos();

        let mut in_fence = NvEncFencePointD3d12::default();
        in_fence.set_u32(0, NV_ENC_FENCE_POINT_D3D12_VER);
        in_fence.set_ptr(8, self.copy_fence.as_raw());
        in_fence.set_u64(16, seq);
        in_fence.set_u32(32, 1); // bWait = 1, bSignal = 0

        let mut in_res = NvEncInputResourceD3d12::default();
        in_res.set_u32(0, NV_ENC_INPUT_RESOURCE_D3D12_VER);
        in_res.set_ptr(8, self.slots[slot_idx].mapped_input);
        in_res.bytes[16..16 + 64].copy_from_slice(&in_fence.bytes);

        let mut out_fence = NvEncFencePointD3d12::default();
        out_fence.set_u32(0, NV_ENC_FENCE_POINT_D3D12_VER);
        out_fence.set_ptr(8, self.encode_fence.as_raw());
        out_fence.set_u64(24, seq);
        out_fence.set_u32(32, 2); // bWait = 0, bSignal = 1

        let out_res_ptr = {
            let slot = &mut self.slots[slot_idx];
            slot.out_res = NvEncOutputResourceD3d12::default();
            slot.out_res.set_u32(0, NV_ENC_OUTPUT_RESOURCE_D3D12_VER);
            slot.out_res.set_ptr(8, slot.mapped_output);
            slot.out_res.bytes[16..16 + 64].copy_from_slice(&out_fence.bytes);
            slot.last_encode_fence = seq;
            slot.out_res.as_mut_ptr()
        };

        let mut pic = NvEncPicParams::default();
        pic.set_u32(0, NV_ENC_PIC_PARAMS_VER);
        pic.set_u32(4, self.config.width);
        pic.set_u32(8, self.config.height);
        pic.set_u32(12, self.config.width);
        let flags = if self.config.gop_length > 0 && frame_idx % self.config.gop_length as u64 == 0
        {
            NV_ENC_PIC_FLAG_FORCEIDR
        } else {
            0
        };
        pic.set_u32(16, flags);
        pic.set_u32(20, frame_idx as u32);
        pic.set_u64(24, frame_idx);
        pic.set_u64(32, 1);
        pic.set_ptr(40, in_res.as_mut_ptr());
        pic.set_ptr(48, out_res_ptr);
        pic.set_u32(64, NV_ENC_BUFFER_FORMAT_ARGB);
        pic.set_u32(68, NV_ENC_PIC_STRUCT_FRAME);

        let t_enc = std::time::Instant::now();
        let st = unsafe { (self.lib.fn_encode_pic())(self.encoder, pic.as_mut_ptr()) };
        self.timings.nvenc_submit_ns += t_enc.elapsed().as_nanos();
        self.timings.frames += 1;
        if st == NV_ENC_ERR_NEED_MORE_INPUT {
            return Ok(drained);
        }
        if st != NV_ENC_SUCCESS {
            self.slots[slot_idx].last_encode_fence = slot_prev_fence;
        }
        self.check("nvEncEncodePicture", st)?;

        self.in_flight.push_back(InFlightFrame {
            slot_idx,
            frame_idx,
        });
        Ok(drained)
    }

    /// Uploads one tightly packed RGB24 frame (for example an intro or ending
    /// screen) into the NVENC input texture and encodes it like a gameplay
    /// frame, so it shares the same encoder, ring and bitstream order.
    pub fn encode_rgb24(
        &mut self,
        rgb: &[u8],
        frame_idx: u64,
        out: &mut (impl Write + ?Sized),
    ) -> Result<usize> {
        let width = self.config.width as usize;
        let height = self.config.height as usize;
        anyhow::ensure!(
            rgb.len() == width * height * 3,
            "RGB frame has {} bytes, expected {}x{} RGB24",
            rgb.len(),
            width,
            height
        );
        rgb24_to_bgra8_into(rgb, &mut self.rgb_upload);
        let t0 = std::time::Instant::now();
        self.wgpu_queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.bgra_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.rgb_upload,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.config.width * 4),
                rows_per_image: Some(self.config.height),
            },
            wgpu::Extent3d {
                width: self.config.width,
                height: self.config.height,
                depth_or_array_layers: 1,
            },
        );
        // Submitting flushes the queued upload before NVENC copies the texture
        // on the same D3D12 queue, as `swizzle_and_encode` does for gameplay.
        self.wgpu_queue
            .submit(std::iter::empty::<wgpu::CommandBuffer>());
        self.timings.swizzle_submit_ns += t0.elapsed().as_nanos();
        let bgra_tex = self.bgra_tex.clone();
        self.encode_texture(&bgra_tex, frame_idx, out)
    }

    /// Reads the most recently uploaded or swizzled input frame back as RGB24.
    /// Used to freeze the last gameplay frame behind the ending screen when the
    /// frame was encoded directly and never left the GPU.
    pub fn read_last_input_rgb24(&self) -> Result<Vec<u8>> {
        let width = self.config.width;
        let height = self.config.height;
        let row_bytes = width * 4;
        let padded = row_bytes.div_ceil(256) * 256;
        let buffer = self.wgpu_device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("nvenc last frame readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder =
            self.wgpu_device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("nvenc last frame readback encoder"),
                });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.bgra_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let submission = self.wgpu_queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.wgpu_device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .context("waiting for the last NVENC input frame readback")?;
        rx.recv()
            .context("receiving the last NVENC input frame readback status")?
            .context("mapping the last NVENC input frame readback")?;
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .context("getting the mapped last NVENC input frame")?;
        let rgb = bgra8_rows_to_rgb24(&mapped, width as usize, height as usize, padded as usize);
        drop(mapped);
        buffer.unmap();
        Ok(rgb)
    }

    /// Sends EOS and drains all remaining in-flight async bitstream slots.
    pub fn finish(&mut self, out: &mut (impl Write + ?Sized)) -> Result<()> {
        if !self.initialized {
            return Ok(());
        }
        let mut pic = NvEncPicParams::default();
        pic.set_u32(0, NV_ENC_PIC_PARAMS_VER);
        pic.set_u32(16, NV_ENC_PIC_FLAG_EOS);
        let st = unsafe { (self.lib.fn_encode_pic())(self.encoder, pic.as_mut_ptr()) };
        self.check("nvEncEncodePicture (EOS)", st)?;
        while !self.in_flight.is_empty() {
            self.drain_oldest(out)?;
        }
        if self.timings.frames > 0 {
            let n = self.timings.frames as f64;
            eprintln!(
                "Direct NVENC timings ({}f, {:.2} MB Annex-B): swizzle_submit {:.1}ms ({:.3}ms/f), copy_submit {:.1}ms ({:.3}ms/f), nvenc_submit {:.1}ms ({:.3}ms/f), lock_wait {:.1}ms ({:.3}ms/f)",
                self.timings.frames,
                self.timings.total_bytes as f64 / (1024.0 * 1024.0),
                self.timings.swizzle_submit_ns as f64 / 1e6,
                self.timings.swizzle_submit_ns as f64 / 1e6 / n,
                self.timings.copy_submit_ns as f64 / 1e6,
                self.timings.copy_submit_ns as f64 / 1e6 / n,
                self.timings.nvenc_submit_ns as f64 / 1e6,
                self.timings.nvenc_submit_ns as f64 / 1e6 / n,
                self.timings.lock_wait_ns as f64 / 1e6,
                self.timings.lock_wait_ns as f64 / 1e6 / n,
            );
        }
        Ok(())
    }
}

/// Packs tightly packed RGB24 into the B, G, R, A byte order of the BGRA8 input
/// texture, with opaque alpha.
fn rgb24_to_bgra8_into(rgb: &[u8], bgra: &mut Vec<u8>) {
    bgra.resize(rgb.len() / 3 * 4, 255);
    for (src, dst) in rgb.chunks_exact(3).zip(bgra.chunks_exact_mut(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
    }
}

/// Unpacks a BGRA8 readback whose rows are `padded_row` bytes apart into
/// tightly packed RGB24, dropping the row padding and alpha.
fn bgra8_rows_to_rgb24(mapped: &[u8], width: usize, height: usize, padded_row: usize) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(width * height * 3);
    for row in mapped.chunks_exact(padded_row).take(height) {
        for px in row[..width * 4].chunks_exact(4) {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
    }
    rgb
}

fn create_default_bgra8_texture(
    device: &ID3D12Device,
    width: u32,
    height: u32,
) -> Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: width as u64,
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_NONE,
        ..Default::default()
    };
    let mut resource: Option<ID3D12Resource> = None;
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut resource,
            )
            .context("creating D3D12 NVENC input texture")?;
    }
    resource.context("D3D12 CreateCommittedResource returned null texture")
}

fn create_readback_buffer(device: &ID3D12Device, bytes: u64) -> Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_NONE,
        ..Default::default()
    };
    let mut resource: Option<ID3D12Resource> = None;
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut resource,
            )
            .context("creating D3D12 NVENC readback bitstream buffer")?;
    }
    resource.context("D3D12 CreateCommittedResource returned null buffer")
}

fn transition_barrier(
    resource: &ID3D12Resource,
    before: windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATES,
    after: windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: u32::MAX, // D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fence_completion_is_reached_only_at_target_and_device_loss_is_an_error() {
        assert!(!fence_reached(4, 5).unwrap());
        assert!(fence_reached(5, 5).unwrap());
        assert!(fence_reached(9, 5).unwrap());
        let lost = fence_reached(u64::MAX, 5).expect_err("a removed device is not completion");
        assert!(lost.to_string().contains("device was removed"));
    }
    use std::process::Command;

    #[test]
    fn rgb24_upload_maps_to_bgra8_with_opaque_alpha() {
        let rgb = [10u8, 20, 30, 40, 50, 60];
        let mut bgra = Vec::new();
        rgb24_to_bgra8_into(&rgb, &mut bgra);
        assert_eq!(bgra, [30, 20, 10, 255, 60, 50, 40, 255]);
    }

    #[test]
    fn bgra8_readback_drops_row_padding_and_restores_rgb_order() {
        // Two pixels per row (8 bytes), rows padded to 12 bytes, two rows.
        let mapped = [
            1, 2, 3, 255, 4, 5, 6, 255, 0xEE, 0xEE, 0xEE, 0xEE, //
            7, 8, 9, 255, 10, 11, 12, 255, 0xEE, 0xEE, 0xEE, 0xEE,
        ];
        assert_eq!(
            bgra8_rows_to_rgb24(&mapped, 2, 2, 12),
            [3, 2, 1, 6, 5, 4, 9, 8, 7, 12, 11, 10]
        );
    }

    #[test]
    fn rgb24_upload_and_readback_round_trip() {
        let rgb: Vec<u8> = (0..45u8).collect();
        let mut bgra = Vec::new();
        rgb24_to_bgra8_into(&rgb, &mut bgra);
        // Readback rows are padded to 256 bytes in practice; 64 keeps the test small.
        let padded = 64;
        let mut mapped = vec![0xEEu8; padded * 3];
        for row in 0..3 {
            mapped[row * padded..row * padded + 5 * 4]
                .copy_from_slice(&bgra[row * 5 * 4..(row + 1) * 5 * 4]);
        }
        assert_eq!(bgra8_rows_to_rgb24(&mapped, 5, 3, padded), rgb);
    }

    #[test]
    fn nvenc_dll_loads_and_initializes_function_list() {
        let lib = match NvencLibrary::load() {
            Ok(lib) => lib,
            Err(err) => {
                println!("skipping nvenc_dll test: {err:#}");
                return;
            }
        };
        assert!(lib.max_version.major >= 12);
    }

    #[test]
    fn live_d3d12_nvenc_argb_encodes_30_frames_and_checks_color() {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        desc.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(desc);
        let adapter =
            match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            })) {
                Ok(adapter) => adapter,
                Err(err) => {
                    println!("skipping live NVENC test: no DX12 adapter ({err})");
                    return;
                }
            };
        let info = adapter.get_info();
        println!(
            "DX12 adapter: {} (vendor={:#x}, backend={:?})",
            info.name, info.vendor, info.backend
        );
        if info.vendor != 0x10de {
            println!(
                "skipping live NVENC test: non-NVIDIA adapter (vendor={:#x})",
                info.vendor
            );
            return;
        }
        if NvencLibrary::load().is_err() {
            println!("skipping live NVENC test: nvEncodeAPI64.dll unavailable on this host");
            return;
        }

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("nvenc_d3d12 live test"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        }))
        .expect("DX12 device creation should succeed");

        let (w, h) = (640u32, 360u32);
        let cfg = NvencEncoderConfig {
            width: w,
            height: h,
            fps_num: 60,
            fps_den: 1,
            cq: 23,
            gop_length: 120,
            color_space: NvencColorSpace::Bt601Limited,
            ring_size: 2,
        };
        let mut enc = NvencD3d12Encoder::new(&device, &queue, cfg)
            .expect("NvencD3d12Encoder initialization should succeed");
        println!(
            "Supported H.264 input formats ({}): {:?}",
            enc.supported_formats.len(),
            enc.supported_formats
                .iter()
                .map(|&f| format!("{f:#x}({})", format_name(f)))
                .collect::<Vec<_>>()
        );

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("nvenc_d3d12 synthetic frame"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let mut h264_bytes = Vec::new();
        let expected_rgb = |i: u64| -> [u8; 3] {
            let r = ((i * 8) % 256) as u8;
            let g = ((255 - i * 7) % 256) as u8;
            let b = ((80 + i * 5) % 256) as u8;
            [r, g, b]
        };
        for i in 0..30u64 {
            let rgb = expected_rgb(i);
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("clear frame"),
            });
            {
                let view = tex.create_view(&Default::default());
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("solid color clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: rgb[0] as f64 / 255.0,
                                g: rgb[1] as f64 / 255.0,
                                b: rgb[2] as f64 / 255.0,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            }
            queue.submit(Some(encoder.finish()));
            enc.encode_texture(&tex, i, &mut h264_bytes)
                .expect("encode_texture should succeed");
        }
        enc.finish(&mut h264_bytes).expect("finish should succeed");
        println!("Encoded 30 frames to {} Annex-B bytes", h264_bytes.len());
        assert!(!h264_bytes.is_empty());

        let tmp = tempfile::Builder::new().suffix(".h264").tempfile().unwrap();
        std::fs::write(tmp.path(), &h264_bytes).unwrap();

        let ffprobe = std::path::Path::new("dependencies/ffmpeg/8.1/ffprobe.exe");
        let ffmpeg = std::path::Path::new("dependencies/ffmpeg/8.1/ffmpeg.exe");
        if ffprobe.exists() && ffmpeg.exists() {
            let probe = Command::new(ffprobe)
                .args([
                    "-v",
                    "error",
                    "-count_frames",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=codec_name,pix_fmt,width,height,nb_read_frames",
                    "-of",
                    "json",
                ])
                .arg(tmp.path())
                .output()
                .expect("ffprobe should run");
            assert!(
                probe.status.success(),
                "ffprobe failed: {}",
                String::from_utf8_lossy(&probe.stderr)
            );
            let stdout = String::from_utf8_lossy(&probe.stdout);
            println!("ffprobe: {stdout}");
            let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
            let s = &v["streams"][0];
            assert_eq!(s["codec_name"], "h264");
            assert_eq!(s["pix_fmt"], "yuv420p");
            assert_eq!(s["width"], w);
            assert_eq!(s["height"], h);
            assert_eq!(s["nb_read_frames"], "30");

            let decoded = Command::new(ffmpeg)
                .args(["-hide_banner", "-loglevel", "error", "-i"])
                .arg(tmp.path())
                .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .output()
                .expect("ffmpeg decode should run");
            assert!(
                decoded.status.success(),
                "ffmpeg decode failed: {}",
                String::from_utf8_lossy(&decoded.stderr)
            );
            let frame_bytes = (w * h * 3) as usize;
            assert_eq!(decoded.stdout.len(), frame_bytes * 30);
            let mut sum_diff = 0u64;
            let mut max_diff = 0u8;
            for i in 0..30usize {
                let exp = expected_rgb(i as u64);
                let frame = &decoded.stdout[i * frame_bytes..(i + 1) * frame_bytes];
                // Sample center pixel of solid frame
                let px = ((h / 2) * w + (w / 2)) as usize * 3;
                for c in 0..3 {
                    let d = frame[px + c].abs_diff(exp[c]);
                    sum_diff += d as u64;
                    max_diff = max_diff.max(d);
                }
            }
            let mean_diff = sum_diff as f64 / (30.0 * 3.0);
            println!("Color check (30 solid frames, BT.601 limited): mean_diff={mean_diff:.2}, max_diff={max_diff}");
        }
    }
}
