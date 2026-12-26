// Copied from Sono-Renderer src/gpu_render.rs UI_EFFECT_SHADER (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md).

struct EffectParams {
  dims: vec4<u32>,       // width, height, radius, mode (0=horiz, 1=vert_glow, 2=vert_backlight, 3=light_gain)
  scalars: vec4<f32>,    // amount_or_factor, paired_taps, source_scale, reserved
  weights: array<vec4<f32>, 65>,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var aux_tex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> params: EffectParams;
@group(0) @binding(3) var linear_sampler: sampler;

@vertex fn vs(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
  var p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
  return vec4<f32>(p[idx], 0.0, 1.0);
}

fn kernel_weight(k: u32) -> f32 {
  let vec_idx = k >> 2u;
  let lane = k & 3u;
  return params.weights[vec_idx][lane];
}

fn paired_sample(tex: texture_2d<f32>, x: i32, y: i32, offset: f32, axis: u32, base_scale: f32, offset_scale: f32) -> vec4<f32> {
  let base = vec2<f32>((f32(x) + 0.5) * base_scale, (f32(y) + 0.5) * base_scale);
  let half_bias = select(vec2<f32>(0.0), vec2<f32>(0.25), base_scale < 0.75);
  let delta = select(vec2<f32>(offset * offset_scale, 0.0), vec2<f32>(0.0, offset * offset_scale), axis == 1u);
  return textureSampleLevel(tex, linear_sampler, (base + half_bias + delta) / vec2<f32>(textureDimensions(tex, 0)), 0.0);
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
    let sourceScale = max(params.scalars.z, 1.0);
    var center = textureLoad(src_tex, vec2<i32>(x, y), 0).a;
    if sourceScale > 1.5 { center = paired_sample(src_tex, x, y, 0.0, 0u, sourceScale, sourceScale).a; }
    var sum = center * kernel_weight(0u);
    if params.scalars.y > 0.5 {
      var k = 1;
      loop {
        if k > radius { break; }
        let w0 = kernel_weight(u32(k));
        let w1 = select(0.0, kernel_weight(u32(k + 1)), k + 1 <= radius);
        let pair = w0 + w1;
        let offset = f32(k) + w1 / max(pair, 1e-30);
        if x - k >= 0 && x + k + 1 < w {
          sum += paired_sample(src_tex, x, y, -offset, 0u, sourceScale, sourceScale).a * pair;
          sum += paired_sample(src_tex, x, y, offset, 0u, sourceScale, sourceScale).a * pair;
        } else {
          if sourceScale <= 1.5 {
            if x-k >= 0 { sum += textureLoad(src_tex, vec2<i32>(x-k,y), 0).a * w0; }
            if x+k < w { sum += textureLoad(src_tex, vec2<i32>(x+k,y), 0).a * w0; }
            if k+1 <= radius && x-k-1 >= 0 { sum += textureLoad(src_tex, vec2<i32>(x-k-1,y), 0).a * w1; }
            if k+1 <= radius && x+k+1 < w { sum += textureLoad(src_tex, vec2<i32>(x+k+1,y), 0).a * w1; }
          } else {
            if x-k >= 0 { sum += paired_sample(src_tex, x, y, -f32(k), 0u, sourceScale, sourceScale).a * w0; }
            if x+k < w { sum += paired_sample(src_tex, x, y, f32(k), 0u, sourceScale, sourceScale).a * w0; }
            if k+1 <= radius && x-k-1 >= 0 { sum += paired_sample(src_tex, x, y, -f32(k+1), 0u, sourceScale, sourceScale).a * w1; }
            if k+1 <= radius && x+k+1 < w { sum += paired_sample(src_tex, x, y, f32(k+1), 0u, sourceScale, sourceScale).a * w1; }
          }
        }
        k += 2;
      }
      return vec4<f32>(sum, 0.0, 0.0, 1.0);
    }
    for (var k = 1; k <= radius; k = k + 1) {
      let wt = kernel_weight(u32(k));
      let xl = x - k;
      let xr = x + k;
      if xl >= 0 {
        if sourceScale <= 1.5 { sum += textureLoad(src_tex, vec2<i32>(xl,y), 0).a * wt; }
        else { sum += paired_sample(src_tex, x, y, -f32(k), 0u, sourceScale, sourceScale).a * wt; }
      }
      if xr < w {
        if sourceScale <= 1.5 { sum += textureLoad(src_tex, vec2<i32>(xr,y), 0).a * wt; }
        else { sum += paired_sample(src_tex, x, y, f32(k), 0u, sourceScale, sourceScale).a * wt; }
      }
    }
    return vec4<f32>(sum, 0.0, 0.0, 1.0);
  }
  let auxBaseScale = select(1.0, 0.5, params.scalars.z > 1.5);
  let auxStepScale = select(1, 2, params.scalars.z > 1.5);
  var centerAux = textureLoad(aux_tex, vec2<i32>(x, y), 0).r;
  if auxBaseScale < 0.75 { centerAux = paired_sample(aux_tex, x, y, 0.0, 1u, auxBaseScale, 1.0).r; }
  var blurred = centerAux * kernel_weight(0u);
  if params.scalars.y > 0.5 {
    var k = 1;
    loop {
      if k > radius { break; }
      let w0 = kernel_weight(u32(k));
      let w1 = select(0.0, kernel_weight(u32(k + 1)), k + 1 <= radius);
      let pair = w0 + w1;
      let offset = f32(k) + w1 / max(pair, 1e-30);
      if y - auxStepScale * (k + 1) >= 0 && y + auxStepScale * (k + 1) < h {
        blurred += paired_sample(aux_tex, x, y, -offset, 1u, auxBaseScale, 1.0).r * pair;
        blurred += paired_sample(aux_tex, x, y, offset, 1u, auxBaseScale, 1.0).r * pair;
      } else {
        if auxBaseScale > 0.75 {
          if y-auxStepScale*k >= 0 { blurred += textureLoad(aux_tex, vec2<i32>(x,y-k), 0).r * w0; }
          if y+auxStepScale*k < h { blurred += textureLoad(aux_tex, vec2<i32>(x,y+k), 0).r * w0; }
          if k+1 <= radius && y-auxStepScale*(k+1) >= 0 { blurred += textureLoad(aux_tex, vec2<i32>(x,y-k-1), 0).r * w1; }
          if k+1 <= radius && y+auxStepScale*(k+1) < h { blurred += textureLoad(aux_tex, vec2<i32>(x,y+k+1), 0).r * w1; }
        } else {
          if y-auxStepScale*k >= 0 { blurred += paired_sample(aux_tex, x, y, -f32(k), 1u, auxBaseScale, 1.0).r * w0; }
          if y+auxStepScale*k < h { blurred += paired_sample(aux_tex, x, y, f32(k), 1u, auxBaseScale, 1.0).r * w0; }
          if k+1 <= radius && y-auxStepScale*(k+1) >= 0 { blurred += paired_sample(aux_tex, x, y, -f32(k+1), 1u, auxBaseScale, 1.0).r * w1; }
          if k+1 <= radius && y+auxStepScale*(k+1) < h { blurred += paired_sample(aux_tex, x, y, f32(k+1), 1u, auxBaseScale, 1.0).r * w1; }
        }
      }
      k += 2;
    }
  } else {
  for (var k = 1; k <= radius; k = k + 1) {
    let wt = kernel_weight(u32(k));
    let yu = y - k;
    let yd = y + k;
      if yu >= 0 {
      if auxBaseScale > 0.75 { blurred += textureLoad(aux_tex, vec2<i32>(x,yu), 0).r * wt; }
      else { blurred += paired_sample(aux_tex, x, y, -f32(k), 1u, auxBaseScale, 1.0).r * wt; }
    }
    if yd < h {
      if auxBaseScale > 0.75 { blurred += textureLoad(aux_tex, vec2<i32>(x,yd), 0).r * wt; }
      else { blurred += paired_sample(aux_tex, x, y, f32(k), 1u, auxBaseScale, 1.0).r * wt; }
    }
  }
  }
  let orig = textureLoad(src_tex, vec2<i32>(x, y), 0);
  if mode == 1u {
    let emission = blurred * params.scalars.x;
    return vec4<f32>(
      clamp(orig.rgb + vec3<f32>(emission), vec3<f32>(0.0), vec3<f32>(1.0)),
      min(orig.a + emission, 1.0)
    );
  }
  let diff = max(blurred - orig.a, 0.0);
  let emission = diff * params.scalars.x;
  return vec4<f32>(
    clamp(orig.rgb + vec3<f32>(emission), vec3<f32>(0.0), vec3<f32>(1.0)),
    min(orig.a + emission, 1.0)
  );
}
