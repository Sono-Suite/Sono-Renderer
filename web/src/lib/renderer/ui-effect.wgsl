// Copied from Sono-Renderer src/gpu_render.rs UI_EFFECT_SHADER (AGPL-3.0-or-later).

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
