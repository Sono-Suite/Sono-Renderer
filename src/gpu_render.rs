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

fn cross2d(a: vec2<f32>, b: vec2<f32>) -> f32 {
  return a.x * b.y - a.y * b.x;
}
fn solve_bilinear_axis(e: vec2<f32>, f: vec2<f32>, g: vec2<f32>, h: vec2<f32>, t: f32) -> f32 {
  let denom = e + t * g;
  if max(abs(denom.x), abs(denom.y)) < 1e-12 { return -1000.0; }
  let num = h - t * f;
  return select(num.y / denom.y, num.x / denom.x, abs(denom.x) > abs(denom.y));
}
fn invbilinear(coord: vec2<f32>, p00: vec2<f32>, p01: vec2<f32>, p11: vec2<f32>, p10: vec2<f32>) -> vec2<f32> {
  let e = p10 - p00;
  let f = p01 - p00;
  let g = p11 - p10 - p01 + p00;
  let h = coord - p00;

  let edge_scale = max(dot(e, e), dot(f, f));
  if edge_scale < 1e-24 { return vec2<f32>(-1000.0, -1000.0); }

  // Parallelogram fast path: opposite edges parallel within epsilon (no sqrt).
  if dot(g, g) <= 1e-12 * edge_scale {
    let det = cross2d(e, f);
    if abs(det) < 1e-12 { return vec2<f32>(-1000.0, -1000.0); }
    let inv_det = 1.0 / det;
    return vec2<f32>(cross2d(h, f) * inv_det, cross2d(e, h) * inv_det);
  }

  let k2 = cross2d(g, f);
  let k1 = cross2d(e, f) + cross2d(h, g);
  let k0 = cross2d(h, e);

  // Trapezoid fast path A: vertical opposite edges parallel (g || f -> linear in v, no sqrt).
  if abs(k2) <= 1e-6 * abs(k1) || abs(k2) < 1e-12 {
    if abs(k1) < 1e-12 { return vec2<f32>(-1000.0, -1000.0); }
    let v = -k0 / k1;
    let u = solve_bilinear_axis(e, f, g, h, v);
    if u < -999.0 { return vec2<f32>(-1000.0, -1000.0); }
    return vec2<f32>(u, v);
  }

  // Trapezoid fast path B: horizontal opposite edges parallel (g || e -> linear in u, no sqrt).
  let k2_u = cross2d(g, e);
  let k1_u = cross2d(f, e) + cross2d(h, g);
  if abs(k2_u) <= 1e-6 * abs(k1_u) || abs(k2_u) < 1e-12 {
    if abs(k1_u) < 1e-12 { return vec2<f32>(-1000.0, -1000.0); }
    let u = -cross2d(h, f) / k1_u;
    let v = solve_bilinear_axis(f, e, g, h, u);
    if v < -999.0 { return vec2<f32>(-1000.0, -1000.0); }
    return vec2<f32>(u, v);
  }

  // General convex quad: numerically stable quadratic formula.
  let disc = k1 * k1 - 4.0 * k2 * k0;
  if disc < 0.0 { return vec2<f32>(-1000.0, -1000.0); }
  let sqrt_disc = sqrt(max(disc, 0.0));
  let q = -0.5 * (k1 + select(-sqrt_disc, sqrt_disc, k1 >= 0.0));
  let v1 = select((-k1 - sqrt_disc) / (2.0 * k2), q / k2, abs(q) > 1e-12);
  let v2 = select((-k1 + sqrt_disc) / (2.0 * k2), k0 / q, abs(q) > 1e-12);

  if v1 >= -1e-5 && v1 <= 1.00001 {
    let u1 = solve_bilinear_axis(e, f, g, h, v1);
    if u1 >= -1e-5 && u1 <= 1.00001 { return vec2<f32>(u1, v1); }
  }
  if v2 >= -1e-5 && v2 <= 1.00001 {
    let u2 = solve_bilinear_axis(e, f, g, h, v2);
    if u2 >= -1e-5 && u2 <= 1.00001 { return vec2<f32>(u2, v2); }
  }
  return vec2<f32>(-1000.0, -1000.0);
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
    blend_mode: crate::particles::ParticleBlendMode,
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

struct Nv12Pipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buf: wgpu::Buffer,
}

const NV12_TO_RGBA_SHADER: &str = r#"
@group(0) @binding(0) var y_tex: texture_2d<f32>;
@group(0) @binding(1) var uv_tex: texture_2d<f32>;
@group(0) @binding(2) var uv_sampler: sampler;
struct Nv12Params {
  brightness: f32,
  matrix_id: f32,
  full_range: f32,
  _pad: f32,
}
@group(0) @binding(3) var<uniform> params: Nv12Params;

@vertex fn vs(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
  let pos = array<vec2<f32>, 3>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(3.0, -1.0),
    vec2<f32>(-1.0, 3.0),
  );
  return vec4<f32>(pos[idx], 0.0, 1.0);
}

@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let dims = vec2<f32>(textureDimensions(y_tex, 0));
  let uv = pos.xy / dims;
  let y_raw = textureSampleLevel(y_tex, uv_sampler, uv, 0.0).r;
  let cbcr = textureSampleLevel(uv_tex, uv_sampler, uv, 0.0).rg - vec2<f32>(128.0 / 255.0);
  let y = select((y_raw - 16.0 / 255.0) * (255.0 / 219.0), y_raw, params.full_range > 0.5);
  let scale = select(255.0 / 224.0, 1.0, params.full_range > 0.5);
  let u = cbcr.x * scale;
  let v = cbcr.y * scale;
  var rgb: vec3<f32>;
  if params.matrix_id < 0.5 {
    // BT.601
    rgb = vec3<f32>(
      y + 1.402 * v,
      y - 0.344136 * u - 0.714136 * v,
      y + 1.772 * u,
    );
  } else if params.matrix_id < 1.5 {
    // BT.709
    rgb = vec3<f32>(
      y + 1.5748 * v,
      y - 0.187324 * u - 0.468124 * v,
      y + 1.8556 * u,
    );
  } else {
    // BT.2020
    rgb = vec3<f32>(
      y + 1.4746 * v,
      y - 0.164553 * u - 0.571353 * v,
      y + 1.8814 * u,
    );
  }
  let clamped = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
  let dimmed = clamp(clamped * params.brightness, vec3<f32>(0.0), vec3<f32>(1.0));
  return vec4<f32>(floor(dimmed * 255.0 + 0.5) / 255.0, 1.0);
}
"#;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    pipeline_additive: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    pack_pipeline: wgpu::ComputePipeline,
    pack_layout: wgpu::BindGroupLayout,
    nv12: Nv12Pipeline,
    ui: UiPipelines,
    max_storage_binding: u64,
    adapter_info: wgpu::AdapterInfo,
}

const UI_QUAD_SHADER: &str = r#"
@group(0) @binding(0) var ui_tex: texture_2d<f32>;
@group(0) @binding(1) var ui_mask: texture_2d<f32>;

struct VsIn {
  @builtin(vertex_index) index: u32,
  @location(0) bounds: vec4<f32>,
  @location(1) mat_abcd: vec4<f32>,
  @location(2) mat_txty_target: vec4<f32>,
  @location(3) rect: vec4<f32>,
  @location(4) source: vec4<f32>,
  @location(5) color: vec4<f32>,
  @location(6) flags: vec4<f32>, // opacity, radius, border, mode (0=solid,1=tex,2=masked,3=layer)
};

struct Out {
  @builtin(position) pos: vec4<f32>,
  @location(0) @interpolate(flat) bounds: vec4<f32>,
  @location(1) @interpolate(flat) mat_abcd: vec4<f32>,
  @location(2) @interpolate(flat) mat_txty_target: vec4<f32>,
  @location(3) @interpolate(flat) rect: vec4<f32>,
  @location(4) @interpolate(flat) source: vec4<f32>,
  @location(5) @interpolate(flat) color: vec4<f32>,
  @location(6) @interpolate(flat) flags: vec4<f32>,
};

@vertex fn vs(in: VsIn) -> Out {
  let x0 = in.bounds.x;
  let y0 = in.bounds.y;
  let x1 = in.bounds.z;
  let y1 = in.bounds.w;
  var points = array<vec2<f32>, 6>(
    vec2(x0, y0), vec2(x1, y0), vec2(x0, y1),
    vec2(x0, y1), vec2(x1, y0), vec2(x1, y1));
  let q = points[in.index];
  let tw = in.mat_txty_target.z;
  let th = in.mat_txty_target.w;
  var out: Out;
  out.pos = vec4<f32>(q.x / tw * 2.0 - 1.0, 1.0 - q.y / th * 2.0, 0.0, 1.0);
  out.bounds = in.bounds;
  out.mat_abcd = in.mat_abcd;
  out.mat_txty_target = in.mat_txty_target;
  out.rect = in.rect;
  out.source = in.source;
  out.color = in.color;
  out.flags = in.flags;
  return out;
}

fn sample_ui_premul_bilinear(t: texture_2d<f32>, x: f32, y: f32, source: vec4<f32>) -> vec4<f32> {
  let left = i32(source.x);
  let top = i32(source.y);
  let right = i32(source.x + source.z) - 1;
  let bottom = i32(source.y + source.w) - 1;
  let sx = clamp(x - 0.5, f32(left), f32(right));
  let sy = clamp(y - 0.5, f32(top), f32(bottom));
  let x0 = i32(floor(sx));
  let y0 = i32(floor(sy));
  let x1 = min(x0 + 1, right);
  let y1 = min(y0 + 1, bottom);
  let c00 = textureLoad(t, vec2<i32>(x0, y0), 0);
  let c10 = textureLoad(t, vec2<i32>(x1, y0), 0);
  let c01 = textureLoad(t, vec2<i32>(x0, y1), 0);
  let c11 = textureLoad(t, vec2<i32>(x1, y1), 0);
  let tx = sx - f32(x0);
  let ty = sy - f32(y0);
  let itx = 1.0 - tx;
  let ity = 1.0 - ty;
  let w00 = itx * ity;
  let w10 = tx * ity;
  let w01 = itx * ty;
  let w11 = tx * ty;
  let a = c00.a * w00 + c10.a * w10 + c01.a * w01 + c11.a * w11;
  if a <= 1e-7 {
    return vec4<f32>(0.0);
  }
  let rgb = (c00.rgb * c00.a * w00 + c10.rgb * c10.a * w10 + c01.rgb * c01.a * w01 + c11.rgb * c11.a * w11) / a;
  let q_rgb = floor(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * 255.0 + 0.5) / 255.0;
  let q_a = floor(clamp(a, 0.0, 1.0) * 255.0 + 0.5) / 255.0;
  return vec4<f32>(q_rgb, q_a);
}

@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
  let mode = in.flags.w;
  if mode > 2.5 {
    let lx = i32(floor(in.pos.x - in.bounds.x));
    let ly = i32(floor(in.pos.y - in.bounds.y));
    let c = textureLoad(ui_tex, vec2<i32>(lx, ly), 0);
    let op = in.flags.x;
    return vec4<f32>(clamp(c.rgb * op, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(c.a * op, 0.0, 1.0));
  }
  let a = in.mat_abcd.x;
  let b = in.mat_abcd.y;
  let c = in.mat_abcd.z;
  let d = in.mat_abcd.w;
  let det = a * d - b * c;
  if abs(det) < 1e-12 { discard; }
  let px = in.pos.x - in.mat_txty_target.x;
  let py = in.pos.y - in.mat_txty_target.y;
  let sx = (d * px - c * py) / det - in.rect.x;
  let sy = (-b * px + a * py) / det - in.rect.y;
  if sx < 0.0 || sy < 0.0 || sx >= in.rect.z || sy >= in.rect.w { discard; }
  if mode < 0.5 {
    let border = in.flags.z;
    if border > 0.0 {
      if sx >= border && sy >= border && sx < in.rect.z - border && sy < in.rect.w - border {
        discard;
      }
    }
    let radius = in.flags.y;
    if radius > 0.0 {
      var cx = sx;
      if sx < radius { cx = radius; } else if sx > in.rect.z - radius { cx = in.rect.z - radius; }
      var cy = sy;
      if sy < radius { cy = radius; } else if sy > in.rect.w - radius { cy = in.rect.w - radius; }
      let dx = sx - cx;
      let dy = sy - cy;
      if dx * dx + dy * dy > radius * radius { discard; }
    }
    return vec4<f32>(in.color.rgb, in.color.a * in.flags.x);
  }
  let src_x = in.source.x + (sx / in.rect.z) * in.source.z;
  let src_y = in.source.y + (sy / in.rect.w) * in.source.w;
  var texel = sample_ui_premul_bilinear(ui_tex, src_x, src_y, in.source);
  if texel.a <= 0.0 { discard; }
  if mode > 1.5 {
    let m = sample_ui_premul_bilinear(ui_mask, src_x, src_y, in.source);
    texel.a = texel.a * m.a;
    if texel.a <= 0.0 { discard; }
  }
  let tinted = texel * in.color;
  return vec4<f32>(tinted.rgb, tinted.a * in.flags.x);
}
"#;

const UI_EFFECT_SHADER: &str = r#"
struct EffectParams {
  dims: vec4<u32>,       // width, height, radius, mode (0=horiz, 1=vert_glow, 2=vert_backlight, 3=light_gain)
  scalars: vec4<f32>,    // amount_or_factor, 0, 0, 0
  weights: array<vec4<f32>, 65>,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var aux_tex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> params: EffectParams;

@vertex fn vs(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
  var p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
  return vec4<f32>(p[idx], 0.0, 1.0);
}

fn kernel_weight(k: u32) -> f32 {
  let vec_idx = k >> 2u;
  let lane = k & 3u;
  return params.weights[vec_idx][lane];
}

@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let x = i32(floor(pos.x));
  let y = i32(floor(pos.y));
  let w = i32(params.dims.x);
  let h = i32(params.dims.y);
  let radius = i32(params.dims.z);
  let mode = params.dims.w;
  if x >= w || y >= h {
    return vec4<f32>(0.0);
  }
  if mode == 3u {
    let orig = textureLoad(src_tex, vec2<i32>(x, y), 0);
    return vec4<f32>(orig.rgb * params.scalars.x, orig.a);
  }
  if mode == 0u {
    var sum = textureLoad(src_tex, vec2<i32>(x, y), 0).a * kernel_weight(0u);
    for (var k = 1; k <= radius; k = k + 1) {
      let wt = kernel_weight(u32(k));
      let xl = x - k;
      let xr = x + k;
      if xl >= 0 {
        sum = sum + textureLoad(src_tex, vec2<i32>(xl, y), 0).a * wt;
      }
      if xr < w {
        sum = sum + textureLoad(src_tex, vec2<i32>(xr, y), 0).a * wt;
      }
    }
    return vec4<f32>(sum, 0.0, 0.0, 1.0);
  }
  var blurred = textureLoad(aux_tex, vec2<i32>(x, y), 0).r * kernel_weight(0u);
  for (var k = 1; k <= radius; k = k + 1) {
    let wt = kernel_weight(u32(k));
    let yu = y - k;
    let yd = y + k;
    if yu >= 0 {
      blurred = blurred + textureLoad(aux_tex, vec2<i32>(x, yu), 0).r * wt;
    }
    if yd < h {
      blurred = blurred + textureLoad(aux_tex, vec2<i32>(x, yd), 0).r * wt;
    }
  }
  let orig = textureLoad(src_tex, vec2<i32>(x, y), 0);
  if mode == 1u {
    let emission = blurred * params.scalars.x;
    return vec4<f32>(orig.rgb + vec3<f32>(emission), min(orig.a + emission, 1.0));
  }
  let diff = max(blurred - orig.a, 0.0);
  let emission = diff * params.scalars.x;
  return vec4<f32>(orig.rgb + vec3<f32>(emission), min(orig.a + emission, 1.0));
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UiQuadInstance {
    bounds: [f32; 4],
    mat_abcd: [f32; 4],
    mat_txty_target: [f32; 4],
    rect: [f32; 4],
    source: [f32; 4],
    color: [f32; 4],
    flags: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UiEffectUniform {
    dims: [u32; 4],
    scalars: [f32; 4],
    weights: [[f32; 4]; 65],
}

struct UiPipelines {
    quad_layout: wgpu::BindGroupLayout,
    // [Normal, Add, PremulNormal, PremulAdd] for Rgba8Unorm main target
    quad_rgba8: [wgpu::RenderPipeline; 4],
    // [Normal, Add, PremulNormal, PremulAdd] for Rgba16Float scratch layers
    quad_f16: [wgpu::RenderPipeline; 4],
    effect_layout: wgpu::BindGroupLayout,
    effect_pipeline: wgpu::RenderPipeline,
    dummy_view: wgpu::TextureView,
    dummy_bind_group: wgpu::BindGroup,
}

struct CachedUiTexture {
    source_alive: std::sync::Weak<Vec<u8>>,
    width: u32,
    height: u32,
    _texture: Arc<wgpu::Texture>,
    view: Arc<wgpu::TextureView>,
    bind_group: Arc<wgpu::BindGroup>,
    byte_len: u64,
    last_used: u64,
}

struct UiLayerTex {
    width: u32,
    height: u32,
    #[allow(dead_code)]
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

fn ui_blend_state(idx: usize) -> wgpu::BlendState {
    use wgpu::BlendFactor as F;
    use wgpu::BlendOperation::Add;
    match idx {
        // Normal
        0 => wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: F::SrcAlpha,
                dst_factor: F::OneMinusSrcAlpha,
                operation: Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: F::One,
                dst_factor: F::OneMinusSrcAlpha,
                operation: Add,
            },
        },
        // Add
        1 => wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: F::SrcAlpha,
                dst_factor: F::One,
                operation: Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: F::One,
                dst_factor: F::OneMinusSrcAlpha,
                operation: Add,
            },
        },
        // PremulNormal
        2 => wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: F::One,
                dst_factor: F::OneMinusSrcAlpha,
                operation: Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: F::One,
                dst_factor: F::OneMinusSrcAlpha,
                operation: Add,
            },
        },
        // PremulAdd
        _ => wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: F::One,
                dst_factor: F::One,
                operation: Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: F::One,
                dst_factor: F::OneMinusSrcAlpha,
                operation: Add,
            },
        },
    }
}

fn ui_blend_index(blend: crate::render_ui::UiGpuBlend) -> usize {
    match blend {
        crate::render_ui::UiGpuBlend::Normal => 0,
        crate::render_ui::UiGpuBlend::Add => 1,
        crate::render_ui::UiGpuBlend::PremulNormal => 2,
        crate::render_ui::UiGpuBlend::PremulAdd => 3,
    }
}

fn create_ui_pipelines(device: &wgpu::Device, queue: &wgpu::Queue) -> UiPipelines {
    let quad_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Runtime UI quad shader"),
        source: wgpu::ShaderSource::Wgsl(UI_QUAD_SHADER.into()),
    });
    let quad_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Runtime UI quad bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let quad_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Runtime UI quad pipeline layout"),
        bind_group_layouts: &[Some(&quad_layout)],
        immediate_size: 0,
    });
    const UI_ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
        0 => Float32x4,
        1 => Float32x4,
        2 => Float32x4,
        3 => Float32x4,
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
    ];
    let make_quad_pipe = |format: wgpu::TextureFormat, blend_idx: usize| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Runtime UI quad pipeline"),
            layout: Some(&quad_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &quad_shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiQuadInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &UI_ATTRS,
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
                module: &quad_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(ui_blend_state(blend_idx)),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let quad_rgba8 = std::array::from_fn(|i| make_quad_pipe(wgpu::TextureFormat::Rgba8Unorm, i));
    let quad_f16 = std::array::from_fn(|i| make_quad_pipe(wgpu::TextureFormat::Rgba16Float, i));

    let effect_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Runtime UI effect shader"),
        source: wgpu::ShaderSource::Wgsl(UI_EFFECT_SHADER.into()),
    });
    let effect_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Runtime UI effect bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let effect_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Runtime UI effect pipeline layout"),
        bind_group_layouts: &[Some(&effect_layout)],
        immediate_size: 0,
    });
    let effect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Runtime UI effect pipeline"),
        layout: Some(&effect_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &effect_shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &effect_shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });

    let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Runtime UI dummy 1x1 texture"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &dummy_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[0u8, 0, 0, 0],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let dummy_view = dummy_tex.create_view(&Default::default());
    let dummy_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Runtime UI dummy bind group"),
        layout: &quad_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&dummy_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&dummy_view),
            },
        ],
    });
    UiPipelines {
        quad_layout,
        quad_rgba8,
        quad_f16,
        effect_layout,
        effect_pipeline,
        dummy_view,
        dummy_bind_group,
    }
}

fn fill_gaussian_weights(sigma: f32, radius: u32) -> [[f32; 4]; 65] {
    let mut weights = [[0.0_f32; 4]; 65];
    let r = radius.min(256) as i32;
    let s = f64::from(sigma).max(0.25);
    let two_s2 = 2.0 * s * s;
    let mut total = 1.0_f64; // offset 0
    for k in 1..=r {
        total += 2.0 * (-(f64::from(k) * f64::from(k)) / two_s2).exp();
    }
    weights[0][0] = (1.0 / total) as f32;
    for k in 1..=r {
        let w = ((-(f64::from(k) * f64::from(k)) / two_s2).exp() / total) as f32;
        let idx = k as usize;
        weights[idx >> 2][idx & 3] = w;
    }
    weights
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
    ui_instance_buffer: Option<(u64, wgpu::Buffer)>,
    ui_layers: Vec<UiLayerTex>,
    ui_effect_uniforms: Vec<wgpu::Buffer>,
    readback: Option<(u32, u32, u32, wgpu::Buffer)>,
    packed_buf: Option<(u64, wgpu::Buffer)>,
}

const MAX_IDLE_GPU_SLOTS: usize = 4;

#[derive(Default)]
struct FrameScratch {
    idle_slots: Vec<ReadbackSlot>,
    instance_bytes: Vec<u8>,
    batches: Vec<(
        usize,
        crate::particles::ParticleBlendMode,
        std::ops::Range<u32>,
    )>,
    ui_instance_bytes: Vec<u8>,
}

impl FrameScratch {
    fn take_idle_slot(&mut self, width: u32, height: u32) -> ReadbackSlot {
        if let Some(idx) = self.idle_slots.iter().position(|slot| {
            slot.framebuffer
                .as_ref()
                .is_some_and(|(w, h, _, _)| *w == width && *h == height)
        }) {
            self.idle_slots.swap_remove(idx)
        } else {
            self.idle_slots.pop().unwrap_or_default()
        }
    }
}

const GPU_UI_TEXTURE_CACHE_MAX_ENTRIES: usize = 256;
const GPU_UI_TEXTURE_CACHE_MAX_BYTES: u64 = 128 * 1024 * 1024;

pub(crate) struct GpuRenderer {
    gpu: Gpu,
    atlases: Mutex<HashMap<[u8; 20], CachedAtlas>>,
    /// One background slot per live MV stream, keyed by stream id.
    streaming_mv: Mutex<HashMap<u64, StreamingMvAtlas>>,
    ui_textures: Mutex<HashMap<u64, CachedUiTexture>>,
    scratch: Mutex<FrameScratch>,
    atlas_clock: std::sync::atomic::AtomicU64,
    adapter: String,
}

pub(crate) struct PendingGpuFrame<'a> {
    renderer: &'a GpuRenderer,
    slot: Option<ReadbackSlot>,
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
                if let Some(slot) = self.slot.take() {
                    self.renderer.release_slot(slot);
                }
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
        if let Some(slot) = self.slot.take() {
            self.renderer.release_slot(slot);
        }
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
            if let Some(slot) = self.slot.take() {
                self.renderer.release_slot(slot);
            }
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

struct StreamingMvAtlas {
    width: u32,
    height: u32,
    texture: Arc<wgpu::Texture>,
    target_view: wgpu::TextureView,
    bind_group: Arc<wgpu::BindGroup>,
    nv12_y_tex: Option<wgpu::Texture>,
    nv12_uv_tex: Option<wgpu::Texture>,
    nv12_bind_group: Option<wgpu::BindGroup>,
    uploaded_generation: Option<u64>,
    last_used: u64,
}

/// Upper bound on streaming MV slots kept per renderer. Decoders release their
/// slot on drop; this cap only bounds slots whose decoder was never dropped
/// through the shared renderer (for example a preview-owned renderer).
const STREAMING_MV_MAX_STREAMS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AtlasIdentity {
    Content([u8; 20]),
    /// `stream` names the decoder that owns the GPU slot; `generation` names
    /// the frame within that stream.
    Streaming {
        stream: u64,
        generation: u64,
    },
}

static STREAMING_ATLAS_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);
static STREAMING_MV_STREAM_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Process-unique id for one MV decoder's streaming GPU slot.
pub(crate) fn next_streaming_stream_id() -> u64 {
    STREAMING_MV_STREAM_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Monotonic identity for streaming MV frames so decoders never SHA-1 hash
/// decoded full-resolution video frames every tick and never churn the static
/// atlas LRU cache. Frames of different streams never share a GPU slot.
pub(crate) fn next_streaming_atlas_identity(stream: u64) -> AtlasIdentity {
    AtlasIdentity::Streaming {
        stream,
        generation: STREAMING_ATLAS_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    }
}

/// Frees the GPU slot of a decoder that was dropped. Never initializes the
/// shared renderer: if it was never created, no slot can exist.
pub(crate) fn release_shared_streaming_mv_stream(stream: u64) {
    if let Some(Ok(renderer)) = SHARED_GPU.get() {
        renderer.release_streaming_mv_stream(stream);
    }
}

/// Content identity is computed when immutable session assets are loaded, not
/// once per rendered frame. Dimensions remain part of the key so differently
/// shaped images cannot reuse an incompatible GPU texture.
pub(crate) fn atlas_identity(rgba: &[u8], width: u32, height: u32) -> AtlasIdentity {
    use sha1::{Digest, Sha1};
    let mut digest = Sha1::new();
    digest.update(width.to_le_bytes());
    digest.update(height.to_le_bytes());
    digest.update(rgba);
    AtlasIdentity::Content(digest.finalize().into())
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
            streaming_mv: Mutex::new(HashMap::new()),
            ui_textures: Mutex::new(HashMap::new()),
            scratch: Mutex::new(FrameScratch::default()),
            atlas_clock: std::sync::atomic::AtomicU64::new(1),
        })
    }

    pub(crate) fn from_existing(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_info: wgpu::AdapterInfo,
    ) -> Result<Self> {
        let gpu = gpu_from_parts(device, queue, adapter_info)?;
        Ok(Self {
            adapter: format!(
                "{} / {:?} / {:?}",
                gpu.adapter_info.name, gpu.adapter_info.backend, gpu.adapter_info.device_type
            ),
            gpu,
            atlases: Mutex::new(HashMap::new()),
            streaming_mv: Mutex::new(HashMap::new()),
            ui_textures: Mutex::new(HashMap::new()),
            scratch: Mutex::new(FrameScratch::default()),
            atlas_clock: std::sync::atomic::AtomicU64::new(1),
        })
    }

    pub(crate) fn device(&self) -> &wgpu::Device {
        &self.gpu.device
    }

    pub(crate) fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.gpu.adapter_info
    }

    fn ui_texture(
        &self,
        tex: &crate::render_ui::UiGpuTexture,
    ) -> Result<(Arc<wgpu::TextureView>, Arc<wgpu::BindGroup>, bool)> {
        let mut cache = self
            .ui_textures
            .lock()
            .map_err(|_| anyhow::anyhow!("wgpu UI texture cache lock was poisoned"))?;
        if let Some(cached) = cache.get_mut(&tex.cache_key) {
            if cached.source_alive.strong_count() > 0
                && cached.width == tex.width
                && cached.height == tex.height
                && cached
                    .source_alive
                    .upgrade()
                    .is_some_and(|alive| Arc::ptr_eq(&alive, &tex.rgba))
            {
                cached.last_used = self
                    .atlas_clock
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return Ok((cached.view.clone(), cached.bind_group.clone(), false));
            }
            cache.remove(&tex.cache_key);
        }
        let byte_len = u64::from(tex.width)
            .saturating_mul(u64::from(tex.height))
            .saturating_mul(4);
        if byte_len <= GPU_UI_TEXTURE_CACHE_MAX_BYTES {
            while cache.len() >= GPU_UI_TEXTURE_CACHE_MAX_ENTRIES
                || cache
                    .values()
                    .fold(0_u64, |sum, item| sum.saturating_add(item.byte_len))
                    .saturating_add(byte_len)
                    > GPU_UI_TEXTURE_CACHE_MAX_BYTES
            {
                let Some(oldest) = cache
                    .iter()
                    .min_by_key(|(_, item)| item.last_used)
                    .map(|(k, _)| *k)
                else {
                    break;
                };
                cache.remove(&oldest);
            }
        }
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Runtime UI cached bitmap"),
            size: wgpu::Extent3d {
                width: tex.width,
                height: tex.height,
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
            &tex.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(tex.width * 4),
                rows_per_image: Some(tex.height),
            },
            wgpu::Extent3d {
                width: tex.width,
                height: tex.height,
                depth_or_array_layers: 1,
            },
        );
        let view = Arc::new(texture.create_view(&Default::default()));
        let bind_group = Arc::new(
            self.gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Runtime UI bitmap bind group"),
                    layout: &self.gpu.ui.quad_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&self.gpu.ui.dummy_view),
                        },
                    ],
                }),
        );
        let texture = Arc::new(texture);
        if byte_len <= GPU_UI_TEXTURE_CACHE_MAX_BYTES {
            cache.insert(
                tex.cache_key,
                CachedUiTexture {
                    source_alive: Arc::downgrade(&tex.rgba),
                    width: tex.width,
                    height: tex.height,
                    _texture: texture,
                    view: view.clone(),
                    bind_group: bind_group.clone(),
                    byte_len,
                    last_used: self
                        .atlas_clock
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                },
            );
        }
        Ok((view, bind_group, true))
    }

    fn release_slot(&self, slot: ReadbackSlot) {
        let dropped_slot = {
            let mut scratch = self
                .scratch
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if scratch.idle_slots.len() < MAX_IDLE_GPU_SLOTS {
                scratch.idle_slots.push(slot);
                None
            } else {
                Some(slot)
            }
        };
        drop(dropped_slot);
    }

    pub(crate) fn shared() -> Result<&'static Self> {
        match SHARED_GPU.get_or_init(|| Self::new().map_err(|error| format!("{error:#}"))) {
            Ok(renderer) => Ok(renderer),
            Err(error) => bail!("initializing shared wgpu backend: {error}"),
        }
    }

    fn release_streaming_mv_stream(&self, stream: u64) {
        if let Ok(mut slots) = self.streaming_mv.lock() {
            slots.remove(&stream);
        }
    }

    #[cfg(test)]
    fn has_streaming_mv_stream(&self, stream: u64) -> bool {
        self.streaming_mv
            .lock()
            .map(|slots| slots.contains_key(&stream))
            .unwrap_or(false)
    }

    fn ensure_streaming_mv_slot<'a>(
        &self,
        slots: &'a mut HashMap<u64, StreamingMvAtlas>,
        stream: u64,
        width: u32,
        height: u32,
    ) -> &'a mut StreamingMvAtlas {
        let needs_recreate = slots
            .get(&stream)
            .is_none_or(|mv| mv.width != width || mv.height != height);
        if needs_recreate {
            if !slots.contains_key(&stream) && slots.len() >= STREAMING_MV_MAX_STREAMS {
                if let Some(oldest) = slots
                    .iter()
                    .min_by_key(|(_, mv)| mv.last_used)
                    .map(|(key, _)| *key)
                {
                    slots.remove(&oldest);
                }
            }
            let texture = Arc::new(self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("streaming MV background atlas"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            }));
            let view = texture.create_view(&Default::default());
            let bind_group = Arc::new(self.gpu.device.create_bind_group(
                &wgpu::BindGroupDescriptor {
                    label: Some("streaming MV background binding"),
                    layout: &self.gpu.layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    }],
                },
            ));
            slots.insert(
                stream,
                StreamingMvAtlas {
                    width,
                    height,
                    texture,
                    target_view: view,
                    bind_group,
                    nv12_y_tex: None,
                    nv12_uv_tex: None,
                    nv12_bind_group: None,
                    uploaded_generation: None,
                    last_used: 0,
                },
            );
        }
        let clock = self
            .atlas_clock
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mv = slots
            .get_mut(&stream)
            .expect("streaming MV slot initialized");
        mv.last_used = clock;
        mv
    }

    pub(crate) fn upload_streaming_mv_nv12(
        &self,
        nv12: &crate::export_mv::MvNv12Frame,
        stream: u64,
        generation: u64,
    ) -> Result<bool> {
        let mut slots = self
            .streaming_mv
            .lock()
            .map_err(|_| anyhow::anyhow!("wgpu streaming MV texture lock was poisoned"))?;
        let mv = self.ensure_streaming_mv_slot(&mut slots, stream, nv12.width, nv12.height);
        if mv.uploaded_generation == Some(generation) {
            return Ok(false);
        }
        let w = nv12.width;
        let h = nv12.height;
        if w == 0 || h == 0 || w % 2 != 0 || h % 2 != 0 {
            bail!("NV12 MV frame dimensions must be non-zero and even, got {w}x{h}");
        }
        let y_bytes = (w as usize) * (h as usize);
        let uv_w = w / 2;
        let uv_h = h / 2;
        if nv12.data.len() < y_bytes + (uv_w as usize) * (uv_h as usize) * 2 {
            bail!("NV12 MV frame buffer is shorter than expected for {w}x{h}");
        }
        if mv.nv12_y_tex.is_none() || mv.nv12_uv_tex.is_none() || mv.nv12_bind_group.is_none() {
            let y_tex = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("streaming MV NV12 Y plane"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let uv_tex = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("streaming MV NV12 UV plane"),
                size: wgpu::Extent3d {
                    width: uv_w,
                    height: uv_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let y_view = y_tex.create_view(&Default::default());
            let uv_view = uv_tex.create_view(&Default::default());
            let bg = self
                .gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("streaming MV NV12 bind group"),
                    layout: &self.gpu.nv12.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&y_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&uv_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.gpu.nv12.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: self.gpu.nv12.uniform_buf.as_entire_binding(),
                        },
                    ],
                });
            mv.nv12_y_tex = Some(y_tex);
            mv.nv12_uv_tex = Some(uv_tex);
            mv.nv12_bind_group = Some(bg);
        }
        let y_tex = mv.nv12_y_tex.as_ref().unwrap();
        let uv_tex = mv.nv12_uv_tex.as_ref().unwrap();
        let nv12_bg = mv.nv12_bind_group.as_ref().unwrap();
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: y_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &nv12.data[..y_bytes],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: uv_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &nv12.data[y_bytes..y_bytes + (uv_w as usize) * (uv_h as usize) * 2],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(uv_w * 2),
                rows_per_image: Some(uv_h),
            },
            wgpu::Extent3d {
                width: uv_w,
                height: uv_h,
                depth_or_array_layers: 1,
            },
        );
        let params: [f32; 4] = [
            nv12.brightness,
            nv12.color_matrix.id() as f32,
            if nv12.full_range { 1.0 } else { 0.0 },
            0.0,
        ];
        self.gpu
            .queue
            .write_buffer(&self.gpu.nv12.uniform_buf, 0, bytemuck::cast_slice(&params));
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("streaming MV NV12->RGBA pass"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("streaming MV NV12->RGBA render pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &mv.target_view,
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
            pass.set_pipeline(&self.gpu.nv12.pipeline);
            pass.set_bind_group(0, nv12_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        self.gpu.queue.submit(Some(encoder.finish()));
        mv.uploaded_generation = Some(generation);
        Ok(true)
    }

    fn streaming_mv_texture(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        stream: u64,
        generation: u64,
    ) -> Result<(Arc<wgpu::Texture>, Arc<wgpu::BindGroup>, bool)> {
        let mut slots = self
            .streaming_mv
            .lock()
            .map_err(|_| anyhow::anyhow!("wgpu streaming MV texture lock was poisoned"))?;
        let mv = self.ensure_streaming_mv_slot(&mut slots, stream, width, height);
        if mv.uploaded_generation == Some(generation) || rgba.is_empty() {
            return Ok((mv.texture.clone(), mv.bind_group.clone(), false));
        }
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &mv.texture,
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
        mv.uploaded_generation = Some(generation);
        Ok((mv.texture.clone(), mv.bind_group.clone(), true))
    }

    fn atlas_texture(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        identity: AtlasIdentity,
    ) -> Result<(Arc<wgpu::Texture>, Arc<wgpu::BindGroup>, bool)> {
        let content_key = match identity {
            AtlasIdentity::Streaming { stream, generation } => {
                return self.streaming_mv_texture(rgba, width, height, stream, generation);
            }
            AtlasIdentity::Content(key) => key,
        };
        let mut cache = self
            .atlases
            .lock()
            .map_err(|_| anyhow::anyhow!("wgpu atlas cache lock was poisoned"))?;
        if let Some(cached) = cache.get_mut(&content_key) {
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
                content_key,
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

pub(crate) fn cpu_fallback_adapter_name() -> Option<&'static str> {
    let Some(Ok(gpu)) = SHARED_GPU.get() else {
        return None;
    };
    (gpu.gpu.adapter_info.device_type == wgpu::DeviceType::Cpu)
        .then_some(gpu.gpu.adapter_info.name.as_str())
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
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    #[cfg(windows)]
    if crate::nvenc_d3d12::direct_nvenc_requested() {
        desc.backends = wgpu::Backends::DX12;
    }
    let instance = wgpu::Instance::new(desc);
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
    device.set_device_lost_callback(|reason, message| {
        crate::stall_watchdog::DEVICE_LOSS.report(format!("{reason:?}: {message}"));
    });
    gpu_from_parts(device, queue, adapter_info)
}

fn gpu_from_parts(
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
) -> Result<Gpu> {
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
    let pipeline_additive = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Sonolus ordered sprite pipeline (additive)"),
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
                blend: Some(ui_blend_state(1)),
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
    let nv12_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("GPU NV12-to-RGBA shader"),
        source: wgpu::ShaderSource::Wgsl(NV12_TO_RGBA_SHADER.into()),
    });
    let nv12_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("GPU NV12-to-RGBA layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let nv12_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("GPU NV12-to-RGBA pipeline layout"),
        bind_group_layouts: &[Some(&nv12_layout)],
        immediate_size: 0,
    });
    let nv12_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("GPU NV12-to-RGBA pipeline"),
        layout: Some(&nv12_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &nv12_shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &nv12_shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    // Point sampling, not linear: the CPU reference (ffmpeg swscale, RGBA output)
    // duplicates each chroma sample over its 2x2 luma block. Linear chroma
    // interpolation here differed from it by up to 35 LSB on real 720p footage;
    // point sampling reduced that to 3. Luma is sampled at texel centres, so it is exact either way.
    let nv12_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("GPU NV12 point sampler"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let nv12_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("GPU NV12 uniform buffer"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let nv12 = Nv12Pipeline {
        pipeline: nv12_pipeline,
        layout: nv12_layout,
        sampler: nv12_sampler,
        uniform_buf: nv12_uniform_buf,
    };
    let ui = create_ui_pipelines(&device, &queue);
    let max_storage_binding = device.limits().max_storage_buffer_binding_size as u64;
    if let Some(error) = pollster::block_on(validation_scope.pop()) {
        bail!("validating wgpu shader and pipeline: {error}");
    }
    Ok(Gpu {
        device,
        queue,
        pipeline,
        pipeline_additive,
        layout,
        pack_pipeline,
        pack_layout,
        nv12,
        ui,
        max_storage_binding,
        adapter_info,
    })
}

fn allow_packed_readback_backend(backend: wgpu::Backend, vendor: u32, experimental: bool) -> bool {
    backend != wgpu::Backend::Vulkan || (experimental && vendor == 0x10de)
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
        None,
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
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
    mut profile: Option<&mut GpuFrameProfile>,
    out_rgb: &mut Vec<u8>,
) -> Result<()> {
    render_into_with_after_background(
        renderer,
        atlases,
        width,
        height,
        aspect,
        base,
        draws,
        None,
        ui_plan,
        profile.as_deref_mut(),
        out_rgb,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_into_with_after_background(
    renderer: &GpuRenderer,
    atlases: &[(&[u8], u32, u32, AtlasIdentity)],
    width: u32,
    height: u32,
    aspect: f64,
    base: FrameBase,
    draws: Vec<DrawOp>,
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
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
    let pending = submit_frame_with_after_background(
        renderer,
        atlases,
        width,
        height,
        aspect,
        base,
        draws,
        after_background_plan,
        ui_plan,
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

enum UiBindRef {
    Dummy,
    Tex(usize),
    Masked(wgpu::BindGroup),
    Layer(usize),
}

struct UiDrawItem {
    instance_index: u32,
    blend_idx: usize,
    bind: UiBindRef,
}

struct PreparedUiLayerPass {
    target_layer_idx: usize,
    width: u32,
    height: u32,
    clear: bool,
    items: Vec<UiDrawItem>,
}

struct PreparedEffectPass {
    src_layer_idx: usize,
    aux_layer_idx: usize,
    dst_layer_idx: usize,
    width: u32,
    height: u32,
    uniform_idx: usize,
}

enum PreparedUiStep {
    LayerPass(PreparedUiLayerPass),
    EffectPass(PreparedEffectPass),
}

fn ensure_ui_layer_tex(
    device: &wgpu::Device,
    ui: &UiPipelines,
    pool: &mut Vec<UiLayerTex>,
    idx: usize,
    min_w: u32,
    min_h: u32,
) {
    let need_w = min_w.max(1);
    let need_h = min_h.max(1);
    let ok = pool
        .get(idx)
        .is_some_and(|l| l.width >= need_w && l.height >= need_h);
    if ok {
        return;
    }
    let alloc_w = need_w.max(64).next_power_of_two();
    let alloc_h = need_h.max(64).next_power_of_two();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Runtime UI scratch layer"),
        size: wgpu::Extent3d {
            width: alloc_w,
            height: alloc_h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Runtime UI layer composite bind group"),
        layout: &ui.quad_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&ui.dummy_view),
            },
        ],
    });
    let entry = UiLayerTex {
        width: alloc_w,
        height: alloc_h,
        texture,
        view,
        bind_group,
    };
    if idx < pool.len() {
        pool[idx] = entry;
    } else {
        while pool.len() < idx {
            let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Runtime UI scratch layer placeholder"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let dv = dummy_tex.create_view(&Default::default());
            let dbg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Runtime UI placeholder bind group"),
                layout: &ui.quad_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&dv),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&ui.dummy_view),
                    },
                ],
            });
            pool.push(UiLayerTex {
                width: 1,
                height: 1,
                texture: dummy_tex,
                view: dv,
                bind_group: dbg,
            });
        }
        pool.push(entry);
    }
}

fn ensure_ui_effect_uniform(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &mut Vec<wgpu::Buffer>,
    idx: usize,
    uniform: &UiEffectUniform,
) {
    let size = std::mem::size_of::<UiEffectUniform>() as u64;
    if idx >= pool.len() {
        pool.push(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Runtime UI effect uniform"),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    queue.write_buffer(&pool[idx], 0, bytemuck::bytes_of(uniform));
}

fn ui_quad_instance(
    q: &crate::render_ui::UiGpuQuad,
    target_w: u32,
    target_h: u32,
) -> (UiQuadInstance, usize) {
    let mode = if q.texture_index == u32::MAX {
        0.0
    } else if q.mask_index != u32::MAX {
        2.0
    } else {
        1.0
    };
    let inst = UiQuadInstance {
        bounds: q.bounds.map(|v| v as f32),
        mat_abcd: [q.matrix[0], q.matrix[1], q.matrix[2], q.matrix[3]],
        mat_txty_target: [q.matrix[4], q.matrix[5], target_w as f32, target_h as f32],
        rect: q.rect,
        source: q.source.map(|v| v as f32),
        color: q.color,
        flags: [q.opacity, q.radius, q.border, mode],
    };
    (inst, ui_blend_index(q.blend))
}

fn ui_layer_composite_instance(
    bounds: [i32; 4],
    target_w: u32,
    target_h: u32,
    opacity: f32,
    blend: crate::render_ui::UiBlendMode,
) -> (UiQuadInstance, usize) {
    let inst = UiQuadInstance {
        bounds: bounds.map(|v| v as f32),
        mat_abcd: [1.0, 0.0, 0.0, 1.0],
        mat_txty_target: [0.0, 0.0, target_w as f32, target_h as f32],
        rect: [0.0; 4],
        source: [0.0; 4],
        color: [1.0; 4],
        flags: [opacity, 0.0, 0.0, 3.0],
    };
    let blend_enum = match blend {
        crate::render_ui::UiBlendMode::Normal => crate::render_ui::UiGpuBlend::PremulNormal,
        crate::render_ui::UiBlendMode::Add => crate::render_ui::UiGpuBlend::PremulAdd,
    };
    (inst, ui_blend_index(blend_enum))
}

fn patch_instance_target(instance_bytes: &mut [u8], instance_index: u32, w: u32, h: u32) {
    let stride = std::mem::size_of::<UiQuadInstance>();
    // mat_txty_target is at offset 32 (after bounds: 16, mat_abcd: 16), z/w at +8/+12.
    let base = instance_index as usize * stride + 32;
    instance_bytes[base + 8..base + 12].copy_from_slice(&(w as f32).to_le_bytes());
    instance_bytes[base + 12..base + 16].copy_from_slice(&(h as f32).to_le_bytes());
}

#[allow(clippy::too_many_arguments)]
fn build_ui_execution_steps(
    gpu: &Gpu,
    commands: &[crate::render_ui::UiGpuCommand],
    cursor: &mut usize,
    target_layer_idx: Option<usize>,
    target_w: u32,
    target_h: u32,
    ui_tex_views: &[Arc<wgpu::TextureView>],
    instance_bytes: &mut Vec<u8>,
    instance_count: &mut u32,
    layer_pool: &mut Vec<UiLayerTex>,
    next_layer_idx: &mut usize,
    blur_h_idx: usize,
    temp_idx: usize,
    uniform_pool: &mut Vec<wgpu::Buffer>,
    next_uniform_idx: &mut usize,
    steps: &mut Vec<PreparedUiStep>,
) -> Vec<UiDrawItem> {
    let mut current_items: Vec<UiDrawItem> = Vec::new();
    let mut first_pass = true;
    while *cursor < commands.len() {
        let cmd = &commands[*cursor];
        *cursor += 1;
        match cmd {
            crate::render_ui::UiGpuCommand::Quad(q) => {
                let (inst, blend_idx) = ui_quad_instance(q, target_w, target_h);
                let idx = *instance_count;
                *instance_count += 1;
                instance_bytes.extend_from_slice(bytemuck::bytes_of(&inst));
                let bind = if q.texture_index == u32::MAX {
                    UiBindRef::Dummy
                } else if q.mask_index != u32::MAX {
                    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("Runtime UI masked quad bind group"),
                        layout: &gpu.ui.quad_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(
                                    &ui_tex_views[q.texture_index as usize],
                                ),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(
                                    &ui_tex_views[q.mask_index as usize],
                                ),
                            },
                        ],
                    });
                    UiBindRef::Masked(bg)
                } else {
                    UiBindRef::Tex(q.texture_index as usize)
                };
                current_items.push(UiDrawItem {
                    instance_index: idx,
                    blend_idx,
                    bind,
                });
            }
            crate::render_ui::UiGpuCommand::BeginLayer { width, height, .. } => {
                let child_idx = *next_layer_idx;
                *next_layer_idx += 1;
                ensure_ui_layer_tex(&gpu.device, &gpu.ui, layer_pool, child_idx, *width, *height);
                // Flush pending draws for an outer scratch layer before switching to child.
                // Main target (target_layer_idx == None) keeps everything for one LoadOp::Clear pass.
                if let Some(outer_idx) = target_layer_idx {
                    if !current_items.is_empty() || first_pass {
                        steps.push(PreparedUiStep::LayerPass(PreparedUiLayerPass {
                            target_layer_idx: outer_idx,
                            width: target_w,
                            height: target_h,
                            clear: first_pass,
                            items: std::mem::take(&mut current_items),
                        }));
                        first_pass = false;
                    }
                }
                let child_returned = build_ui_execution_steps(
                    gpu,
                    commands,
                    cursor,
                    Some(child_idx),
                    *width,
                    *height,
                    ui_tex_views,
                    instance_bytes,
                    instance_count,
                    layer_pool,
                    next_layer_idx,
                    blur_h_idx,
                    temp_idx,
                    uniform_pool,
                    next_uniform_idx,
                    steps,
                );
                for item in &child_returned {
                    patch_instance_target(instance_bytes, item.instance_index, target_w, target_h);
                }
                current_items.extend(child_returned);
            }
            crate::render_ui::UiGpuCommand::EndLayer {
                bounds,
                width,
                height,
                effects,
                opacity,
                blend,
            } => {
                let my_idx = target_layer_idx.expect("EndLayer must match BeginLayer");
                steps.push(PreparedUiStep::LayerPass(PreparedUiLayerPass {
                    target_layer_idx: my_idx,
                    width: *width,
                    height: *height,
                    clear: first_pass,
                    items: std::mem::take(&mut current_items),
                }));
                let mut current_tex_idx = my_idx;
                for effect in effects {
                    match effect {
                        crate::render_ui::UiGpuEffect::Glow {
                            sigma,
                            radius,
                            amount,
                        }
                        | crate::render_ui::UiGpuEffect::Backlight {
                            sigma,
                            radius,
                            amount,
                        } => {
                            let is_glow =
                                matches!(effect, crate::render_ui::UiGpuEffect::Glow { .. });
                            let r = (*radius).clamp(1, 256);
                            let weights = fill_gaussian_weights(*sigma, r);
                            ensure_ui_layer_tex(
                                &gpu.device,
                                &gpu.ui,
                                layer_pool,
                                blur_h_idx,
                                *width,
                                *height,
                            );
                            ensure_ui_layer_tex(
                                &gpu.device,
                                &gpu.ui,
                                layer_pool,
                                temp_idx,
                                *width,
                                *height,
                            );
                            let dst_idx = if current_tex_idx == temp_idx {
                                my_idx
                            } else {
                                temp_idx
                            };
                            let u_h = UiEffectUniform {
                                dims: [*width, *height, r, 0],
                                scalars: [0.0; 4],
                                weights,
                            };
                            let u_h_idx = *next_uniform_idx;
                            *next_uniform_idx += 1;
                            ensure_ui_effect_uniform(
                                &gpu.device,
                                &gpu.queue,
                                uniform_pool,
                                u_h_idx,
                                &u_h,
                            );
                            steps.push(PreparedUiStep::EffectPass(PreparedEffectPass {
                                src_layer_idx: current_tex_idx,
                                aux_layer_idx: current_tex_idx,
                                dst_layer_idx: blur_h_idx,
                                width: *width,
                                height: *height,
                                uniform_idx: u_h_idx,
                            }));
                            let u_v = UiEffectUniform {
                                dims: [*width, *height, r, if is_glow { 1 } else { 2 }],
                                scalars: [*amount, 0.0, 0.0, 0.0],
                                weights,
                            };
                            let u_v_idx = *next_uniform_idx;
                            *next_uniform_idx += 1;
                            ensure_ui_effect_uniform(
                                &gpu.device,
                                &gpu.queue,
                                uniform_pool,
                                u_v_idx,
                                &u_v,
                            );
                            steps.push(PreparedUiStep::EffectPass(PreparedEffectPass {
                                src_layer_idx: current_tex_idx,
                                aux_layer_idx: blur_h_idx,
                                dst_layer_idx: dst_idx,
                                width: *width,
                                height: *height,
                                uniform_idx: u_v_idx,
                            }));
                            current_tex_idx = dst_idx;
                        }
                        crate::render_ui::UiGpuEffect::LightGain { factor } => {
                            ensure_ui_layer_tex(
                                &gpu.device,
                                &gpu.ui,
                                layer_pool,
                                temp_idx,
                                *width,
                                *height,
                            );
                            let dst_idx = if current_tex_idx == temp_idx {
                                my_idx
                            } else {
                                temp_idx
                            };
                            let u = UiEffectUniform {
                                dims: [*width, *height, 0, 3],
                                scalars: [*factor, 0.0, 0.0, 0.0],
                                weights: [[0.0; 4]; 65],
                            };
                            let u_idx = *next_uniform_idx;
                            *next_uniform_idx += 1;
                            ensure_ui_effect_uniform(
                                &gpu.device,
                                &gpu.queue,
                                uniform_pool,
                                u_idx,
                                &u,
                            );
                            steps.push(PreparedUiStep::EffectPass(PreparedEffectPass {
                                src_layer_idx: current_tex_idx,
                                aux_layer_idx: current_tex_idx,
                                dst_layer_idx: dst_idx,
                                width: *width,
                                height: *height,
                                uniform_idx: u_idx,
                            }));
                            current_tex_idx = dst_idx;
                        }
                    }
                }
                let mut result_idx = current_tex_idx;
                if result_idx == temp_idx {
                    let final_slot = *next_layer_idx;
                    *next_layer_idx += 1;
                    ensure_ui_layer_tex(
                        &gpu.device,
                        &gpu.ui,
                        layer_pool,
                        final_slot,
                        *width,
                        *height,
                    );
                    let u = UiEffectUniform {
                        dims: [*width, *height, 0, 3],
                        scalars: [1.0, 0.0, 0.0, 0.0],
                        weights: [[0.0; 4]; 65],
                    };
                    let u_idx = *next_uniform_idx;
                    *next_uniform_idx += 1;
                    ensure_ui_effect_uniform(&gpu.device, &gpu.queue, uniform_pool, u_idx, &u);
                    steps.push(PreparedUiStep::EffectPass(PreparedEffectPass {
                        src_layer_idx: temp_idx,
                        aux_layer_idx: temp_idx,
                        dst_layer_idx: final_slot,
                        width: *width,
                        height: *height,
                        uniform_idx: u_idx,
                    }));
                    result_idx = final_slot;
                }
                let (inst, blend_idx) =
                    ui_layer_composite_instance(*bounds, 1, 1, *opacity, *blend);
                let idx = *instance_count;
                *instance_count += 1;
                instance_bytes.extend_from_slice(bytemuck::bytes_of(&inst));
                return vec![UiDrawItem {
                    instance_index: idx,
                    blend_idx,
                    bind: UiBindRef::Layer(result_idx),
                }];
            }
        }
    }
    current_items
}

#[cfg(windows)]
impl GpuRenderer {
    pub(crate) fn create_direct_nvenc_encoder(
        &self,
        config: crate::nvenc_d3d12::NvencEncoderConfig,
    ) -> Result<crate::nvenc_d3d12::NvencD3d12Encoder> {
        if self.gpu.adapter_info.vendor != 0x10de {
            anyhow::bail!(
                "direct NVENC requires an NVIDIA adapter, got {} (vendor={:#x})",
                self.gpu.adapter_info.name,
                self.gpu.adapter_info.vendor
            );
        }
        crate::nvenc_d3d12::NvencD3d12Encoder::new(&self.gpu.device, &self.gpu.queue, config)
    }
}

enum FrameSubmitResult<'a> {
    Pending(PendingGpuFrame<'a>),
    #[cfg(windows)]
    Encoded(GpuFrameProfile),
    Previewed(GpuFrameProfile),
}

#[allow(clippy::too_many_arguments)]
fn submit_frame_with_after_background<'a>(
    renderer: &'a GpuRenderer,
    atlases: &[(&[u8], u32, u32, AtlasIdentity)],
    width: u32,
    height: u32,
    aspect: f64,
    base: FrameBase,
    draws: Vec<DrawOp>,
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
    collect_profile: bool,
    draw_preparation: std::time::Duration,
) -> Result<PendingGpuFrame<'a>> {
    match submit_frame_inner_ext(
        renderer,
        atlases,
        width,
        height,
        aspect,
        base,
        draws,
        after_background_plan,
        ui_plan,
        collect_profile,
        draw_preparation,
        None,
        None,
    )? {
        FrameSubmitResult::Pending(pending) => Ok(pending),
        #[cfg(windows)]
        FrameSubmitResult::Encoded(_) => unreachable!("direct NVENC was not requested"),
        FrameSubmitResult::Previewed(_) => unreachable!("preview destination was not requested"),
    }
}

#[allow(clippy::too_many_arguments)]
fn submit_frame_inner<'a>(
    renderer: &'a GpuRenderer,
    atlases: &[(&[u8], u32, u32, AtlasIdentity)],
    width: u32,
    height: u32,
    aspect: f64,
    base: FrameBase,
    draws: Vec<DrawOp>,
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
    collect_profile: bool,
    draw_preparation: std::time::Duration,
    #[cfg(windows)] direct_nvenc: Option<(
        &mut crate::nvenc_d3d12::NvencD3d12Encoder,
        &mut dyn std::io::Write,
        u64,
    )>,
    #[cfg(not(windows))] direct_nvenc: Option<()>,
) -> Result<FrameSubmitResult<'a>> {
    submit_frame_inner_ext(
        renderer,
        atlases,
        width,
        height,
        aspect,
        base,
        draws,
        after_background_plan,
        ui_plan,
        collect_profile,
        draw_preparation,
        direct_nvenc,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn submit_frame_inner_ext<'a>(
    renderer: &'a GpuRenderer,
    atlases: &[(&[u8], u32, u32, AtlasIdentity)],
    width: u32,
    height: u32,
    aspect: f64,
    base: FrameBase,
    draws: Vec<DrawOp>,
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
    collect_profile: bool,
    draw_preparation: std::time::Duration,
    #[cfg(windows)] direct_nvenc: Option<(
        &mut crate::nvenc_d3d12::NvencD3d12Encoder,
        &mut dyn std::io::Write,
        u64,
    )>,
    #[cfg(not(windows))] direct_nvenc: Option<()>,
    preview_dst: Option<&wgpu::Texture>,
) -> Result<FrameSubmitResult<'a>> {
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
    let mut current_slot = scratch.take_idle_slot(width, height);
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
    let allow_packed_backend = {
        static EXPERIMENTAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let experimental = *EXPERIMENTAL.get_or_init(|| {
            match std::env::var("SONO_WGPU_EXPERIMENTAL_PACKED_READBACK") {
                Ok(value) => !matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "0" | "false" | "off" | "no"
                ),
                Err(_) => true,
            }
        });
        allow_packed_readback_backend(
            gpu.adapter_info.backend,
            gpu.adapter_info.vendor,
            experimental,
        )
    };
    let use_packed_readback = cfg!(target_endian = "little")
        && allow_packed_backend
        && !capture_rgba_active
        && direct_nvenc.is_none()
        && preview_dst.is_none()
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
    if use_packed_readback || direct_nvenc.is_some() {
        fb_usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    let reuse_fb = current_slot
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
        current_slot.framebuffer = Some((width, height, tex, view));
        current_slot.packed_compute = None;
    }
    if let Some(start) = target_setup_start {
        frame_profile.render_target_setup = start.elapsed();
    }
    let load = match base {
        FrameBase::Clear(rgb) => wgpu::LoadOp::Clear(base_clear_color(rgb)),
        #[cfg(test)]
        FrameBase::UploadReference(rgb) => {
            let (_, _, tex, _) = current_slot.framebuffer.as_ref().unwrap();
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
    if preview_dst.is_none() && direct_nvenc.is_none() {
        if use_packed_readback {
            let reuse_compute = current_slot.packed_compute.as_ref().is_some_and(|p| {
                p.width == width && p.height == height && p.rgb_bytes == rgb_bytes
            });
            if !reuse_compute {
                let gpu_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("packed RGB compute output"),
                    size: rgb_bytes,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                });
                let (_, _, _, view) = current_slot.framebuffer.as_ref().unwrap();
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
                current_slot.packed_compute = Some(PackedCompute {
                    width,
                    height,
                    rgb_bytes,
                    gpu_buf,
                    bind_group,
                });
            }
            let reuse_buf = current_slot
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
                current_slot.packed_buf = Some((rgb_bytes, readback_buf));
            }
        } else {
            let reuse_rb = current_slot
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
                current_slot.readback = Some((width, height, padded, readback));
            }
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
        idle_slots: _,
        instance_bytes,
        batches,
        ui_instance_bytes,
    } = &mut *scratch;
    instance_bytes.clear();
    instance_bytes.reserve(instance_buffer_len);
    batches.clear();
    // Upload/cache UI bitmaps and build UI layer/effect steps outside the main pass.
    let mut after_bg_tex_views: Vec<Arc<wgpu::TextureView>> = Vec::new();
    let mut after_bg_tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::new();
    let mut after_bg_main_items: Vec<UiDrawItem> = Vec::new();
    let mut ui_tex_views: Vec<Arc<wgpu::TextureView>> = Vec::new();
    let mut ui_tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::new();
    let mut ui_steps: Vec<PreparedUiStep> = Vec::new();
    let mut ui_main_items: Vec<UiDrawItem> = Vec::new();
    let mut ui_instance_count: u32 = 0;
    ui_instance_bytes.clear();
    let mut next_layer_idx = 2_usize; // 0 = blur_h, 1 = temp
    let mut next_uniform_idx = 0_usize;
    if let Some(plan) = after_background_plan.filter(|p| !p.is_empty()) {
        after_bg_tex_views.reserve(plan.textures.len());
        after_bg_tex_bgs.reserve(plan.textures.len());
        for tex in &plan.textures {
            let (v, bg, uploaded) = renderer.ui_texture(tex)?;
            if uploaded && collect_profile {
                frame_profile.atlas_uploads += 1;
            }
            after_bg_tex_views.push(v);
            after_bg_tex_bgs.push(bg);
        }
        let mut cursor = 0_usize;
        after_bg_main_items = build_ui_execution_steps(
            gpu,
            &plan.commands,
            &mut cursor,
            None,
            width,
            height,
            &after_bg_tex_views,
            ui_instance_bytes,
            &mut ui_instance_count,
            &mut current_slot.ui_layers,
            &mut next_layer_idx,
            0,
            1,
            &mut current_slot.ui_effect_uniforms,
            &mut next_uniform_idx,
            &mut ui_steps,
        );
    }
    if let Some(plan) = ui_plan.filter(|p| !p.is_empty()) {
        ui_tex_views.reserve(plan.textures.len());
        ui_tex_bgs.reserve(plan.textures.len());
        for tex in &plan.textures {
            let (v, bg, uploaded) = renderer.ui_texture(tex)?;
            if uploaded && collect_profile {
                frame_profile.atlas_uploads += 1;
            }
            ui_tex_views.push(v);
            ui_tex_bgs.push(bg);
        }
        let mut cursor = 0_usize;
        ui_main_items = build_ui_execution_steps(
            gpu,
            &plan.commands,
            &mut cursor,
            None,
            width,
            height,
            &ui_tex_views,
            ui_instance_bytes,
            &mut ui_instance_count,
            &mut current_slot.ui_layers,
            &mut next_layer_idx,
            0,
            1,
            &mut current_slot.ui_effect_uniforms,
            &mut next_uniform_idx,
            &mut ui_steps,
        );
    }
    if ui_instance_count > 0 {
        let ui_buf_size = ui_instance_bytes.len() as u64;
        let need_new_ui_buf = current_slot
            .ui_instance_buffer
            .as_ref()
            .is_none_or(|(cap, _)| *cap < ui_buf_size);
        if need_new_ui_buf {
            let ui_stride = std::mem::size_of::<UiQuadInstance>() as u64;
            let new_cap = ui_buf_size.next_power_of_two().max(ui_stride * 64);
            let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Runtime UI instance buffer"),
                size: new_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            current_slot.ui_instance_buffer = Some((new_cap, buf));
        }
        let (_, ui_buf) = current_slot.ui_instance_buffer.as_ref().unwrap();
        gpu.queue.write_buffer(ui_buf, 0, ui_instance_bytes);
    }
    let after_bg_end_draw = draws.iter().take_while(|d| d.background || d.mask).count() as u32;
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
        if let Some((last_atlas, last_blend, range)) = batches.last_mut() {
            if *last_atlas == draw.atlas && *last_blend == draw.blend_mode {
                range.end = idx + 1;
                continue;
            }
        }
        batches.push((draw.atlas, draw.blend_mode, idx..idx + 1));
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
    // Pre-execute all UI isolation layers & separable Gaussian blur passes into
    // dedicated Rgba16Float scratch textures BEFORE opening the single main
    // LoadOp::Clear render pass (keeps main framebuffer strictly RA | COPY_SRC!).
    if !ui_steps.is_empty() {
        let ui_buf_size = ui_instance_bytes.len() as u64;
        let ui_buf_opt = current_slot.ui_instance_buffer.as_ref().map(|(_, b)| b);
        for step in &ui_steps {
            match step {
                PreparedUiStep::LayerPass(lp) => {
                    let target = &current_slot.ui_layers[lp.target_layer_idx];
                    let load_op = if lp.clear {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    } else {
                        wgpu::LoadOp::Load
                    };
                    let mut lpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Runtime UI scratch layer pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &target.view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: load_op,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    if !lp.items.is_empty() {
                        let ui_buf = ui_buf_opt.expect("UI instance buffer allocated");
                        lpass.set_viewport(0.0, 0.0, lp.width as f32, lp.height as f32, 0.0, 1.0);
                        lpass.set_scissor_rect(0, 0, lp.width, lp.height);
                        lpass.set_vertex_buffer(0, ui_buf.slice(0..ui_buf_size));
                        draw_ui_items(
                            &mut lpass,
                            &gpu.ui.quad_f16,
                            &gpu.ui.dummy_bind_group,
                            &ui_tex_bgs,
                            &current_slot.ui_layers,
                            &lp.items,
                        );
                    }
                }
                PreparedUiStep::EffectPass(ep) => {
                    let src = &current_slot.ui_layers[ep.src_layer_idx];
                    let aux = &current_slot.ui_layers[ep.aux_layer_idx];
                    let dst = &current_slot.ui_layers[ep.dst_layer_idx];
                    let uniform = &current_slot.ui_effect_uniforms[ep.uniform_idx];
                    let ebg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("Runtime UI effect bind group"),
                        layout: &gpu.ui.effect_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(&src.view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(&aux.view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: uniform.as_entire_binding(),
                            },
                        ],
                    });
                    let mut epass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Runtime UI effect blur pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &dst.view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    epass.set_viewport(0.0, 0.0, ep.width as f32, ep.height as f32, 0.0, 1.0);
                    epass.set_scissor_rect(0, 0, ep.width, ep.height);
                    epass.set_pipeline(&gpu.ui.effect_pipeline);
                    epass.set_bind_group(0, &ebg, &[]);
                    epass.draw(0..3, 0..1);
                }
            }
        }
    }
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
        if !after_bg_main_items.is_empty() {
            if !batches.is_empty() && after_bg_end_draw > 0 {
                let (_, buf) = current_slot.instance_buffer.as_ref().unwrap();
                pass.set_pipeline(&gpu.pipeline);
                pass.set_vertex_buffer(0, buf.slice(0..instance_buffer_size));
                let mut bound_atlas: Option<usize> = None;
                let mut bound_blend: Option<crate::particles::ParticleBlendMode> = None;
                for (atlas, blend_mode, range) in batches.iter() {
                    if range.start >= after_bg_end_draw {
                        break;
                    }
                    let end = range.end.min(after_bg_end_draw);
                    if bound_blend != Some(*blend_mode) {
                        pass.set_pipeline(match blend_mode {
                            crate::particles::ParticleBlendMode::Normal => &gpu.pipeline,
                            crate::particles::ParticleBlendMode::Additive => &gpu.pipeline_additive,
                        });
                        bound_blend = Some(*blend_mode);
                    }
                    if bound_atlas != Some(*atlas) {
                        pass.set_bind_group(0, &*atlas_bindings[*atlas], &[]);
                        bound_atlas = Some(*atlas);
                    }
                    pass.draw(0..6, range.start..end);
                }
            }
            let ui_buf_size = ui_instance_bytes.len() as u64;
            let (_, ui_buf) = current_slot.ui_instance_buffer.as_ref().unwrap();
            pass.set_vertex_buffer(0, ui_buf.slice(0..ui_buf_size));
            draw_ui_items(
                &mut pass,
                &gpu.ui.quad_rgba8,
                &gpu.ui.dummy_bind_group,
                &after_bg_tex_bgs,
                &current_slot.ui_layers,
                &after_bg_main_items,
            );
            if !batches.is_empty() && after_bg_end_draw < draws.len() as u32 {
                let (_, buf) = current_slot.instance_buffer.as_ref().unwrap();
                pass.set_pipeline(&gpu.pipeline);
                pass.set_vertex_buffer(0, buf.slice(0..instance_buffer_size));
                let mut bound_atlas: Option<usize> = None;
                let mut bound_blend: Option<crate::particles::ParticleBlendMode> = None;
                for (atlas, blend_mode, range) in batches.iter() {
                    if range.end <= after_bg_end_draw {
                        continue;
                    }
                    let start = range.start.max(after_bg_end_draw);
                    if bound_blend != Some(*blend_mode) {
                        pass.set_pipeline(match blend_mode {
                            crate::particles::ParticleBlendMode::Normal => &gpu.pipeline,
                            crate::particles::ParticleBlendMode::Additive => &gpu.pipeline_additive,
                        });
                        bound_blend = Some(*blend_mode);
                    }
                    if bound_atlas != Some(*atlas) {
                        pass.set_bind_group(0, &*atlas_bindings[*atlas], &[]);
                        bound_atlas = Some(*atlas);
                    }
                    pass.draw(0..6, start..range.end);
                }
            }
        } else if !batches.is_empty() {
            let (_, buf) = current_slot.instance_buffer.as_ref().unwrap();
            pass.set_pipeline(&gpu.pipeline);
            pass.set_vertex_buffer(0, buf.slice(0..instance_buffer_size));
            let mut bound_atlas: Option<usize> = None;
            let mut bound_blend: Option<crate::particles::ParticleBlendMode> = None;
            for (atlas, blend_mode, range) in batches.iter() {
                if bound_blend != Some(*blend_mode) {
                    pass.set_pipeline(match blend_mode {
                        crate::particles::ParticleBlendMode::Normal => &gpu.pipeline,
                        crate::particles::ParticleBlendMode::Additive => &gpu.pipeline_additive,
                    });
                    bound_blend = Some(*blend_mode);
                }
                if bound_atlas != Some(*atlas) {
                    pass.set_bind_group(0, &*atlas_bindings[*atlas], &[]);
                    bound_atlas = Some(*atlas);
                }
                pass.draw(0..6, range.clone());
            }
        }
        if !ui_main_items.is_empty() {
            let ui_buf_size = ui_instance_bytes.len() as u64;
            let (_, ui_buf) = current_slot.ui_instance_buffer.as_ref().unwrap();
            pass.set_vertex_buffer(0, ui_buf.slice(0..ui_buf_size));
            draw_ui_items(
                &mut pass,
                &gpu.ui.quad_rgba8,
                &gpu.ui.dummy_bind_group,
                &ui_tex_bgs,
                &current_slot.ui_layers,
                &ui_main_items,
            );
        }
    }
    #[cfg(windows)]
    if let Some((nvenc, out_writer, frame_idx)) = direct_nvenc {
        let bytes = nvenc.swizzle_and_encode(
            &gpu.device,
            &gpu.queue,
            encoder,
            view,
            frame_idx,
            out_writer,
        )?;
        let _ = bytes;
        if scratch.idle_slots.len() < MAX_IDLE_GPU_SLOTS {
            scratch.idle_slots.push(current_slot);
        }
        if let Some(start) = encode_start {
            frame_profile.encode_submit = start.elapsed();
            frame_profile.readback_bytes = 0;
        }
        return Ok(FrameSubmitResult::Encoded(frame_profile));
    }
    if let Some(dst) = preview_dst {
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: dst,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(Some(encoder.finish()));
        if scratch.idle_slots.len() < MAX_IDLE_GPU_SLOTS {
            scratch.idle_slots.push(current_slot);
        }
        if let Some(start) = encode_start {
            frame_profile.encode_submit = start.elapsed();
            frame_profile.readback_bytes = 0;
        }
        return Ok(FrameSubmitResult::Previewed(frame_profile));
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
    if let Some(start) = encode_start {
        frame_profile.encode_submit = start.elapsed();
        frame_profile.readback_bytes = if use_packed_readback {
            rgb_bytes
        } else {
            u64::from(padded) * u64::from(height)
        };
    }
    Ok(FrameSubmitResult::Pending(PendingGpuFrame {
        renderer,
        slot: Some(current_slot),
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
    }))
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_display_list_to_nvenc(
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
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
    collect_profile: bool,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
    nvenc: &mut crate::nvenc_d3d12::NvencD3d12Encoder,
    out: &mut dyn std::io::Write,
    frame_idx: u64,
) -> Result<GpuFrameProfile> {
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
    match submit_frame_inner(
        renderer,
        &atlases,
        width,
        height,
        aspect,
        base,
        draws,
        after_background_plan,
        ui_plan,
        collect_profile,
        draw_preparation,
        Some((nvenc, out, frame_idx)),
    )? {
        FrameSubmitResult::Encoded(profile) => Ok(profile),
        FrameSubmitResult::Pending(_) => unreachable!("direct NVENC was not expected"),
        FrameSubmitResult::Previewed(_) => unreachable!("preview destination was not requested"),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_display_list_to_preview_texture(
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
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
    collect_profile: bool,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
    preview_dst: &wgpu::Texture,
) -> Result<GpuFrameProfile> {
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
    match submit_frame_inner_ext(
        renderer,
        &atlases,
        width,
        height,
        aspect,
        base,
        draws,
        after_background_plan,
        ui_plan,
        collect_profile,
        draw_preparation,
        None,
        Some(preview_dst),
    )? {
        FrameSubmitResult::Previewed(profile) => Ok(profile),
        _ => unreachable!("preview destination was requested"),
    }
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

fn draw_ui_items<'a>(
    pass: &mut wgpu::RenderPass<'a>,
    pipelines: &'a [wgpu::RenderPipeline; 4],
    dummy_bg: &'a wgpu::BindGroup,
    tex_bgs: &'a [Arc<wgpu::BindGroup>],
    layers: &'a [UiLayerTex],
    items: &'a [UiDrawItem],
) {
    let mut cur_blend: Option<usize> = None;
    let mut cur_bind: Option<(&wgpu::BindGroup, usize)> = None;
    let mut idx = 0_usize;
    while idx < items.len() {
        let item = &items[idx];
        if cur_blend != Some(item.blend_idx) {
            pass.set_pipeline(&pipelines[item.blend_idx]);
            cur_blend = Some(item.blend_idx);
        }
        let (bg, key): (&wgpu::BindGroup, usize) = match &item.bind {
            UiBindRef::Dummy => (dummy_bg, 0),
            UiBindRef::Tex(t) => (&*tex_bgs[*t], (1 << 30) | *t),
            UiBindRef::Masked(m) => (m, usize::MAX),
            UiBindRef::Layer(l) => (&layers[*l].bind_group, (2 << 30) | *l),
        };
        if key == usize::MAX || cur_bind.is_none_or(|(_, k)| k != key) {
            pass.set_bind_group(0, bg, &[]);
            cur_bind = if key == usize::MAX {
                None
            } else {
                Some((bg, key))
            };
        }
        let start = item.instance_index;
        let mut end = start + 1;
        // Batch consecutive instances with identical blend mode and bind group.
        if key != usize::MAX {
            while idx + 1 < items.len() {
                let next = &items[idx + 1];
                if next.blend_idx != item.blend_idx || next.instance_index != end {
                    break;
                }
                let same_bind = match (&item.bind, &next.bind) {
                    (UiBindRef::Dummy, UiBindRef::Dummy) => true,
                    (UiBindRef::Tex(a), UiBindRef::Tex(b)) => a == b,
                    (UiBindRef::Layer(a), UiBindRef::Layer(b)) => a == b,
                    _ => false,
                };
                if !same_bind {
                    break;
                }
                end += 1;
                idx += 1;
            }
        }
        pass.draw(0..6, start..end);
        idx += 1;
    }
}

#[cfg(test)]
pub(crate) fn render_ui_plan_onto_clear_rgb(
    renderer: &GpuRenderer,
    base: [u8; 3],
    plan: &crate::render_ui::UiGpuPlan,
) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    render_into(
        renderer,
        &[],
        plan.width,
        plan.height,
        f64::from(plan.width) / f64::from(plan.height),
        FrameBase::Clear(base),
        Vec::new(),
        Some(plan),
        None,
        &mut out,
    )?;
    Ok(out)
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
    profile: Option<&mut GpuFrameProfile>,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
    out_rgb: &mut Vec<u8>,
) -> Result<()> {
    render_display_list_with_ui_into(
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
        None,
        None,
        profile,
        skin_mode,
        out_rgb,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_display_list_with_ui_into(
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
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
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
    render_into_with_after_background(
        renderer,
        &atlases,
        width,
        height,
        aspect,
        base,
        draws,
        after_background_plan,
        ui_plan,
        profile.as_deref_mut(),
        out_rgb,
    )
}

#[cfg(test)]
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
    submit_display_list_with_ui(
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
        None,
        None,
        collect_profile,
        skin_mode,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn submit_display_list_with_ui<'a>(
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
    after_background_plan: Option<&crate::render_ui::UiGpuPlan>,
    ui_plan: Option<&crate::render_ui::UiGpuPlan>,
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
    submit_frame_with_after_background(
        renderer,
        &atlases,
        width,
        height,
        aspect,
        base,
        draws,
        after_background_plan,
        ui_plan,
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
            || (bg.rgba.len() != bg.width as usize * bg.height as usize * 4
                && !(matches!(bg_identity, AtlasIdentity::Streaming { .. }) && bg.rgba.is_empty()))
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
            blend_mode: crate::particles::ParticleBlendMode::Normal,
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
            blend_mode: crate::particles::ParticleBlendMode::Normal,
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
            blend_mode: crate::particles::ParticleBlendMode::Normal,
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
                blend_mode: d.blend_mode,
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

    #[test]
    fn experimental_vulkan_packed_readback_keeps_other_vendors_on_safe_path() {
        assert!(!allow_packed_readback_backend(
            wgpu::Backend::Vulkan,
            0x10de,
            false
        ));
        assert!(allow_packed_readback_backend(
            wgpu::Backend::Vulkan,
            0x10de,
            true
        ));
        assert!(!allow_packed_readback_backend(
            wgpu::Backend::Vulkan,
            0x1002,
            true
        ));
        assert!(!allow_packed_readback_backend(
            wgpu::Backend::Vulkan,
            0x8086,
            true
        ));
        assert!(!allow_packed_readback_backend(
            wgpu::Backend::Vulkan,
            0,
            true
        ));
        assert!(allow_packed_readback_backend(
            wgpu::Backend::Metal,
            0,
            false
        ));
    }

    /// Catastrophic-fault gate for GPU-vs-CPU comparisons. Exact pixel equality
    /// is not required: GPU blending, NVENC-adjacent colour paths and hardware
    /// filtering legitimately differ by small amounts. The check only rejects
    /// broad drift (mean absolute difference above 6) or frequent large
    /// outliers (more than 1% of channel values differing by over 48).
    fn assert_no_catastrophic_gpu_fault(gpu: &[u8], cpu: &[u8], context: &str) {
        assert_eq!(gpu.len(), cpu.len(), "{context}: length mismatch");
        let total = gpu.len() as u64;
        let mut sum = 0_u64;
        let mut over_48 = 0_u64;
        for (a, b) in gpu.iter().zip(cpu) {
            let d = u64::from(a.abs_diff(*b));
            sum += d;
            if d > 48 {
                over_48 += 1;
            }
        }
        let mae = sum as f64 / total.max(1) as f64;
        assert!(
            mae <= 6.0,
            "{context}: GPU diverged from CPU, mean absolute difference {mae:.3} > 6"
        );
        assert!(
            over_48 * 100 < total,
            "{context}: {over_48} of {total} channel values differ by more than 48 (limit 1%)"
        );
    }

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
            blend_mode: crate::particles::ParticleBlendMode::Normal,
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
            blend_mode: crate::particles::ParticleBlendMode::Normal,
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

    fn nv12_test_frame(width: u32, height: u32, luma: u8) -> crate::export_mv::MvNv12Frame {
        let y_len = (width * height) as usize;
        let mut data = vec![luma; y_len];
        data.extend(std::iter::repeat_n(128_u8, y_len / 2));
        crate::export_mv::MvNv12Frame {
            width,
            height,
            data,
            brightness: 1.0,
            color_matrix: crate::export_mv::MvColorMatrix::Bt601,
            full_range: false,
        }
    }

    fn read_back_rgba_texture(gpu: &GpuRenderer, texture: &wgpu::Texture) -> Vec<u8> {
        let size = texture.size();
        let row = size.width * 4;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("streaming MV test readback"),
            size: u64::from(padded) * u64::from(size.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("streaming MV test readback encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(size.height),
                },
            },
            size,
        );
        gpu.gpu.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        gpu.gpu
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
        rx.recv().unwrap().unwrap();
        let mapped = slice.get_mapped_range().unwrap();
        let mut out = Vec::with_capacity((row * size.height) as usize);
        for y in 0..size.height {
            let start = (y * padded) as usize;
            out.extend_from_slice(&mapped[start..start + row as usize]);
        }
        drop(mapped);
        buffer.unmap();
        out
    }

    #[test]
    fn interleaved_streaming_mv_streams_keep_their_own_frames() {
        let gpu = GpuRenderer::shared().unwrap();
        let frame_a = nv12_test_frame(64, 64, 40);
        let frame_b = nv12_test_frame(64, 64, 200);
        let frame_c = nv12_test_frame(32, 32, 120);
        let stream_a = next_streaming_stream_id();
        let stream_b = next_streaming_stream_id();
        let stream_c = next_streaming_stream_id();
        let id_a = next_streaming_atlas_identity(stream_a);
        let id_b = next_streaming_atlas_identity(stream_b);
        let id_c = next_streaming_atlas_identity(stream_c);
        let gen_of = |identity: AtlasIdentity| match identity {
            AtlasIdentity::Streaming { generation, .. } => generation,
            AtlasIdentity::Content(_) => unreachable!("streaming identity"),
        };

        gpu.upload_streaming_mv_nv12(&frame_a, stream_a, gen_of(id_a))
            .unwrap();
        let (texture_a, _, _) = gpu.atlas_texture(&[], 64, 64, id_a).unwrap();
        let expected_a = read_back_rgba_texture(gpu, &texture_a);

        gpu.upload_streaming_mv_nv12(&frame_b, stream_b, gen_of(id_b))
            .unwrap();
        let (texture_b, _, _) = gpu.atlas_texture(&[], 64, 64, id_b).unwrap();
        let expected_b = read_back_rgba_texture(gpu, &texture_b);
        assert_ne!(expected_a, expected_b, "test frames must differ");

        // Stream A must still draw its own frame after stream B uploaded.
        let (after_b, _, _) = gpu.atlas_texture(&[], 64, 64, id_a).unwrap();
        assert_eq!(after_b.size().width, 64);
        assert_eq!(read_back_rgba_texture(gpu, &after_b), expected_a);

        // A differently sized stream must not blank or resize stream A's background.
        gpu.upload_streaming_mv_nv12(&frame_c, stream_c, gen_of(id_c))
            .unwrap();
        let (after_c, _, _) = gpu.atlas_texture(&[], 64, 64, id_a).unwrap();
        assert_eq!(after_c.size().width, 64);
        assert_eq!(after_c.size().height, 64);
        assert_eq!(read_back_rgba_texture(gpu, &after_c), expected_a);
    }

    #[test]
    fn released_streaming_mv_stream_frees_its_gpu_slot() {
        let gpu = GpuRenderer::shared().unwrap();
        let stream = next_streaming_stream_id();
        let frame = nv12_test_frame(16, 16, 90);
        let AtlasIdentity::Streaming { generation, .. } = next_streaming_atlas_identity(stream)
        else {
            unreachable!("streaming identity")
        };
        gpu.upload_streaming_mv_nv12(&frame, stream, generation)
            .unwrap();
        assert!(gpu.has_streaming_mv_stream(stream));
        // A decoder drop releases its slot; the shared renderer is the one used by exports.
        release_shared_streaming_mv_stream(stream);
        assert!(!gpu.has_streaming_mv_stream(stream));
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
            blend_mode: crate::particles::ParticleBlendMode::Normal,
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
        assert_no_catastrophic_gpu_fault(&gpu_rgb, &cpu_rgb, "particle framebuffer");
    }

    #[test]
    fn additive_particle_sprites_match_cpu_and_differ_from_normal() {
        let corners = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let skin = crate::formats::SkinAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![0; 4],
            sprites: BTreeMap::new(),
        };
        let particles = crate::formats::ParticleAssets {
            width: 2,
            height: 1,
            interpolation: false,
            // Sprite 0: opaque non-black base; sprite 1: translucent overlay.
            rgba: vec![100, 120, 140, 255, 200, 160, 80, 192],
            sprites: vec![
                crate::formats::ParticleSpriteAsset {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
                crate::formats::ParticleSpriteAsset {
                    x: 1,
                    y: 0,
                    width: 1,
                    height: 1,
                },
            ],
            effects: BTreeMap::new(),
            warnings: vec![],
        };
        let base_draw = crate::particles::ParticleSpriteDraw {
            sprite_id: 0,
            corners,
            color: [255, 255, 255],
            alpha: 1.0,
            order: (0, 0, 0, 0),
            blend_mode: crate::particles::ParticleBlendMode::Normal,
        };
        let make_draws = |blend_mode| {
            vec![
                base_draw.clone(),
                crate::particles::ParticleSpriteDraw {
                    sprite_id: 1,
                    corners,
                    color: [255, 255, 255],
                    alpha: 0.75,
                    order: (1, 0, 0, 0),
                    blend_mode,
                },
            ]
        };
        let transform = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ];
        let gpu = GpuRenderer::shared().unwrap();
        let skin_id = atlas_identity(&skin.rgba, skin.width, skin.height);
        let particle_id = atlas_identity(&particles.rgba, particles.width, particles.height);

        let normal_draws = make_draws(crate::particles::ParticleBlendMode::Normal);
        let additive_draws = make_draws(crate::particles::ParticleBlendMode::Additive);

        let normal_gpu = render_display_list_rgb(
            gpu,
            &crate::runtime::DisplayList::default(),
            4,
            4,
            1.0,
            &skin,
            skin_id,
            &BTreeMap::new(),
            &transform,
            None,
            Some((&particles, &normal_draws, &transform, particle_id)),
            None,
        )
        .unwrap();
        let additive_gpu = render_display_list_rgb(
            gpu,
            &crate::runtime::DisplayList::default(),
            4,
            4,
            1.0,
            &skin,
            skin_id,
            &BTreeMap::new(),
            &transform,
            None,
            Some((&particles, &additive_draws, &transform, particle_id)),
            None,
        )
        .unwrap();

        let mut normal_cpu = vec![0u8; 4 * 4 * 3];
        crate::runtime::DisplayList::composite_particle_sprites(
            &mut normal_cpu,
            4,
            4,
            1.0,
            &particles,
            &normal_draws,
            &transform,
        )
        .unwrap();
        let mut additive_cpu = vec![0u8; 4 * 4 * 3];
        crate::runtime::DisplayList::composite_particle_sprites(
            &mut additive_cpu,
            4,
            4,
            1.0,
            &particles,
            &additive_draws,
            &transform,
        )
        .unwrap();

        assert_no_catastrophic_gpu_fault(&normal_gpu, &normal_cpu, "normal particle sprites");
        assert_no_catastrophic_gpu_fault(&additive_gpu, &additive_cpu, "additive particle sprites");

        // Verify clamped saturating sum math: clamp(dst + src * a, 0, 255).
        let a = (192.0_f64 / 255.0) * 0.75;
        let expected_additive = [
            (100.0 + 200.0 * a).clamp(0.0, 255.0).round() as u8,
            (120.0 + 160.0 * a).clamp(0.0, 255.0).round() as u8,
            (140.0 + 80.0 * a).clamp(0.0, 255.0).round() as u8,
        ];
        for (px_idx, (add_px, norm_px)) in additive_gpu
            .chunks_exact(3)
            .zip(normal_gpu.chunks_exact(3))
            .enumerate()
        {
            for ch in 0..3 {
                assert!(
                    add_px[ch].abs_diff(expected_additive[ch]) <= 2,
                    "pixel {px_idx} channel {ch}: got {}, expected {} (additive sum)",
                    add_px[ch],
                    expected_additive[ch]
                );
                assert!(
                    add_px[ch] > norm_px[ch].saturating_add(20),
                    "pixel {px_idx} channel {ch}: additive {} must exceed normal {} clearly",
                    add_px[ch],
                    norm_px[ch]
                );
            }
        }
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
            blend_mode: crate::particles::ParticleBlendMode::Normal,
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

    #[test]
    fn runtime_ui_gpu_matches_cpu_oracle_across_hud_features() {
        use crate::render_ui::*;
        let gpu = GpuRenderer::shared().unwrap();
        let (width, height) = (320_u32, 180_u32);
        let base = [24_u8, 30, 48];

        // Build synthetic RGBA sprite + soft alpha mask bitmaps.
        let mut sprite_rgba = vec![0_u8; 32 * 32 * 4];
        let mut mask_rgba = vec![0_u8; 32 * 32 * 4];
        for y in 0..32_u32 {
            for x in 0..32_u32 {
                let off = ((y * 32 + x) * 4) as usize;
                let dx = x as f32 - 15.5;
                let dy = y as f32 - 15.5;
                let dist = (dx * dx + dy * dy).sqrt();
                let a = ((14.0 - dist) * 40.0).clamp(0.0, 255.0) as u8;
                sprite_rgba[off] = (x * 8).min(255) as u8;
                sprite_rgba[off + 1] = (y * 8).min(255) as u8;
                sprite_rgba[off + 2] = 220;
                sprite_rgba[off + 3] = a;
                let m = if x >= 4 && x < 28 && y >= 6 && y < 26 {
                    255
                } else {
                    0
                };
                mask_rgba[off..off + 4].copy_from_slice(&[255, 255, 255, m]);
            }
        }
        let sprite = UiBitmap {
            width: 32,
            height: 32,
            rgba: Arc::new(sprite_rgba),
        };
        let mask = UiBitmap {
            width: 32,
            height: 32,
            rgba: Arc::new(mask_rgba),
        };
        let mut config = RendererUiConfig::default();
        config.mode = GameplayUiMode::Custom;
        config.enabled = true;
        config.design_size = [320, 180];
        config.fit = UiFitMode::Stretch;
        config.assets.insert("orb".into(), "orb.png".into());
        config.assets.insert("mask".into(), "mask.png".into());
        config.loaded_assets.insert("orb".into(), Arc::new(sprite));
        config.loaded_assets.insert("mask".into(), Arc::new(mask));
        config.elements = vec![
            // Rounded rectangle with border
            UiElement {
                id: "panel".into(),
                z_index: 1,
                opacity: 0.85,
                layout: UiLayout {
                    x: 0.05,
                    y: 0.08,
                    width: 0.35,
                    height: 0.28,
                    ..Default::default()
                },
                kind: UiElementKind::Rectangle {
                    color: [40, 80, 140, 200],
                    border: Some([220, 240, 255, 230]),
                    radius: 8.0,
                },
                ..Default::default()
            },
            // Built-in 5x7 text
            UiElement {
                id: "label".into(),
                z_index: 2,
                layout: UiLayout {
                    x: 0.08,
                    y: 0.14,
                    width: 0.28,
                    height: 0.12,
                    ..Default::default()
                },
                kind: UiElementKind::Text {
                    text: "COMBO 42".into(),
                    value: None,
                    color: [255, 240, 180, 255],
                    font_size: 14.0,
                    font: None,
                    align: UiTextAlign::Center,
                },
                ..Default::default()
            },
            // Masked gauge (fill_asset + mask_asset)
            UiElement {
                id: "life-gauge".into(),
                z_index: 3,
                layout: UiLayout {
                    x: 0.05,
                    y: 0.72,
                    width: 0.45,
                    height: 0.16,
                    ..Default::default()
                },
                kind: UiElementKind::Gauge {
                    value: UiExpression::Constant { value: 750.0 },
                    maximum: UiExpression::Constant { value: 1000.0 },
                    orientation: UiGaugeOrientation::LeftToRight,
                    fill: [0, 255, 0, 255],
                    track: [20, 20, 20, 160],
                    fill_asset: Some("orb".into()),
                    fill_source: None,
                    mask_asset: Some("mask".into()),
                },
                ..Default::default()
            },
            // Rotated textured sprite with tint & opacity
            UiElement {
                id: "orb-rot".into(),
                z_index: 4,
                opacity: 0.9,
                layout: UiLayout {
                    x: 0.25,
                    y: 0.50,
                    width: 0.16,
                    height: 0.28,
                    anchor: UiAnchor::Center,
                    rotation: 22.0,
                    ..Default::default()
                },
                kind: UiElementKind::Image {
                    asset: "orb".into(),
                    tint: Some([255, 200, 150, 255]),
                },
                ..Default::default()
            },
            // Isolation group with Normal + Add + Glow + Light(backlight)
            UiElement {
                id: "iso-base".into(),
                z_index: 10,
                isolation_group: Some("combo-number".into()),
                blend_mode: UiBlendMode::Normal,
                layout: UiLayout {
                    x: 0.68,
                    y: 0.45,
                    width: 0.18,
                    height: 0.32,
                    anchor: UiAnchor::Center,
                    ..Default::default()
                },
                kind: UiElementKind::Image {
                    asset: "orb".into(),
                    tint: None,
                },
                ..Default::default()
            },
            UiElement {
                id: "iso-pop-glow".into(),
                z_index: 11,
                opacity: 0.72,
                isolation_group: Some("combo-number".into()),
                blend_mode: UiBlendMode::Add,
                layout: UiLayout {
                    x: 0.68,
                    y: 0.45,
                    width: 0.18,
                    height: 0.32,
                    anchor: UiAnchor::Center,
                    ..Default::default()
                },
                raster_effects: vec![
                    UiRasterEffect::Glow {
                        strength: UiExpression::Constant { value: 65.0 },
                        blur: 5.0,
                    },
                    UiRasterEffect::Light {
                        strength: UiExpression::Constant { value: 55.0 },
                        backlight: true,
                    },
                ],
                kind: UiElementKind::Image {
                    asset: "orb".into(),
                    tint: Some([255, 255, 255, 255]),
                },
                ..Default::default()
            },
        ];
        config.validate().unwrap();
        let state = UiFrameState::default();

        let mut cpu_rgb = base.repeat((width * height) as usize);
        render_gameplay_ui(&mut cpu_rgb, width, height, &config, &state).unwrap();

        let plan = build_gameplay_ui_gpu_plan(width, height, &config, &state)
            .unwrap()
            .expect("custom UI should produce a GPU plan");
        let gpu_rgb = render_ui_plan_onto_clear_rgb(gpu, base, &plan).unwrap();

        let mut max_err = 0_u32;
        let mut sum_err = 0_u64;
        let mut gt1 = 0_u64;
        let mut gt2 = 0_u64;
        let mut gt48 = 0_u64;
        let total_channels = (width * height * 3) as u64;
        let mut iso_sum = 0_u64;
        let mut iso_max = 0_u32;
        let mut rest_sum = 0_u64;
        let mut rest_max = 0_u32;
        let mut rest_nonzero = 0_u64;
        for (i, (a, b)) in gpu_rgb.iter().zip(cpu_rgb.iter()).enumerate() {
            let d = (*a as i32 - *b as i32).unsigned_abs();
            let px = i / 3;
            let x = px % width as usize;
            let y = px / width as usize;
            if (185..252).contains(&x) && (48..115).contains(&y) {
                iso_sum += u64::from(d);
                iso_max = iso_max.max(d);
            } else {
                rest_sum += u64::from(d);
                rest_max = rest_max.max(d);
                if d > 0 {
                    rest_nonzero += 1;
                }
            }
            max_err = max_err.max(d);
            sum_err += u64::from(d);
            if d > 1 {
                gt1 += 1;
            }
            if d > 2 {
                gt2 += 1;
            }
            if d > 48 {
                gt48 += 1;
            }
        }
        eprintln!(
            "  breakdown: iso(max={iso_max} sum={iso_sum}) rest(max={rest_max} sum={rest_sum} nonzero_ch={rest_nonzero})"
        );
        let mae = sum_err as f64 / total_channels as f64;
        eprintln!(
            "GPU UI vs CPU oracle ({width}x{height}): adapter={} max_err={max_err} mae={mae:.6} gt1={gt1} gt2={gt2} gt48={gt48} commands={} textures={}",
            gpu.adapter,
            plan.commands.len(),
            plan.textures.len()
        );
        // Catastrophic-fault gate only: hardware blending and filtering may differ
        // from the CPU oracle by small rounding amounts (see assert_no_catastrophic_gpu_fault).
        assert!(
            mae <= 6.0 && gt48 * 100 < total_channels,
            "GPU UI diverged from CPU oracle: max_err={max_err}, mae={mae:.6}, gt48={gt48} of {total_channels}"
        );
    }

    fn invbilinear_newton_ref(
        coord: [f32; 2],
        p00: [f32; 2],
        p01: [f32; 2],
        p11: [f32; 2],
        p10: [f32; 2],
    ) -> [f32; 2] {
        let cross = [
            p11[0] - p10[0] - p01[0] + p00[0],
            p11[1] - p10[1] - p01[1] + p00[1],
        ];
        let mut uv = [0.5_f32, 0.5_f32];
        for _ in 0..12 {
            let point = [
                p00[0]
                    + uv[0] * (p10[0] - p00[0])
                    + uv[1] * (p01[0] - p00[0])
                    + uv[0] * uv[1] * cross[0],
                p00[1]
                    + uv[0] * (p10[1] - p00[1])
                    + uv[1] * (p01[1] - p00[1])
                    + uv[0] * uv[1] * cross[1],
            ];
            let err = [point[0] - coord[0], point[1] - coord[1]];
            if err[0].abs().max(err[1].abs()) < 1e-7 {
                return uv;
            }
            let du = [
                p10[0] - p00[0] + uv[1] * cross[0],
                p10[1] - p00[1] + uv[1] * cross[1],
            ];
            let dv = [
                p01[0] - p00[0] + uv[0] * cross[0],
                p01[1] - p00[1] + uv[0] * cross[1],
            ];
            let det = du[0] * dv[1] - dv[0] * du[1];
            if det.abs() < 1e-12 {
                return [-1000.0, -1000.0];
            }
            uv[0] -= (err[0] * dv[1] - dv[0] * err[1]) / det;
            uv[1] -= (du[0] * err[1] - err[0] * du[1]) / det;
        }
        let point = [
            p00[0]
                + uv[0] * (p10[0] - p00[0])
                + uv[1] * (p01[0] - p00[0])
                + uv[0] * uv[1] * cross[0],
            p00[1]
                + uv[0] * (p10[1] - p00[1])
                + uv[1] * (p01[1] - p00[1])
                + uv[0] * uv[1] * cross[1],
        ];
        if (point[0] - coord[0]).abs().max((point[1] - coord[1]).abs()) < 1e-5 {
            uv
        } else {
            [-1000.0, -1000.0]
        }
    }

    fn invbilinear_closed_form(
        coord: [f32; 2],
        p00: [f32; 2],
        p01: [f32; 2],
        p11: [f32; 2],
        p10: [f32; 2],
    ) -> [f32; 2] {
        let cross2d = |a: [f32; 2], b: [f32; 2]| a[0] * b[1] - a[1] * b[0];
        let dot2d = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
        let e = [p10[0] - p00[0], p10[1] - p00[1]];
        let f = [p01[0] - p00[0], p01[1] - p00[1]];
        let g = [
            p11[0] - p10[0] - p01[0] + p00[0],
            p11[1] - p10[1] - p01[1] + p00[1],
        ];
        let h = [coord[0] - p00[0], coord[1] - p00[1]];
        let solve_axis = |a: [f32; 2], b: [f32; 2], t: f32| -> f32 {
            let denom = [a[0] + t * g[0], a[1] + t * g[1]];
            if denom[0].abs().max(denom[1].abs()) < 1e-12 {
                return -1000.0;
            }
            let num = [h[0] - t * b[0], h[1] - t * b[1]];
            if denom[0].abs() > denom[1].abs() {
                num[0] / denom[0]
            } else {
                num[1] / denom[1]
            }
        };

        let edge_scale = dot2d(e, e).max(dot2d(f, f));
        if edge_scale < 1e-24 {
            return [-1000.0, -1000.0];
        }
        if dot2d(g, g) <= 1e-12 * edge_scale {
            let det = cross2d(e, f);
            if det.abs() < 1e-12 {
                return [-1000.0, -1000.0];
            }
            let inv_det = 1.0 / det;
            return [cross2d(h, f) * inv_det, cross2d(e, h) * inv_det];
        }

        let k2 = cross2d(g, f);
        let k1 = cross2d(e, f) + cross2d(h, g);
        let k0 = cross2d(h, e);
        if k2.abs() <= 1e-6 * k1.abs() || k2.abs() < 1e-12 {
            if k1.abs() < 1e-12 {
                return [-1000.0, -1000.0];
            }
            let v = -k0 / k1;
            let u = solve_axis(e, f, v);
            if u < -999.0 {
                return [-1000.0, -1000.0];
            }
            return [u, v];
        }

        let k2_u = cross2d(g, e);
        let k1_u = cross2d(f, e) + cross2d(h, g);
        if k2_u.abs() <= 1e-6 * k1_u.abs() || k2_u.abs() < 1e-12 {
            if k1_u.abs() < 1e-12 {
                return [-1000.0, -1000.0];
            }
            let u = -cross2d(h, f) / k1_u;
            let v = solve_axis(f, e, u);
            if v < -999.0 {
                return [-1000.0, -1000.0];
            }
            return [u, v];
        }

        let disc = k1 * k1 - 4.0 * k2 * k0;
        if disc < 0.0 {
            return [-1000.0, -1000.0];
        }
        let sqrt_disc = disc.max(0.0).sqrt();
        let q = -0.5 * (k1 + if k1 >= 0.0 { sqrt_disc } else { -sqrt_disc });
        let (v1, v2) = if q.abs() > 1e-12 {
            (q / k2, k0 / q)
        } else {
            (
                (-k1 - sqrt_disc) / (2.0 * k2),
                (-k1 + sqrt_disc) / (2.0 * k2),
            )
        };

        if (-1e-5..=1.00001).contains(&v1) {
            let u1 = solve_axis(e, f, v1);
            if (-1e-5..=1.00001).contains(&u1) {
                return [u1, v1];
            }
        }
        if (-1e-5..=1.00001).contains(&v2) {
            let u2 = solve_axis(e, f, v2);
            if (-1e-5..=1.00001).contains(&u2) {
                return [u2, v2];
            }
        }
        [-1000.0, -1000.0]
    }

    #[test]
    fn invbilinear_closed_form_matches_newton_reference() {
        let eval_quad =
            |p00: [f32; 2], p01: [f32; 2], p11: [f32; 2], p10: [f32; 2], u: f32, v: f32| {
                let cx = p11[0] - p10[0] - p01[0] + p00[0];
                let cy = p11[1] - p10[1] - p01[1] + p00[1];
                [
                    p00[0] + u * (p10[0] - p00[0]) + v * (p01[0] - p00[0]) + u * v * cx,
                    p00[1] + u * (p10[1] - p00[1]) + v * (p01[1] - p00[1]) + u * v * cy,
                ]
            };
        let quads: [(&str, [[f32; 2]; 4]); 5] = [
            // Axis-aligned rectangle (parallelogram fast path)
            ("rect", [[-0.5, -0.4], [-0.5, 0.6], [0.7, 0.6], [0.7, -0.4]]),
            // Skewed / rotated parallelogram (parallelogram fast path)
            (
                "parallelogram",
                [[-0.8, -0.3], [-0.4, 0.5], [0.6, 0.7], [0.2, -0.1]],
            ),
            // Horizontal-horizon perspective trapezoid (trapezoid fast path, k2 == 0)
            (
                "trapezoid_h",
                [[-0.9, -0.8], [-0.35, 0.7], [0.35, 0.7], [0.9, -0.8]],
            ),
            // General convex quad (quadratic fast path, k2 != 0)
            (
                "convex_a",
                [[-0.8, -0.6], [-0.6, 0.5], [0.8, 0.75], [0.55, -0.45]],
            ),
            // Strongly perspective-warped convex quad (quadratic fast path)
            (
                "convex_b",
                [[-1.1, -0.9], [-0.25, 0.85], [0.45, 0.6], [0.95, -0.7]],
            ),
        ];
        let mut max_err = 0.0_f32;
        for (name, [p00, p01, p11, p10]) in quads {
            for iu in 0..=10 {
                for iv in 0..=10 {
                    let u = iu as f32 / 10.0;
                    let v = iv as f32 / 10.0;
                    let coord = eval_quad(p00, p01, p11, p10, u, v);
                    let got = invbilinear_closed_form(coord, p00, p01, p11, p10);
                    let want = invbilinear_newton_ref(coord, p00, p01, p11, p10);
                    let err = (got[0] - want[0]).abs().max((got[1] - want[1]).abs());
                    assert!(
                        err < 1e-4,
                        "{name} at ({u},{v}): got={got:?} want={want:?} err={err}"
                    );
                    max_err = max_err.max(err);
                    // Verify true UV recovery too.
                    let uv_err = (got[0] - u).abs().max((got[1] - v).abs());
                    assert!(
                        uv_err < 1e-4,
                        "{name} true UV mismatch at ({u},{v}): got={got:?} uv_err={uv_err}"
                    );
                }
            }
            // Outside point should be rejected (discarded).
            let outside = eval_quad(p00, p01, p11, p10, 1.5, 0.5);
            let got = invbilinear_closed_form(outside, p00, p01, p11, p10);
            assert!(
                got[0] < -1e-7 || got[0] > 1.0000001 || got[1] < -1e-7 || got[1] > 1.0000001,
                "{name} outside point unexpectedly accepted: {got:?}"
            );
        }
        // Degenerate quads: zero-area, collinear, and collapsed point.
        let degenerates: [(&str, [[f32; 2]; 4], [f32; 2]); 3] = [
            ("point", [[0.1, 0.2]; 4], [0.1, 0.2]),
            (
                "collinear",
                [[0.0, 0.0], [0.5, 0.5], [1.0, 1.0], [0.25, 0.25]],
                [0.5, 0.5],
            ),
            (
                "line_edge",
                [[-0.5, 0.0], [0.5, 0.0], [0.5, 0.0], [-0.5, 0.0]],
                [0.0, 0.0],
            ),
        ];
        for (name, [p00, p01, p11, p10], coord) in degenerates {
            let got = invbilinear_closed_form(coord, p00, p01, p11, p10);
            assert_eq!(
                got,
                [-1000.0, -1000.0],
                "{name} degenerate quad not rejected: {got:?}"
            );
        }
        assert!(max_err < 1e-4, "max_err={max_err}");
    }
}
