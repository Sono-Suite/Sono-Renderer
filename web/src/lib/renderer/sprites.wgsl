// Copied from Sono-Renderer src/gpu_render.rs (MIT). See crates/renderer-core/UPSTREAM.md.

struct Params {
  corners: array<vec4<f32>, 4>,
  atlas: vec4<f32>, // x, y, width, height
  source_uv_rect: vec4<f32>, // u0, v0, u1, v1
  frame: vec4<f32>, // width, height, aspect, alpha
  tint: vec4<f32>,
  sampling: vec4<f32>, // interpolation, background flag, padding
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var tex: texture_2d<f32>;

struct Out { @builtin(position) pos: vec4<f32>, };
@vertex fn vs(@builtin(vertex_index) index: u32) -> Out {
  let x0 = min(min(p.corners[0].x, p.corners[1].x), min(p.corners[2].x, p.corners[3].x));
  let x1 = max(max(p.corners[0].x, p.corners[1].x), max(p.corners[2].x, p.corners[3].x));
  let y0 = min(min(p.corners[0].y, p.corners[1].y), min(p.corners[2].y, p.corners[3].y));
  let y1 = max(max(p.corners[0].y, p.corners[1].y), max(p.corners[2].y, p.corners[3].y));
  let px0 = clamp(floor((x0 / p.frame.z + 1.0) * 0.5 * p.frame.x), 0.0, p.frame.x);
  let px1 = clamp(ceil((x1 / p.frame.z + 1.0) * 0.5 * p.frame.x), 0.0, p.frame.x);
  let py0 = clamp(floor((1.0-y1) * 0.5 * p.frame.y), 0.0, p.frame.y);
  let py1 = clamp(ceil((1.0-y0) * 0.5 * p.frame.y), 0.0, p.frame.y);
  var points = array<vec2<f32>, 6>(
    vec2(px0,py0), vec2(px1,py0), vec2(px0,py1),
    vec2(px0,py1), vec2(px1,py0), vec2(px1,py1));
  let q = points[index];
  var out: Out;
  out.pos = vec4(q.x / p.frame.x * 2.0 - 1.0, 1.0 - q.y / p.frame.y * 2.0, 0.0, 1.0);
  return out;
}

fn invbilinear(coord: vec2<f32>) -> vec2<f32> {
  let p00=p.corners[0].xy; let p10=p.corners[3].xy; let p01=p.corners[1].xy; let p11=p.corners[2].xy;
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
fn sample_at(x0: i32, y0: i32, fx: f32, fy: f32) -> vec4<f32> {
  let xlo=i32(p.atlas.x); let ylo=i32(p.atlas.y);
  let xhi=xlo+i32(p.atlas.z)-1; let yhi=ylo+i32(p.atlas.w)-1;
  let a=textureLoad(tex,vec2<i32>(clamp(x0,xlo,xhi),clamp(y0,ylo,yhi)),0);
  if p.sampling.x < 0.5 { return a; }
  let b=textureLoad(tex,vec2<i32>(clamp(x0+1,xlo,xhi),clamp(y0,ylo,yhi)),0);
  let c=textureLoad(tex,vec2<i32>(clamp(x0,xlo,xhi),clamp(y0+1,ylo,yhi)),0);
  let d=textureLoad(tex,vec2<i32>(clamp(x0+1,xlo,xhi),clamp(y0+1,ylo,yhi)),0);
  return floor(((a*(1.0-fx)+b*fx)*(1.0-fy)+(c*(1.0-fx)+d*fx)*fy)*255.0+0.5)/255.0;
}
fn triangle_uv(coord: vec2<f32>, ids: vec3<u32>) -> vec2<f32> {
  let a=p.corners[ids.x].xy; let ab=p.corners[ids.y].xy-a; let ac=p.corners[ids.z].xy-a; let ap=coord-a;
  let det=ab.x*ac.y-ab.y*ac.x;
  if abs(det)<1e-12 { return vec2(-1000.0); }
  let beta=(ap.x*ac.y-ap.y*ac.x)/det; let gamma=(ab.x*ap.y-ab.y*ap.x)/det;
  let bary=vec3(1.0-beta-gamma,beta,gamma);
  if min(min(bary.x,bary.y),bary.z)<-1e-7 { return vec2(-1000.0); }
  let w=bary*vec3(p.corners[ids.x].z,p.corners[ids.y].z,p.corners[ids.z].z);
  let sum=w.x+w.y+w.z;
  if abs(sum)<1e-12 { return vec2(-1000.0); }
  var uv=array<vec2<f32>,4>(vec2(0.0,0.0),vec2(0.0,1.0),vec2(1.0,1.0),vec2(1.0,0.0));
  return (w.x*uv[ids.x]+w.y*uv[ids.y]+w.z*uv[ids.z])/sum;
}
fn lightweight_uv(coord: vec2<f32>) -> vec2<f32> {
  let uv=triangle_uv(coord,vec3<u32>(0u,1u,2u));
  if uv.x>-999.0 { return uv; }
  return triangle_uv(coord,vec3<u32>(0u,2u,3u));
}
@fragment fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  if p.sampling.z > 0.5 { return vec4(p.tint.rgb, p.frame.w); }
  let coord=vec2((frag.x/p.frame.x*2.0-1.0)*p.frame.z, 1.0-frag.y/p.frame.y*2.0);
  var uv=vec2<f32>(0.0);
  if p.sampling.w > 0.5 { uv=lightweight_uv(coord); } else { uv=invbilinear(coord); }
  if p.sampling.w > 0.5 {
    if uv.x < -999.0 { discard; }
  } else {
    if uv.x < -1e-7 || uv.x > 1.0000001 || uv.y < -1e-7 || uv.y > 1.0000001 { discard; }
  }
  uv = vec2(
    p.source_uv_rect.x + clamp(uv.x, 0.0, 1.0) * (p.source_uv_rect.z - p.source_uv_rect.x),
    p.source_uv_rect.y + clamp(uv.y, 0.0, 1.0) * (p.source_uv_rect.w - p.source_uv_rect.y));
  var texel: vec4<f32>;
  if p.sampling.y > 0.5 {
    let tx=p.atlas.x+clamp(uv.x,0.0,1.0)*(p.atlas.z-1.0);
    let ty=p.atlas.y+(1.0-clamp(uv.y,0.0,1.0))*(p.atlas.w-1.0);
    texel=sample_at(i32(floor(tx)),i32(floor(ty)),fract(tx),fract(ty));
  } else {
    let tx=p.atlas.x+clamp(uv.x,0.0,1.0)*p.atlas.z-0.5;
    let ty=p.atlas.y+(1.0-clamp(uv.y,0.0,1.0))*p.atlas.w-0.5;
    texel=sample_at(i32(floor(tx)),i32(floor(ty)),fract(tx),fract(ty));
  }
  let rgb=texel.rgb*p.tint.rgb;
  return vec4(rgb, texel.a*p.frame.w*p.tint.a);
}
