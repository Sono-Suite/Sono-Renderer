// Copied from Sono-Renderer src/gpu_render.rs UI_QUAD_SHADER (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md).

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
