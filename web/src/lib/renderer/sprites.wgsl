// Copied from Sono-Renderer src/gpu_render.rs (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md). See crates/renderer-core/UPSTREAM.md.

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
fn scale_mv(texel: vec4<f32>, brightness: f32) -> vec4<f32> {
  return vec4(floor(clamp(texel.rgb * brightness, vec3<f32>(0.0), vec3<f32>(1.0)) * 255.0 + 0.5) / 255.0, texel.a);
}
fn sample_at(atlas: vec4<f32>, interp: f32, x0: i32, y0: i32, fx: f32, fy: f32, brightness: f32) -> vec4<f32> {
  let xlo=i32(atlas.x); let ylo=i32(atlas.y);
  let xhi=xlo+i32(atlas.z)-1; let yhi=ylo+i32(atlas.w)-1;
  let t00=textureLoad(tex,vec2<i32>(clamp(x0,xlo,xhi),clamp(y0,ylo,yhi)),0);
  if interp < 0.5 {
    return select(scale_mv(t00,brightness), t00, brightness == 1.0);
  }
  let t10=textureLoad(tex,vec2<i32>(clamp(x0+1,xlo,xhi),clamp(y0,ylo,yhi)),0);
  let t01=textureLoad(tex,vec2<i32>(clamp(x0,xlo,xhi),clamp(y0+1,ylo,yhi)),0);
  let t11=textureLoad(tex,vec2<i32>(clamp(x0+1,xlo,xhi),clamp(y0+1,ylo,yhi)),0);
  if brightness == 1.0 {
    return floor(((t00*(1.0-fx)+t10*fx)*(1.0-fy)+(t01*(1.0-fx)+t11*fx)*fy)*255.0+0.5)/255.0;
  }
  let a=scale_mv(t00,brightness);
  let b=scale_mv(t10,brightness);
  let c=scale_mv(t01,brightness);
  let d=scale_mv(t11,brightness);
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
  let sampleBrightness = select(1.0, in.frame.w, in.sampling.y > 0.5);
  if in.sampling.y > 0.5 {
    let tx=in.atlas.x+clamp(uv.x,0.0,1.0)*(in.atlas.z-1.0);
    let ty=in.atlas.y+(1.0-clamp(uv.y,0.0,1.0))*(in.atlas.w-1.0);
    texel=sample_at(in.atlas,in.sampling.x,i32(floor(tx)),i32(floor(ty)),fract(tx),fract(ty),sampleBrightness);
  } else {
    let tx=in.atlas.x+clamp(uv.x,0.0,1.0)*in.atlas.z-0.5;
    let ty=in.atlas.y+(1.0-clamp(uv.y,0.0,1.0))*in.atlas.w-0.5;
    texel=sample_at(in.atlas,in.sampling.x,i32(floor(tx)),i32(floor(ty)),fract(tx),fract(ty),1.0);
  }
  let rgb=texel.rgb*in.tint.rgb;
  let outputAlpha = select(in.frame.w, 1.0, in.sampling.y > 0.5);
  return vec4(rgb, texel.a*outputAlpha*in.tint.a);
}
