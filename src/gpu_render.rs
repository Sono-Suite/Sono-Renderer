//! Offscreen wgpu pixel backend. Sonolus execution, binding, transforms, and
//! draw ordering remain on the CPU; this module only rasterizes prepared draws.

use anyhow::{bail, Context, Result};
use std::{
    collections::HashMap,
    sync::{mpsc, Arc, Mutex, OnceLock},
};

const SHADER: &str = r#"
struct Params {
  c0: vec4<f32>,
  c1: vec4<f32>,
  c2: vec4<f32>,
  c3: vec4<f32>,
  atlas: vec4<f32>, // x, y, width, height
  source_uv_rect: vec4<f32>, // u0, v0, u1, v1
  frame: vec4<f32>, // width, height, aspect, alpha
  tint: vec4<f32>,
  sampling: vec4<f32>, // interpolation, background flag, mask flag, lightweight flag
};
@group(0) @binding(0) var tex: texture_2d<f32>;

struct VsIn {
  @builtin(vertex_index) index: u32,
  @location(0) c0: vec4<f32>,
  @location(1) c1: vec4<f32>,
  @location(2) c2: vec4<f32>,
  @location(3) c3: vec4<f32>,
  @location(4) atlas: vec4<f32>,
  @location(5) source_uv_rect: vec4<f32>,
  @location(6) frame: vec4<f32>,
  @location(7) tint: vec4<f32>,
  @location(8) sampling: vec4<f32>,
};

struct Out {
  @builtin(position) pos: vec4<f32>,
  @location(0) @interpolate(flat) c0: vec4<f32>,
  @location(1) @interpolate(flat) c1: vec4<f32>,
  @location(2) @interpolate(flat) c2: vec4<f32>,
  @location(3) @interpolate(flat) c3: vec4<f32>,
  @location(4) @interpolate(flat) atlas: vec4<f32>,
  @location(5) @interpolate(flat) source_uv_rect: vec4<f32>,
  @location(6) @interpolate(flat) frame: vec4<f32>,
  @location(7) @interpolate(flat) tint: vec4<f32>,
  @location(8) @interpolate(flat) sampling: vec4<f32>,
};

@vertex fn vs(in: VsIn) -> Out {
  let x0 = min(min(in.c0.x, in.c1.x), min(in.c2.x, in.c3.x));
  let x1 = max(max(in.c0.x, in.c1.x), max(in.c2.x, in.c3.x));
  let y0 = min(min(in.c0.y, in.c1.y), min(in.c2.y, in.c3.y));
  let y1 = max(max(in.c0.y, in.c1.y), max(in.c2.y, in.c3.y));
  let px0 = clamp(floor((x0 / in.frame.z + 1.0) * 0.5 * in.frame.x), 0.0, in.frame.x);
  let px1 = clamp(ceil((x1 / in.frame.z + 1.0) * 0.5 * in.frame.x), 0.0, in.frame.x);
  let py0 = clamp(floor((1.0-y1) * 0.5 * in.frame.y), 0.0, in.frame.y);
  let py1 = clamp(ceil((1.0-y0) * 0.5 * in.frame.y), 0.0, in.frame.y);
  var points = array<vec2<f32>, 6>(
    vec2(px0,py0), vec2(px1,py0), vec2(px0,py1),
    vec2(px0,py1), vec2(px1,py0), vec2(px1,py1));
  let q = points[in.index];
  var out: Out;
  out.pos = vec4(q.x / in.frame.x * 2.0 - 1.0, 1.0 - q.y / in.frame.y * 2.0, 0.0, 1.0);
  out.c0 = in.c0;
  out.c1 = in.c1;
  out.c2 = in.c2;
  out.c3 = in.c3;
  out.atlas = in.atlas;
  out.source_uv_rect = in.source_uv_rect;
  out.frame = in.frame;
  out.tint = in.tint;
  out.sampling = in.sampling;
  return out;
}

fn invbilinear(coord: vec2<f32>, p00: vec2<f32>, p01: vec2<f32>, p11: vec2<f32>, p10: vec2<f32>) -> vec2<f32> {
  let cross=p11-p10-p01+p00;
  var uv=vec2<f32>(0.5,0.5);
  for (var i=0u; i<12u; i=i+1u) {
    let point=p00+uv.x*(p10-p00)+uv.y*(p01-p00)+uv.x*uv.y*cross;
    let error=point-coord;
    if max(abs(error.x),abs(error.y)) < 1e-7 { return uv; }
    let du=p10-p00+uv.y*cross; let dv=p01-p00+uv.x*cross;
    let det=du.x*dv.y-dv.x*du.y;
    if abs(det)<1e-12 { return vec2(-1000.0,-1000.0); }
    uv.x -= (error.x*dv.y-dv.x*error.y)/det;
    uv.y -= (du.x*error.y-error.x*du.y)/det;
  }
  let point=p00+uv.x*(p10-p00)+uv.y*(p01-p00)+uv.x*uv.y*cross;
  if max(abs(point.x-coord.x),abs(point.y-coord.y))<1e-5 { return uv; }
  return vec2(-1000.0,-1000.0);
}
fn sample_at(atlas: vec4<f32>, interp: f32, x0: i32, y0: i32, fx: f32, fy: f32) -> vec4<f32> {
  let xlo=i32(atlas.x); let ylo=i32(atlas.y);
  let xhi=xlo+i32(atlas.z)-1; let yhi=ylo+i32(atlas.w)-1;
  let a=textureLoad(tex,vec2<i32>(clamp(x0,xlo,xhi),clamp(y0,ylo,yhi)),0);
  if interp < 0.5 { return a; }
  let b=textureLoad(tex,vec2<i32>(clamp(x0+1,xlo,xhi),clamp(y0,ylo,yhi)),0);
  let c=textureLoad(tex,vec2<i32>(clamp(x0,xlo,xhi),clamp(y0+1,ylo,yhi)),0);
  let d=textureLoad(tex,vec2<i32>(clamp(x0+1,xlo,xhi),clamp(y0+1,ylo,yhi)),0);
  return floor(((a*(1.0-fx)+b*fx)*(1.0-fy)+(c*(1.0-fx)+d*fx)*fy)*255.0+0.5)/255.0;
}
fn triangle_uv(coord: vec2<f32>, corners: array<vec4<f32>, 4>, ids: vec3<u32>) -> vec2<f32> {
  let a=corners[ids.x].xy; let ab=corners[ids.y].xy-a; let ac=corners[ids.z].xy-a; let ap=coord-a;
  let det=ab.x*ac.y-ab.y*ac.x;
  if abs(det)<1e-12 { return vec2(-1000.0); }
  let beta=(ap.x*ac.y-ap.y*ac.x)/det; let gamma=(ab.x*ap.y-ab.y*ap.x)/det;
  let bary=vec3(1.0-beta-gamma,beta,gamma);
  if min(min(bary.x,bary.y),bary.z)<-1e-7 { return vec2(-1000.0); }
  let w=bary*vec3(corners[ids.x].z,corners[ids.y].z,corners[ids.z].z);
  let sum=w.x+w.y+w.z;
  if abs(sum)<1e-12 { return vec2(-1000.0); }
  var uv=array<vec2<f32>,4>(vec2(0.0,0.0),vec2(0.0,1.0),vec2(1.0,1.0),vec2(1.0,0.0));
  return (w.x*uv[ids.x]+w.y*uv[ids.y]+w.z*uv[ids.z])/sum;
}
fn lightweight_uv(coord: vec2<f32>, corners: array<vec4<f32>, 4>) -> vec2<f32> {
  let uv=triangle_uv(coord,corners,vec3<u32>(0u,1u,2u));
  if uv.x>-999.0 { return uv; }
  return triangle_uv(coord,corners,vec3<u32>(0u,2u,3u));
}
@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
  if in.sampling.z > 0.5 { return vec4(in.tint.rgb, in.frame.w); }
  let coord=vec2((in.pos.x/in.frame.x*2.0-1.0)*in.frame.z, 1.0-in.pos.y/in.frame.y*2.0);
  var uv=vec2<f32>(0.0);
  if in.sampling.w > 0.5 {
    let corners = array<vec4<f32>, 4>(in.c0, in.c1, in.c2, in.c3);
    uv=lightweight_uv(coord, corners);
  } else {
    uv=invbilinear(coord, in.c0.xy, in.c1.xy, in.c2.xy, in.c3.xy);
  }
  if in.sampling.w > 0.5 {
    if uv.x < -999.0 { discard; }
  } else {
    if uv.x < -1e-7 || uv.x > 1.0000001 || uv.y < -1e-7 || uv.y > 1.0000001 { discard; }
  }
  uv = vec2(
    in.source_uv_rect.x + clamp(uv.x, 0.0, 1.0) * (in.source_uv_rect.z - in.source_uv_rect.x),
    in.source_uv_rect.y + clamp(uv.y, 0.0, 1.0) * (in.source_uv_rect.w - in.source_uv_rect.y));
  var texel: vec4<f32>;
  if in.sampling.y > 0.5 {
    let tx=in.atlas.x+clamp(uv.x,0.0,1.0)*(in.atlas.z-1.0);
    let ty=in.atlas.y+(1.0-clamp(uv.y,0.0,1.0))*(in.atlas.w-1.0);
    texel=sample_at(in.atlas,in.sampling.x,i32(floor(tx)),i32(floor(ty)),fract(tx),fract(ty));
  } else {
    let tx=in.atlas.x+clamp(uv.x,0.0,1.0)*in.atlas.z-0.5;
    let ty=in.atlas.y+(1.0-clamp(uv.y,0.0,1.0))*in.atlas.w-0.5;
    texel=sample_at(in.atlas,in.sampling.x,i32(floor(tx)),i32(floor(ty)),fract(tx),fract(ty));
  }
  let rgb=texel.rgb*in.tint.rgb;
  return vec4(rgb, texel.a*in.frame.w*in.tint.a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    corners: [[f32; 4]; 4],
    atlas: [f32; 4],
    source_uv_rect: [f32; 4],
    frame: [f32; 4],
    tint: [f32; 4],
    sampling: [f32; 4],
}

#[cfg_attr(test, derive(Clone))]
struct DrawOp {
    rect: [u32; 4],
    corners: [[f64; 2]; 4],
    source_uv_rect: [f64; 4],
    alpha: f64,
    tint: [f64; 4],
    interpolation: bool,
    atlas: usize,
    background: bool,
    mask: bool,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
}

enum FrameBase {
    Clear([u8; 3]),
    #[cfg(test)]
    UploadReference([u8; 3]),
}

#[cfg(test)]
thread_local! {
    static USE_UPLOAD_REFERENCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) fn with_uploaded_base_reference<T>(operation: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            USE_UPLOAD_REFERENCE.set(self.0);
        }
    }
    let _restore = Restore(USE_UPLOAD_REFERENCE.replace(true));
    operation()
}

// Test-only readback of the real render target, including its alpha channel.
#[cfg(test)]
thread_local! {
    static RGBA_CAPTURE: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
pub(crate) fn capture_rgba<T>(operation: impl FnOnce() -> T) -> (T, Vec<u8>) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            RGBA_CAPTURE.with(|s| *s.borrow_mut() = None);
        }
    }
    RGBA_CAPTURE.with(|s| *s.borrow_mut() = Some(Vec::new()));
    let _reset = Reset;
    let result = operation();
    let rgba = RGBA_CAPTURE.with(|s| s.borrow_mut().take().unwrap());
    (result, rgba)
}

fn base_clear_color(rgb: [u8; 3]) -> wgpu::Color {
    // The old RGB upload added alpha 255. Keep that opaque destination for
    // blending, including pixels not covered by any draw. Rgba8Unorm is linear;
    // tests verify all 256 byte values against the previous upload path.
    wgpu::Color {
        r: f64::from(rgb[0]) / 255.0,
        g: f64::from(rgb[1]) / 255.0,
        b: f64::from(rgb[2]) / 255.0,
        a: 1.0,
    }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    pack_pipeline: wgpu::ComputePipeline,
    pack_layout: wgpu::BindGroupLayout,
    max_storage_binding: u64,
    adapter_info: wgpu::AdapterInfo,
}

const PACK_RGB_SHADER: &str = r#"
@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> dst_rgb: array<u32>;

fn load_rgb(x: u32, y: u32) -> u32 {
    let c = textureLoad(src_tex, vec2<i32>(i32(x), i32(y)), 0);
    let r = u32(clamp(round(c.r * 255.0), 0.0, 255.0));
    let g = u32(clamp(round(c.g * 255.0), 0.0, 255.0));
    let b = u32(clamp(round(c.b * 255.0), 0.0, 255.0));
    return r | (g << 8u) | (b << 16u);
}

@compute @workgroup_size(16, 16, 1)
fn pack_rgb(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(src_tex);
    let width_quads = dims.x >> 2u;
    if (gid.x >= width_quads || gid.y >= dims.y) {
        return;
    }
    let x = gid.x << 2u;
    let p0 = load_rgb(x, gid.y);
    let p1 = load_rgb(x + 1u, gid.y);
    let p2 = load_rgb(x + 2u, gid.y);
    let p3 = load_rgb(x + 3u, gid.y);
    let out = (gid.y * width_quads + gid.x) * 3u;
    dst_rgb[out] = p0 | (p1 << 24u);
    dst_rgb[out + 1u] = (p1 >> 8u) | (p2 << 16u);
    dst_rgb[out + 2u] = (p2 >> 16u) | (p3 << 8u);
}
"#;

struct PackedCompute {
    width: u32,
    height: u32,
    rgb_bytes: u64,
    #[allow(dead_code)]
    gpu_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

#[derive(Default)]
struct ReadbackSlot {
    framebuffer: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    packed_compute: Option<PackedCompute>,
    instance_buffer: Option<(u64, wgpu::Buffer)>,
    readback: Option<(u32, u32, u32, wgpu::Buffer)>,
    packed_buf: Option<(u64, wgpu::Buffer)>,
    in_flight: bool,
}

#[derive(Default)]
struct FrameScratch {
    slots: [ReadbackSlot; 2],
    next_slot: usize,
    instance_bytes: Vec<u8>,
    batches: Vec<(usize, std::ops::Range<u32>)>,
}

pub(crate) struct GpuRenderer {
    gpu: Gpu,
    atlases: Mutex<HashMap<[u8; 20], CachedAtlas>>,
    scratch: Mutex<FrameScratch>,
    slot_free: std::sync::Condvar,
    atlas_clock: std::sync::atomic::AtomicU64,
    adapter: String,
}

pub(crate) struct PendingGpuFrame<'a> {
    renderer: &'a GpuRenderer,
    slot: usize,
    readback_buf: wgpu::Buffer,
    submission_index: wgpu::SubmissionIndex,
    rx: Option<mpsc::Receiver<std::result::Result<(), wgpu::BufferAsyncError>>>,
    width: u32,
    height: u32,
    #[cfg(test)]
    stride: u32,
    padded: u32,
    rgb_bytes: u64,
    use_packed_readback: bool,
    is_mapped: bool,
    finished: bool,
    profile: GpuFrameProfile,
}

impl PendingGpuFrame<'_> {
    pub(crate) fn finish_into(
        mut self,
        out_rgb: &mut Vec<u8>,
        profile: Option<&mut GpuFrameProfile>,
    ) -> Result<()> {
        let wait_start = profile.is_some().then(std::time::Instant::now);
        self.renderer
            .gpu
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(self.submission_index.clone()),
                timeout: None,
            })
            .context("waiting for wgpu framebuffer")?;
        let rx = self
            .rx
            .take()
            .context("wgpu readback receiver already consumed")?;
        rx.recv()
            .context("receiving wgpu readback status")?
            .context("mapping wgpu framebuffer")?;
        self.is_mapped = true;
        let wait_map = wait_start.map_or(std::time::Duration::ZERO, |s| s.elapsed());
        let unpack_start = profile.is_some().then(std::time::Instant::now);
        let slice = self.readback_buf.slice(..);
        let mapped = slice
            .get_mapped_range()
            .context("getting mapped wgpu framebuffer")?;
        if self.use_packed_readback {
            let rgb_len = usize::try_from(self.rgb_bytes).context("RGB buffer size overflow")?;
            if mapped.len() != rgb_len {
                let mapped_len = mapped.len();
                drop(mapped);
                self.readback_buf.unmap();
                self.is_mapped = false;
                self.finished = true;
                self.renderer.release_slot(self.slot);
                bail!(
                    "mapped packed RGB buffer length {} != expected {}",
                    mapped_len,
                    rgb_len
                );
            }
            out_rgb.clear();
            out_rgb.reserve(rgb_len);
            out_rgb.extend_from_slice(&mapped);
        } else {
            #[cfg(test)]
            RGBA_CAPTURE.with(|s| {
                if let Some(rgba) = s.borrow_mut().as_mut() {
                    rgba.reserve(self.width as usize * self.height as usize * 4);
                    for row in 0..self.height as usize {
                        rgba.extend_from_slice(
                            &mapped[row * self.padded as usize
                                ..row * self.padded as usize + self.stride as usize],
                        );
                    }
                }
            });
            unpack_rgba_to_rgb_into(&mapped, self.width, self.height, self.padded, out_rgb);
        }
        drop(mapped);
        self.readback_buf.unmap();
        self.is_mapped = false;
        self.finished = true;
        self.renderer.release_slot(self.slot);
        let unpack = unpack_start.map_or(std::time::Duration::ZERO, |s| s.elapsed());
        if let Some(p) = profile {
            *p = std::mem::take(&mut self.profile);
            p.wait_map = wait_map;
            p.unpack = unpack;
        }
        Ok(())
    }
}

impl Drop for PendingGpuFrame<'_> {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.renderer.gpu.device.poll(wgpu::PollType::Wait {
                submission_index: Some(self.submission_index.clone()),
                timeout: None,
            });
            if let Some(rx) = self.rx.take() {
                if matches!(rx.recv(), Ok(Ok(()))) {
                    self.is_mapped = true;
                }
            }
            if self.is_mapped {
                self.readback_buf.unmap();
                self.is_mapped = false;
            }
            self.finished = true;
            self.renderer.release_slot(self.slot);
        }
    }
}

const GPU_ATLAS_CACHE_MAX_ENTRIES: usize = 8;
const GPU_ATLAS_CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;

struct CachedAtlas {
    #[cfg_attr(not(test), allow(dead_code))]
    texture: Arc<wgpu::Texture>,
    bind_group: Arc<wgpu::BindGroup>,
    byte_len: u64,
    last_used: u64,
}

pub(crate) type AtlasIdentity = [u8; 20];

/// Content identity is computed when immutable session assets are loaded, not
/// once per rendered frame. Dimensions remain part of the key so differently
/// shaped images cannot reuse an incompatible GPU texture.
pub(crate) fn atlas_identity(rgba: &[u8], width: u32, height: u32) -> AtlasIdentity {
    use sha1::{Digest, Sha1};
    let mut digest = Sha1::new();
    digest.update(width.to_le_bytes());
    digest.update(height.to_le_bytes());
    digest.update(rgba);
    digest.finalize().into()
}

#[derive(Default)]
pub(crate) struct GpuFrameProfile {
    pub draw_preparation: std::time::Duration,
    pub render_target_setup: std::time::Duration,
    pub initial_rgba_conversion: std::time::Duration,
    pub initial_framebuffer_upload: std::time::Duration,
    pub atlas_hashing: std::time::Duration,
    pub atlas_cache_upload: std::time::Duration,
    pub readback_buffer_setup: std::time::Duration,
    pub encode_submit: std::time::Duration,
    pub wait_map: std::time::Duration,
    pub unpack: std::time::Duration,
    pub draw_calls: usize,
    pub atlas_uploads: usize,
    pub readback_bytes: u64,
    pub adapter: Option<String>,
}

static SHARED_GPU: OnceLock<std::result::Result<GpuRenderer, String>> = OnceLock::new();

impl GpuRenderer {
    pub(crate) fn new() -> Result<Self> {
        let gpu = gpu()?;
        Ok(Self {
            adapter: format!(
                "{} / {:?} / {:?}",
                gpu.adapter_info.name, gpu.adapter_info.backend, gpu.adapter_info.device_type
            ),
            gpu,
            atlases: Mutex::new(HashMap::new()),
            scratch: Mutex::new(FrameScratch::default()),
            slot_free: std::sync::Condvar::new(),
            atlas_clock: std::sync::atomic::AtomicU64::new(1),
        })
    }

    fn release_slot(&self, slot: usize) {
        let mut scratch = self
            .scratch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        scratch.slots[slot].in_flight = false;
        self.slot_free.notify_one();
    }

    pub(crate) fn shared() -> Result<&'static Self> {
        match SHARED_GPU.get_or_init(|| Self::new().map_err(|error| format!("{error:#}"))) {
            Ok(renderer) => Ok(renderer),
            Err(error) => bail!("initializing shared wgpu backend: {error}"),
        }
    }

    fn atlas_texture(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        identity: AtlasIdentity,
    ) -> Result<(Arc<wgpu::Texture>, Arc<wgpu::BindGroup>, bool)> {
        let mut cache = self
            .atlases
            .lock()
            .map_err(|_| anyhow::anyhow!("wgpu atlas cache lock was poisoned"))?;
        if let Some(cached) = cache.get_mut(&identity) {
            cached.last_used = self
                .atlas_clock
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Ok((cached.texture.clone(), cached.bind_group.clone(), false));
        }
        let byte_len = u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4);
        if byte_len <= GPU_ATLAS_CACHE_MAX_BYTES {
            while cache.len() >= GPU_ATLAS_CACHE_MAX_ENTRIES
                || cache
                    .values()
                    .fold(0_u64, |sum, atlas| sum.saturating_add(atlas.byte_len))
                    .saturating_add(byte_len)
                    > GPU_ATLAS_CACHE_MAX_BYTES
            {
                let Some(oldest) = cache
                    .iter()
                    .min_by_key(|(_, atlas)| atlas.last_used)
                    .map(|(key, _)| *key)
                else {
                    break;
                };
                cache.remove(&oldest);
            }
        }
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("resident source atlas"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&Default::default());
        let bind_group = Arc::new(
            self.gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ordered sprite atlas binding"),
                    layout: &self.gpu.layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    }],
                }),
        );
        let texture = Arc::new(texture);
        if byte_len <= GPU_ATLAS_CACHE_MAX_BYTES {
            cache.insert(
                identity,
                CachedAtlas {
                    texture: texture.clone(),
                    bind_group: bind_group.clone(),
                    byte_len,
                    last_used: self
                        .atlas_clock
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                },
            );
        }
        Ok((texture, bind_group, true))
    }
}

pub(crate) fn atlas_cache_info() -> (usize, u64, u64) {
    let Some(Ok(gpu)) = SHARED_GPU.get() else {
        return (0, 0, GPU_ATLAS_CACHE_MAX_BYTES);
    };
    let Ok(cache) = gpu.atlases.lock() else {
        return (0, 0, GPU_ATLAS_CACHE_MAX_BYTES);
    };
    let bytes = cache
        .values()
        .fold(0_u64, |sum, atlas| sum.saturating_add(atlas.byte_len));
    (cache.len(), bytes, GPU_ATLAS_CACHE_MAX_BYTES)
}

pub(crate) fn clear_atlas_cache() -> usize {
    let Some(Ok(gpu)) = SHARED_GPU.get() else {
        return 0;
    };
    let Ok(mut cache) = gpu.atlases.lock() else {
        return 0;
    };
    let count = cache.len();
    cache.clear();
    count
}

fn gpu() -> Result<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .context("no wgpu adapter is available")?;
    let adapter_info = adapter.get_info();
    if adapter_info.device_type == wgpu::DeviceType::Cpu {
        eprintln!(
            "Warning: wgpu selected software/CPU adapter {:?} ({}); rendering may be slow",
            adapter_info.device_type, adapter_info.name
        );
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("Sono Renderer offscreen device"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        ..Default::default()
    }))
    .context("requesting wgpu device")?;
    let validation_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Sonolus sprite raster shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sprite atlas layout"),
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
    const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
        0 => Float32x4,
        1 => Float32x4,
        2 => Float32x4,
        3 => Float32x4,
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
        8 => Float32x4,
    ];
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sprite pipeline layout"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Sonolus ordered sprite pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Params>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &INSTANCE_ATTRIBUTES,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let pack_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("GPU RGBA-to-RGB readback packer"),
        source: wgpu::ShaderSource::Wgsl(PACK_RGB_SHADER.into()),
    });
    let pack_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("GPU RGBA-to-RGB pack layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let pack_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("GPU RGBA-to-RGB pack pipeline layout"),
        bind_group_layouts: &[Some(&pack_layout)],
        immediate_size: 0,
    });
    let pack_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("GPU RGBA-to-RGB pack pipeline"),
        layout: Some(&pack_pipeline_layout),
        module: &pack_shader,
        entry_point: Some("pack_rgb"),
        compilation_options: Default::default(),
        cache: None,
    });
    let max_storage_binding = device.limits().max_storage_buffer_binding_size as u64;
    if let Some(error) = pollster::block_on(validation_scope.pop()) {
        bail!("validating wgpu shader and pipeline: {error}");
    }
    Ok(Gpu {
        device,
        queue,
        pipeline,
        layout,
        pack_pipeline,
        pack_layout,
        max_storage_binding,
        adapter_info,
    })
}

fn unpack_rgba_to_rgb_into(mapped: &[u8], width: u32, height: u32, padded: u32, rgb: &mut Vec<u8>) {
    let w = width as usize;
    let h = height as usize;
    let stride = w * 4;
    let padded_usize = padded as usize;
    let needed = w * h * 3;
    if rgb.len() != needed {
        rgb.resize(needed, 0);
    }
    for row in 0..h {
        let src = &mapped[row * padded_usize..row * padded_usize + stride];
        let dst = &mut rgb[row * w * 3..(row + 1) * w * 3];
        let mut src_chunks = src.chunks_exact(16);
        let mut dst_chunks = dst.chunks_exact_mut(12);
        for (s, d) in src_chunks.by_ref().zip(dst_chunks.by_ref()) {
            d[0] = s[0];
            d[1] = s[1];
            d[2] = s[2];
            d[3] = s[4];
            d[4] = s[5];
            d[5] = s[6];
            d[6] = s[8];
            d[7] = s[9];
            d[8] = s[10];
            d[9] = s[12];
            d[10] = s[13];
            d[11] = s[14];
        }
        for (s, d) in src_chunks
            .remainder()
            .chunks_exact(4)
            .zip(dst_chunks.into_remainder().chunks_exact_mut(3))
        {
            d[0] = s[0];
            d[1] = s[1];
            d[2] = s[2];
        }
    }
}

#[cfg(test)]
fn unpack_rgba_to_rgb(mapped: &[u8], width: u32, height: u32, padded: u32) -> Vec<u8> {
    let mut rgb = Vec::new();
    unpack_rgba_to_rgb_into(mapped, width, height, padded, &mut rgb);
    rgb
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn render(
    renderer: &GpuRenderer,
    atlases: &[(&[u8], u32, u32, AtlasIdentity)],
    width: u32,
    height: u32,
    aspect: f64,
    base: FrameBase,
    draws: Vec<DrawOp>,
    profile: Option<&mut GpuFrameProfile>,
) -> Result<Vec<u8>> {
    let mut out_rgb = Vec::new();
    render_into(
        renderer,
        atlases,
        width,
        height,
        aspect,
        base,
        draws,
        profile,
        &mut out_rgb,
    )?;
    Ok(out_rgb)
}

#[allow(clippy::too_many_arguments)]
fn render_into(
    renderer: &GpuRenderer,
    atlases: &[(&[u8], u32, u32, AtlasIdentity)],
    width: u32,
    height: u32,
    aspect: f64,
    base: FrameBase,
    draws: Vec<DrawOp>,
    mut profile: Option<&mut GpuFrameProfile>,
    out_rgb: &mut Vec<u8>,
) -> Result<()> {
    #[cfg(test)]
    let validation_scope = renderer
        .gpu
        .device
        .push_error_scope(wgpu::ErrorFilter::Validation);
    let draw_preparation = profile
        .as_deref()
        .map_or(std::time::Duration::ZERO, |p| p.draw_preparation);
    let pending = submit_frame(
        renderer,
        atlases,
        width,
        height,
        aspect,
        base,
        draws,
        profile.is_some(),
        draw_preparation,
    )?;
    let finish_result = pending.finish_into(out_rgb, profile.as_deref_mut());
    #[cfg(test)]
    if let Some(error) = pollster::block_on(validation_scope.pop()) {
        bail!("wgpu frame rendering failed validation: {error}");
    }
    finish_result
}

#[allow(clippy::too_many_arguments)]
fn submit_frame<'a>(
    renderer: &'a GpuRenderer,
    atlases: &[(&[u8], u32, u32, AtlasIdentity)],
    width: u32,
    height: u32,
    aspect: f64,
    base: FrameBase,
    draws: Vec<DrawOp>,
    collect_profile: bool,
    draw_preparation: std::time::Duration,
) -> Result<PendingGpuFrame<'a>> {
    let gpu = &renderer.gpu;
    let mut frame_profile = GpuFrameProfile {
        draw_preparation,
        adapter: collect_profile.then(|| renderer.adapter.clone()),
        ..Default::default()
    };
    let target_setup_start = collect_profile.then(std::time::Instant::now);
    let mut scratch = renderer
        .scratch
        .lock()
        .map_err(|_| anyhow::anyhow!("wgpu frame scratch lock was poisoned"))?;
    while scratch.slots[0].in_flight && scratch.slots[1].in_flight {
        scratch = renderer
            .slot_free
            .wait(scratch)
            .map_err(|_| anyhow::anyhow!("wgpu frame scratch lock was poisoned"))?;
    }
    let slot = if !scratch.slots[scratch.next_slot].in_flight {
        scratch.next_slot
    } else {
        1 - scratch.next_slot
    };
    let stride = width.checked_mul(4).context("frame row overflow")?;
    let padded =
        stride.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let rgb_bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|px| px.checked_mul(3))
        .context("RGB frame size overflow")?;
    #[cfg(test)]
    let capture_rgba_active = RGBA_CAPTURE.with(|s| s.borrow().is_some());
    #[cfg(not(test))]
    let capture_rgba_active = false;
    let width_quads = width / 4;
    // On Vulkan (tested on AMD Radeon(TM) Graphics / Vulkan / IntegratedGpu),
    // prefer copy_texture_to_buffer + 4-pixel unrolled CPU unpack into the
    // caller's reused buffer: with 1-frame-ahead overlap it matches or beats
    // the compute packer (95.7 fps seq / 116.6 fps pipe, 4.333s total export)
    // while saving the per-slot compute output buffers (~12.4 MB VRAM at 1080p).
    #[cfg(test)]
    let allow_packed_backend = true;
    #[cfg(not(test))]
    let allow_packed_backend = gpu.adapter_info.backend != wgpu::Backend::Vulkan;
    let use_packed_readback = cfg!(target_endian = "little")
        && allow_packed_backend
        && !capture_rgba_active
        && width % 4 == 0
        && width_quads > 0
        && rgb_bytes <= gpu.max_storage_binding
        && width_quads.div_ceil(16) <= 65_535
        && height.div_ceil(16) <= 65_535;
    // Keep framebuffer usage minimal: on AMD Radeon(TM) Graphics / Vulkan /
    // IntegratedGpu, adding TEXTURE_BINDING triggers intermittent color-target
    // corruption on reused framebuffers even when the texture is never bound
    // by a shader (measured 59/750 flips with TEXTURE_BINDING vs 0/900 without).
    let mut fb_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    #[cfg(test)]
    {
        if matches!(base, FrameBase::UploadReference(_)) {
            fb_usage |= wgpu::TextureUsages::COPY_DST;
        }
    }
    if use_packed_readback {
        fb_usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    let reuse_fb = scratch.slots[slot]
        .framebuffer
        .as_ref()
        .is_some_and(|(w, h, tex, _)| *w == width && *h == height && tex.usage() == fb_usage);
    if !reuse_fb {
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen RGBA framebuffer"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: fb_usage,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        scratch.slots[slot].framebuffer = Some((width, height, tex, view));
        scratch.slots[slot].packed_compute = None;
    }
    if let Some(start) = target_setup_start {
        frame_profile.render_target_setup = start.elapsed();
    }
    let load = match base {
        FrameBase::Clear(rgb) => wgpu::LoadOp::Clear(base_clear_color(rgb)),
        #[cfg(test)]
        FrameBase::UploadReference(rgb) => {
            let (_, _, tex, _) = scratch.slots[slot].framebuffer.as_ref().unwrap();
            upload_reference_base(gpu, tex, width, height, rgb);
            wgpu::LoadOp::Load
        }
    };
    let mut atlas_bindings = Vec::with_capacity(atlases.len());
    for (input, iw, ih, identity) in atlases {
        let atlas_cache_start = collect_profile.then(std::time::Instant::now);
        let (_atlas, bind_group, uploaded) = renderer.atlas_texture(input, *iw, *ih, *identity)?;
        if uploaded && collect_profile {
            frame_profile.atlas_uploads += 1;
        }
        atlas_bindings.push(bind_group);
        if let Some(start) = atlas_cache_start {
            frame_profile.atlas_cache_upload += start.elapsed();
        }
    }
    let readback_setup_start = collect_profile.then(std::time::Instant::now);
    if use_packed_readback {
        let reuse_compute = scratch.slots[slot]
            .packed_compute
            .as_ref()
            .is_some_and(|p| p.width == width && p.height == height && p.rgb_bytes == rgb_bytes);
        if !reuse_compute {
            let gpu_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("packed RGB compute output"),
                size: rgb_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let (_, _, _, view) = scratch.slots[slot].framebuffer.as_ref().unwrap();
            let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("GPU RGBA-to-RGB pack bind group"),
                layout: &gpu.pack_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: gpu_buf.as_entire_binding(),
                    },
                ],
            });
            scratch.slots[slot].packed_compute = Some(PackedCompute {
                width,
                height,
                rgb_bytes,
                gpu_buf,
                bind_group,
            });
        }
        let reuse_buf = scratch.slots[slot]
            .packed_buf
            .as_ref()
            .is_some_and(|(size, _)| *size == rgb_bytes);
        if !reuse_buf {
            let readback_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("packed RGB framebuffer readback"),
                size: rgb_bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            scratch.slots[slot].packed_buf = Some((rgb_bytes, readback_buf));
        }
    } else {
        let reuse_rb = scratch.slots[slot]
            .readback
            .as_ref()
            .is_some_and(|(w, h, p, _)| *w == width && *h == height && *p == padded);
        if !reuse_rb {
            let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("framebuffer readback"),
                size: u64::from(padded) * u64::from(height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            scratch.slots[slot].readback = Some((width, height, padded, readback));
        }
    }
    if let Some(start) = readback_setup_start {
        frame_profile.readback_buffer_setup = start.elapsed();
    }
    let encode_start = collect_profile.then(std::time::Instant::now);
    let param_size = std::mem::size_of::<Params>();
    let instance_buffer_size = (param_size as u64)
        .checked_mul(draws.len() as u64)
        .context("draw instance buffer size overflow")?;
    let instance_buffer_len = usize::try_from(instance_buffer_size)
        .context("draw instance buffer does not fit host address space")?;
    let FrameScratch {
        slots,
        next_slot,
        instance_bytes,
        batches,
    } = &mut *scratch;
    let current_slot = &mut slots[slot];
    instance_bytes.clear();
    instance_bytes.reserve(instance_buffer_len);
    batches.clear();
    for (draw_index, draw) in draws.iter().enumerate() {
        let [x, y, w, h] = draw.rect;
        let params = Params {
            corners: {
                let weights =
                    if draw.skin_mode == crate::skin_render_mode::SkinRenderMode::Lightweight {
                        crate::skin_render_mode::projective_weights(&draw.corners)
                    } else {
                        [0.0; 4]
                    };
                std::array::from_fn(|i| {
                    [
                        draw.corners[i][0] as f32,
                        draw.corners[i][1] as f32,
                        weights[i] as f32,
                        0.0,
                    ]
                })
            },
            atlas: [x as f32, y as f32, w as f32, h as f32],
            source_uv_rect: draw.source_uv_rect.map(|value| value as f32),
            frame: [
                width as f32,
                height as f32,
                aspect as f32,
                draw.alpha as f32,
            ],
            tint: draw.tint.map(|v| v as f32),
            sampling: [
                if draw.interpolation || draw.background {
                    1.0
                } else {
                    0.0
                },
                if draw.background { 1.0 } else { 0.0 },
                if draw.mask { 1.0 } else { 0.0 },
                if draw.skin_mode == crate::skin_render_mode::SkinRenderMode::Lightweight {
                    1.0
                } else {
                    0.0
                },
            ],
        };
        instance_bytes.extend_from_slice(bytemuck::bytes_of(&params));
        let idx = draw_index as u32;
        if let Some((last_atlas, range)) = batches.last_mut() {
            if *last_atlas == draw.atlas {
                range.end = idx + 1;
                continue;
            }
        }
        batches.push((draw.atlas, idx..idx + 1));
    }
    if collect_profile {
        frame_profile.draw_calls = batches.len();
    }
    if !draws.is_empty() {
        let need_new_buf = current_slot
            .instance_buffer
            .as_ref()
            .is_none_or(|(cap, _)| *cap < instance_buffer_size);
        if need_new_buf {
            let new_cap = instance_buffer_size
                .next_power_of_two()
                .max(param_size as u64 * 64);
            let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ordered draw instance array"),
                size: new_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            current_slot.instance_buffer = Some((new_cap, buf));
        }
        let (_, buf) = current_slot.instance_buffer.as_ref().unwrap();
        gpu.queue.write_buffer(buf, 0, instance_bytes);
    }
    let (_, _, tex, view) = current_slot.framebuffer.as_ref().unwrap();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("offscreen ordered frame"),
        });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ordered Sonolus draw list"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if !batches.is_empty() {
            let (_, buf) = current_slot.instance_buffer.as_ref().unwrap();
            pass.set_pipeline(&gpu.pipeline);
            pass.set_vertex_buffer(0, buf.slice(0..instance_buffer_size));
            let mut bound_atlas: Option<usize> = None;
            for (atlas, range) in batches.iter() {
                if bound_atlas != Some(*atlas) {
                    pass.set_bind_group(0, &*atlas_bindings[*atlas], &[]);
                    bound_atlas = Some(*atlas);
                }
                pass.draw(0..6, range.clone());
            }
        }
    }
    let readback_buf = if use_packed_readback {
        let packed = current_slot.packed_compute.as_ref().unwrap();
        let (_, dst_buf) = current_slot.packed_buf.as_ref().unwrap();
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("pack RGBA framebuffer to RGB"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&gpu.pack_pipeline);
            pass.set_bind_group(0, &packed.bind_group, &[]);
            pass.dispatch_workgroups(width_quads.div_ceil(16), height.div_ceil(16), 1);
        }
        encoder.copy_buffer_to_buffer(&packed.gpu_buf, 0, dst_buf, 0, rgb_bytes);
        dst_buf.clone()
    } else {
        let (_, _, _, rb) = current_slot.readback.as_ref().unwrap();
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: rb,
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
        rb.clone()
    };
    let submission_index = gpu.queue.submit(Some(encoder.finish()));
    let (tx, rx) = mpsc::channel();
    readback_buf
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
    current_slot.in_flight = true;
    *next_slot = 1 - slot;
    if let Some(start) = encode_start {
        frame_profile.encode_submit = start.elapsed();
        frame_profile.readback_bytes = if use_packed_readback {
            rgb_bytes
        } else {
            u64::from(padded) * u64::from(height)
        };
    }
    Ok(PendingGpuFrame {
        renderer,
        slot,
        readback_buf,
        submission_index,
        rx: Some(rx),
        width,
        height,
        #[cfg(test)]
        stride,
        padded,
        rgb_bytes,
        use_packed_readback,
        is_mapped: false,
        finished: false,
        profile: frame_profile,
    })
}

#[cfg(test)]
pub(crate) fn render_display_list_rgb(
    renderer: &GpuRenderer,
    list: &crate::runtime::DisplayList,
    width: u32,
    height: u32,
    aspect: f64,
    skin: &crate::formats::SkinAssets,
    skin_identity: AtlasIdentity,
    bindings: &std::collections::BTreeMap<u32, String>,
    runtime: &[f64; 16],
    background: Option<(
        &crate::formats::BackgroundAssets,
        [[f64; 2]; 4],
        AtlasIdentity,
    )>,
    particles: Option<(
        &crate::formats::ParticleAssets,
        &[crate::particles::ParticleSpriteDraw],
        &[f64; 16],
        AtlasIdentity,
    )>,
    profile: Option<&mut GpuFrameProfile>,
) -> Result<Vec<u8>> {
    render_display_list_rgb_with_skin_mode(
        renderer,
        list,
        width,
        height,
        aspect,
        skin,
        skin_identity,
        bindings,
        runtime,
        background,
        particles,
        profile,
        crate::skin_render_mode::SkinRenderMode::Standard,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_display_list_rgb_with_skin_mode(
    renderer: &GpuRenderer,
    list: &crate::runtime::DisplayList,
    width: u32,
    height: u32,
    aspect: f64,
    skin: &crate::formats::SkinAssets,
    skin_identity: AtlasIdentity,
    bindings: &std::collections::BTreeMap<u32, String>,
    runtime: &[f64; 16],
    background: Option<(
        &crate::formats::BackgroundAssets,
        [[f64; 2]; 4],
        AtlasIdentity,
    )>,
    particles: Option<(
        &crate::formats::ParticleAssets,
        &[crate::particles::ParticleSpriteDraw],
        &[f64; 16],
        AtlasIdentity,
    )>,
    profile: Option<&mut GpuFrameProfile>,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
) -> Result<Vec<u8>> {
    let mut out_rgb = Vec::new();
    render_display_list_rgb_with_skin_mode_into(
        renderer,
        list,
        width,
        height,
        aspect,
        skin,
        skin_identity,
        bindings,
        runtime,
        background,
        particles,
        profile,
        skin_mode,
        &mut out_rgb,
    )?;
    Ok(out_rgb)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_display_list_rgb_with_skin_mode_into(
    renderer: &GpuRenderer,
    list: &crate::runtime::DisplayList,
    width: u32,
    height: u32,
    aspect: f64,
    skin: &crate::formats::SkinAssets,
    skin_identity: AtlasIdentity,
    bindings: &std::collections::BTreeMap<u32, String>,
    runtime: &[f64; 16],
    background: Option<(
        &crate::formats::BackgroundAssets,
        [[f64; 2]; 4],
        AtlasIdentity,
    )>,
    particles: Option<(
        &crate::formats::ParticleAssets,
        &[crate::particles::ParticleSpriteDraw],
        &[f64; 16],
        AtlasIdentity,
    )>,
    mut profile: Option<&mut GpuFrameProfile>,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
    out_rgb: &mut Vec<u8>,
) -> Result<()> {
    let mut draw_prep_start = profile.as_ref().map(|_| std::time::Instant::now());
    let (atlases, base, draws) = prepare_draw_list(
        list,
        width,
        height,
        aspect,
        skin,
        skin_identity,
        bindings,
        runtime,
        background,
        particles,
        skin_mode,
    )?;
    if let (Some(start), Some(p)) = (draw_prep_start.take(), profile.as_deref_mut()) {
        p.draw_preparation = start.elapsed();
    }
    render_into(
        renderer,
        &atlases,
        width,
        height,
        aspect,
        base,
        draws,
        profile.as_deref_mut(),
        out_rgb,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn submit_display_list_rgb_with_skin_mode<'a>(
    renderer: &'a GpuRenderer,
    list: &crate::runtime::DisplayList,
    width: u32,
    height: u32,
    aspect: f64,
    skin: &crate::formats::SkinAssets,
    skin_identity: AtlasIdentity,
    bindings: &std::collections::BTreeMap<u32, String>,
    runtime: &[f64; 16],
    background: Option<(
        &crate::formats::BackgroundAssets,
        [[f64; 2]; 4],
        AtlasIdentity,
    )>,
    particles: Option<(
        &crate::formats::ParticleAssets,
        &[crate::particles::ParticleSpriteDraw],
        &[f64; 16],
        AtlasIdentity,
    )>,
    collect_profile: bool,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
) -> Result<PendingGpuFrame<'a>> {
    let draw_prep_start = collect_profile.then(std::time::Instant::now);
    let (atlases, base, draws) = prepare_draw_list(
        list,
        width,
        height,
        aspect,
        skin,
        skin_identity,
        bindings,
        runtime,
        background,
        particles,
        skin_mode,
    )?;
    let draw_preparation = draw_prep_start.map_or(std::time::Duration::ZERO, |s| s.elapsed());
    submit_frame(
        renderer,
        &atlases,
        width,
        height,
        aspect,
        base,
        draws,
        collect_profile,
        draw_preparation,
    )
}

type PreparedDrawList<'a> = (
    Vec<(&'a [u8], u32, u32, AtlasIdentity)>,
    FrameBase,
    Vec<DrawOp>,
);

#[allow(clippy::too_many_arguments)]
fn prepare_draw_list<'a>(
    list: &crate::runtime::DisplayList,
    width: u32,
    height: u32,
    aspect: f64,
    skin: &'a crate::formats::SkinAssets,
    skin_identity: AtlasIdentity,
    bindings: &std::collections::BTreeMap<u32, String>,
    runtime: &[f64; 16],
    background: Option<(
        &'a crate::formats::BackgroundAssets,
        [[f64; 2]; 4],
        AtlasIdentity,
    )>,
    particles: Option<(
        &'a crate::formats::ParticleAssets,
        &[crate::particles::ParticleSpriteDraw],
        &[f64; 16],
        AtlasIdentity,
    )>,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
) -> Result<PreparedDrawList<'a>> {
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || !aspect.is_finite()
        || aspect <= 0.0
    {
        bail!("frame dimensions and aspect ratio must be positive and within supported limits");
    }
    if skin.width == 0
        || skin.height == 0
        || skin.rgba.len() != skin.width as usize * skin.height as usize * 4
    {
        bail!("skin atlas dimensions do not match its RGBA pixel buffer");
    }
    let mut draws = Vec::new();
    let mut atlases = vec![(skin.rgba.as_slice(), skin.width, skin.height, skin_identity)];
    let mut base = [0u8; 3];
    if let Some((bg, quad, bg_identity)) = background {
        if bg.configuration.blur != 0.0 {
            bail!("nonzero Sonolus background blur is not yet supported");
        }
        if bg.width == 0
            || bg.height == 0
            || bg.rgba.len() != bg.width as usize * bg.height as usize * 4
            || !quad.iter().flatten().all(|v| v.is_finite())
        {
            bail!("background asset or Runtime Background quad is invalid");
        }
        let color = crate::formats::parse_background_color(&bg.data.color, false)?;
        let mask = crate::formats::parse_background_color(&bg.configuration.mask, true)?;
        base.copy_from_slice(&color[..3]);
        let bg_atlas = atlases.len();
        atlases.push((bg.rgba.as_slice(), bg.width, bg.height, bg_identity));
        draws.push(DrawOp {
            rect: [0, 0, bg.width, bg.height],
            corners: quad,
            source_uv_rect: [0.0, 0.0, 1.0, 1.0],
            alpha: 1.0,
            tint: [1.0; 4],
            interpolation: true,
            atlas: bg_atlas,
            background: true,
            mask: false,
            skin_mode: crate::skin_render_mode::SkinRenderMode::Standard,
        });
        let full = [
            [-aspect, -1.0],
            [-aspect, 1.0],
            [aspect, 1.0],
            [aspect, -1.0],
        ];
        draws.push(DrawOp {
            rect: [0, 0, 1, 1],
            corners: full,
            source_uv_rect: [0.0, 0.0, 1.0, 1.0],
            alpha: mask[3] as f64 / 255.0,
            tint: [
                mask[0] as f64 / 255.0,
                mask[1] as f64 / 255.0,
                mask[2] as f64 / 255.0,
                1.0,
            ],
            interpolation: false,
            atlas: 0,
            background: false,
            mask: true,
            skin_mode: crate::skin_render_mode::SkinRenderMode::Standard,
        });
    }
    for resolved in crate::runtime::resolve_skin_draws(list, skin, bindings)? {
        let d = resolved.draw;
        let s = resolved.sprite;
        let c = crate::runtime::gpu_transform_skin_corners(d, runtime, s);
        if !c.iter().flatten().all(|v| v.is_finite())
            || !d.alpha.is_finite()
            || !d.z.iter().all(|v| v.is_finite())
            || !crate::runtime::valid_source_uv(d.source_uv)
            || d.alpha <= 0.0
        {
            continue;
        }
        draws.push(DrawOp {
            rect: [s.x, s.y, s.width, s.height],
            corners: c,
            source_uv_rect: d.source_uv,
            alpha: d.alpha.clamp(0.0, 1.0),
            tint: [1.0; 4],
            interpolation: skin.interpolation,
            atlas: 0,
            background: false,
            mask: false,
            skin_mode,
        });
    }
    if let Some((assets, particle_draws, particle_runtime, particle_identity)) = particles {
        let particle_atlas = atlases.len();
        if assets.width == 0
            || assets.height == 0
            || assets.rgba.len() != assets.width as usize * assets.height as usize * 4
        {
            bail!("particle atlas dimensions do not match its RGBA pixel buffer");
        }
        atlases.push((
            assets.rgba.as_slice(),
            assets.width,
            assets.height,
            particle_identity,
        ));
        for d in particle_draws {
            if d.alpha <= 0.0
                || !d.alpha.is_finite()
                || !d.corners.iter().flatten().all(|v| v.is_finite())
            {
                continue;
            }
            let s = assets
                .sprites
                .get(d.sprite_id)
                .with_context(|| format!("particle references missing sprite {}", d.sprite_id))?;
            if s.width == 0
                || s.height == 0
                || s.x.checked_add(s.width).is_none_or(|x| x > assets.width)
                || s.y.checked_add(s.height).is_none_or(|y| y > assets.height)
            {
                bail!("particle sprite has an invalid atlas rectangle");
            }
            draws.push(DrawOp {
                rect: [s.x, s.y, s.width, s.height],
                corners: crate::runtime::gpu_transform_particle_corners(d, particle_runtime),
                source_uv_rect: [0.0, 0.0, 1.0, 1.0],
                alpha: d.alpha.clamp(0.0, 1.0),
                tint: [
                    d.color[0] as f64 / 255.0,
                    d.color[1] as f64 / 255.0,
                    d.color[2] as f64 / 255.0,
                    1.0,
                ],
                interpolation: assets.interpolation,
                atlas: particle_atlas,
                background: false,
                mask: false,
                skin_mode: crate::skin_render_mode::SkinRenderMode::Standard,
            });
        }
    }
    let base = FrameBase::Clear(base);
    #[cfg(test)]
    let base = match base {
        FrameBase::Clear(rgb) if USE_UPLOAD_REFERENCE.get() => FrameBase::UploadReference(rgb),
        base => base,
    };
    Ok((atlases, base, draws))
}
#[cfg(test)]
fn upload_reference_base(gpu: &Gpu, tex: &wgpu::Texture, width: u32, height: u32, base: [u8; 3]) {
    // Keep the former CPU RGB -> RGBA -> upload initialization only in tests.
    let mut rgb = vec![0u8; width as usize * height as usize * 3];
    for pixel in rgb.chunks_exact_mut(3) {
        pixel.copy_from_slice(&base);
    }
    let rgba: Vec<u8> = rgb
        .chunks_exact(3)
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn assert_exact_rgb(actual: &[u8], expected: &[u8], width: usize, context: &str) {
        assert_eq!(actual.len(), expected.len());
        if let Some(index) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "{context}: first difference at pixel ({}, {}), channel {}: {} != {}",
                index / 3 % width,
                index / 3 / width,
                index % 3,
                actual[index],
                expected[index]
            );
        }
    }

    #[test]
    fn clear_base_matches_uploaded_base_for_every_channel_byte() {
        let gpu = GpuRenderer::shared().unwrap();
        // Each channel visits every possible byte. Width 3 also exercises padded
        // readback rows. Alternating colors checks fresh-frame independence.
        for value in 0..=255u8 {
            let base = [value, 255 - value, value.rotate_left(1)];
            let reference = render(
                &gpu,
                &[],
                3,
                2,
                1.5,
                FrameBase::UploadReference(base),
                Vec::new(),
                None,
            )
            .unwrap();
            let mut profile = GpuFrameProfile::default();
            let cleared = render(
                &gpu,
                &[],
                3,
                2,
                1.5,
                FrameBase::Clear(base),
                Vec::new(),
                Some(&mut profile),
            )
            .unwrap();
            let expected = base.repeat(6);
            assert_exact_rgb(&reference, &expected, 3, &format!("uploaded base {base:?}"));
            assert_exact_rgb(&cleared, &reference, 3, &format!("cleared base {base:?}"));
            assert_eq!(profile.initial_rgba_conversion, std::time::Duration::ZERO);
            assert_eq!(
                profile.initial_framebuffer_upload,
                std::time::Duration::ZERO
            );
        }
    }

    #[test]
    fn clear_base_preserves_partial_coverage_and_ordered_blending() {
        let gpu = GpuRenderer::shared().unwrap();
        let pixels = [219, 57, 103, 128];
        let atlases = [(pixels.as_slice(), 1, 1, atlas_identity(&pixels, 1, 1))];
        let partial = [[-0.5, -0.5], [-0.5, 0.5], [0.5, 0.5], [0.5, -0.5]];
        let sprite = DrawOp {
            rect: [0, 0, 1, 1],
            corners: partial,
            source_uv_rect: [0.0, 0.0, 1.0, 1.0],
            alpha: 0.5,
            tint: [1.0; 4],
            interpolation: false,
            atlas: 0,
            background: false,
            mask: false,
            skin_mode: crate::skin_render_mode::SkinRenderMode::Standard,
        };
        // Background sampling, full-screen mask, skin and tinted particle paths
        // all blend in the same pass. Compare with the former initialization,
        // keeping every draw parameter and its order identical.
        let draws = vec![
            DrawOp {
                background: true,
                interpolation: true,
                ..sprite.clone()
            },
            DrawOp {
                corners: [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]],
                alpha: 119.0 / 255.0,
                tint: [0.2, 0.4, 0.6, 1.0],
                mask: true,
                ..sprite.clone()
            },
            sprite.clone(),
            DrawOp {
                tint: [0.3, 0.7, 0.9, 1.0],
                ..sprite
            },
        ];
        for value in 0..=255u8 {
            let base = [value, 255 - value, value.rotate_left(1)];
            // Also test genuinely untouched pixels without the full-screen mask.
            for with_mask in [false, true] {
                let ordered: Vec<_> = draws
                    .iter()
                    .filter(|d| with_mask || !d.mask)
                    .cloned()
                    .collect();
                let reference = render(
                    &gpu,
                    &atlases,
                    8,
                    8,
                    1.0,
                    FrameBase::UploadReference(base),
                    ordered.clone(),
                    None,
                )
                .unwrap();
                let cleared = render(
                    &gpu,
                    &atlases,
                    8,
                    8,
                    1.0,
                    FrameBase::Clear(base),
                    ordered,
                    None,
                )
                .unwrap();
                assert_exact_rgb(
                    &cleared,
                    &reference,
                    8,
                    &format!("base {base:?}, mask={with_mask}"),
                );
                if !with_mask {
                    assert_eq!(&cleared[..3], &base);
                    assert_ne!(&cleared[(4 * 8 + 4) * 3..(4 * 8 + 4) * 3 + 3], &base);
                }
            }
        }
    }

    #[test]
    fn gpu_draw_samples_curved_patch_source_uv_rectangle() {
        let gpu = GpuRenderer::shared().unwrap();
        let pixels = [
            255, 0, 0, 255, // red
            0, 255, 0, 255, // green
            0, 0, 255, 255, // blue
            255, 255, 255, 255, // white
        ];
        let atlases = [(pixels.as_slice(), 4, 1, atlas_identity(&pixels, 4, 1))];
        let draw = DrawOp {
            rect: [0, 0, 4, 1],
            corners: [[-2.0, -1.0], [-2.0, 1.0], [2.0, 1.0], [2.0, -1.0]],
            source_uv_rect: [0.5, 0.0, 1.0, 1.0],
            alpha: 1.0,
            tint: [1.0; 4],
            interpolation: false,
            atlas: 0,
            background: false,
            mask: false,
            skin_mode: crate::skin_render_mode::SkinRenderMode::Standard,
        };
        let output = render(
            gpu,
            &atlases,
            2,
            1,
            2.0,
            FrameBase::Clear([0, 0, 0]),
            vec![draw],
            None,
        )
        .unwrap();
        assert_eq!(output, [0, 0, 255, 255, 255, 255]);
    }

    #[test]
    fn clear_base_background_mask_and_skin_match_exact_cpu_pixels() {
        let gpu = GpuRenderer::shared().unwrap();
        let transform = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let mut sprite_transform = [[0.0; 8]; 8];
        for (i, row) in sprite_transform.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        let skin = crate::formats::SkinAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![19, 83, 227, 255],
            sprites: [(
                "test".into(),
                crate::formats::SkinSpriteAsset {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    transform: sprite_transform,
                },
            )]
            .into(),
        };
        let bindings = [(0, "test".into())].into();
        let list = crate::runtime::DisplayList {
            sprites: vec![crate::runtime::SpriteDraw {
                sprite_id: 0,
                corners: [[-0.5, -0.5], [-0.5, 0.5], [0.5, 0.5], [0.5, -0.5]],
                z: [0.0; 4],
                alpha: 1.0,
                source_uv: [0.0, 0.0, 1.0, 1.0],
                provenance: None,
                trace: None,
            }],
        };
        for color in ["#123456", "#abc", "#fe0180"] {
            for mask in ["#0000", "#13579bff"] {
                let background = crate::formats::BackgroundAssets {
                    width: 1,
                    height: 1,
                    rgba: vec![79, 137, 201, 0],
                    data: crate::formats::BackgroundData {
                        aspect_ratio: None,
                        fit: "contain".into(),
                        color: color.into(),
                        scale_x: None,
                        scale_y: None,
                    },
                    configuration: crate::formats::BackgroundConfiguration {
                        blur: 0.0,
                        mask: mask.into(),
                    },
                };
                let quad = [[-0.5, -0.5], [-0.5, 0.5], [0.5, 0.5], [0.5, -0.5]];
                // These CPU cases use transparent background pixels, opaque
                // masks and opaque skin, for which exact agreement is valid.
                for background in [None, Some((&background, quad))] {
                    for display in [&crate::runtime::DisplayList::default(), &list] {
                        let cpu = display
                            .render_skin_ppm_with_runtime_transform_and_background(
                                8, 8, 1.0, &skin, &bindings, &transform, background,
                            )
                            .unwrap();
                        let actual = render_display_list_rgb(
                            &gpu,
                            display,
                            8,
                            8,
                            1.0,
                            &skin,
                            atlas_identity(&skin.rgba, 1, 1),
                            &bindings,
                            &transform,
                            background.map(|(bg, quad)| (bg, quad, atlas_identity(&bg.rgba, 1, 1))),
                            None,
                            None,
                        )
                        .unwrap();
                        assert_exact_rgb(
                            &actual,
                            &crate::offline::ppm_rgb_payload(&cpu, 8, 8).unwrap(),
                            8,
                            &format!("background {color}, mask {mask}"),
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn atlas_identity_is_stable_and_changes_with_pixels_or_dimensions() {
        let pixels: Vec<u8> = (0..24).collect();
        let original = atlas_identity(&pixels, 3, 2);
        assert_eq!(original, atlas_identity(&pixels, 3, 2));

        let mut changed_pixels = pixels.clone();
        changed_pixels[17] ^= 0x80;
        assert_ne!(original, atlas_identity(&changed_pixels, 3, 2));
        assert_ne!(original, atlas_identity(&pixels, 2, 3));
    }

    #[test]
    fn atlas_cache_reuses_identity_and_invalidates_changed_resources() {
        let gpu = GpuRenderer::shared().unwrap();
        let pixels: Vec<u8> = (32..56).collect();
        let identity = atlas_identity(&pixels, 3, 2);
        let (first, _, uploaded) = gpu.atlas_texture(&pixels, 3, 2, identity).unwrap();
        assert!(uploaded);

        let (cached, _, uploaded) = gpu.atlas_texture(&pixels, 3, 2, identity).unwrap();
        assert!(!uploaded);
        assert!(Arc::ptr_eq(&first, &cached));

        let mut changed_pixels = pixels.clone();
        changed_pixels[9] ^= 0x40;
        let changed_identity = atlas_identity(&changed_pixels, 3, 2);
        let (changed, _, uploaded) = gpu
            .atlas_texture(&changed_pixels, 3, 2, changed_identity)
            .unwrap();
        assert!(uploaded);
        assert!(!Arc::ptr_eq(&first, &changed));

        let reshaped_identity = atlas_identity(&pixels, 2, 3);
        let (reshaped, _, uploaded) = gpu.atlas_texture(&pixels, 2, 3, reshaped_identity).unwrap();
        assert!(uploaded);
        assert!(!Arc::ptr_eq(&first, &reshaped));
    }

    #[test]
    fn particle_sprite_is_composited_in_the_single_gpu_frame_pass() {
        let corners = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let skin = crate::formats::SkinAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![0; 4],
            sprites: BTreeMap::new(),
        };
        let particles = crate::formats::ParticleAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![255, 32, 0, 128],
            sprites: vec![crate::formats::ParticleSpriteAsset {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            }],
            effects: BTreeMap::new(),
            warnings: vec![],
        };
        let draw = crate::particles::ParticleSpriteDraw {
            sprite_id: 0,
            corners,
            color: [128, 255, 255],
            alpha: 0.5,
            order: (0, 0, 0, 0),
        };
        let transform = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ];
        let gpu = GpuRenderer::shared().unwrap();
        let gpu_rgb = render_display_list_rgb(
            gpu,
            &crate::runtime::DisplayList::default(),
            4,
            4,
            1.0,
            &skin,
            atlas_identity(&skin.rgba, skin.width, skin.height),
            &BTreeMap::new(),
            &transform,
            None,
            Some((
                &particles,
                std::slice::from_ref(&draw),
                &transform,
                atlas_identity(&particles.rgba, particles.width, particles.height),
            )),
            None,
        )
        .unwrap();
        let mut cpu_rgb = vec![0u8; 4 * 4 * 3];
        crate::runtime::DisplayList::composite_particle_sprites(
            &mut cpu_rgb,
            4,
            4,
            1.0,
            &particles,
            std::slice::from_ref(&draw),
            &transform,
        )
        .unwrap();
        let excess = gpu_rgb
            .iter()
            .zip(cpu_rgb)
            .filter(|(a, b)| a.abs_diff(*b) > 2)
            .count();
        assert!(
            excess == 0,
            "{excess} particle framebuffer channels differ by more than two"
        );
    }

    #[test]
    fn gpu_packed_readback_matches_rgba_unpack_bit_for_bit() {
        let renderer = GpuRenderer::shared().unwrap();
        let width = 64u32;
        let height = 16u32;
        let aspect = f64::from(width) / f64::from(height);
        let mut atlas = Vec::with_capacity((width * height * 4) as usize);
        let mut expected = Vec::with_capacity((width * height * 3) as usize);
        for i in 0..(width * height) {
            let r = (i % 256) as u8;
            let g = ((i * 7 + 13) % 256) as u8;
            let b = ((i * 17 + 251) % 256) as u8;
            atlas.extend_from_slice(&[r, g, b, 255]);
            expected.extend_from_slice(&[r, g, b]);
        }
        let id = atlas_identity(&atlas, width, height);
        let make_draw = || DrawOp {
            rect: [0, 0, width, height],
            corners: [
                [-aspect, -1.0],
                [-aspect, 1.0],
                [aspect, 1.0],
                [aspect, -1.0],
            ],
            source_uv_rect: [0.0, 0.0, 1.0, 1.0],
            alpha: 1.0,
            tint: [1.0; 4],
            interpolation: false,
            atlas: 0,
            background: false,
            mask: false,
            skin_mode: crate::skin_render_mode::SkinRenderMode::Standard,
        };
        let packed = render(
            renderer,
            &[(&atlas, width, height, id)],
            width,
            height,
            aspect,
            FrameBase::Clear([0, 0, 0]),
            vec![make_draw()],
            None,
        )
        .unwrap();
        let (fallback, rgba) = capture_rgba(|| {
            render(
                renderer,
                &[(&atlas, width, height, id)],
                width,
                height,
                aspect,
                FrameBase::Clear([0, 0, 0]),
                vec![make_draw()],
                None,
            )
            .unwrap()
        });
        let unpacked = unpack_rgba_to_rgb(&rgba, width, height, width * 4);
        assert_eq!(packed, fallback);
        assert_eq!(packed, unpacked);
        assert_eq!(packed, expected);
    }
}
