// Copyright Naoki Shibata 2010 - 2019.
// Distributed under the Boost Software License, Version 1.0.
//    (See accompanying file LICENSE.txt or copy at
//          http://www.boost.org/LICENSE_1_0.txt)
//
// Rust transcription of the single-precision scalar routines of SLEEF
// (src/libm/sleefsp.c, with the evaluation helpers from src/libm/estrin.h and
// the reduction table in src/libm/rempitab.c).
//
// Upstream is built with -ffp-contract=off. Every multiply-add below is
// therefore an explicit multiply followed by an add, and each expression keeps
// the upstream evaluation order (C and Rust both evaluate + and - left to
// right). No fused multiply-add is used anywhere.
//
// Variants: sin, cos, tan, asin, acos, atan, atan2, sinh, cosh, tanh and log
// use the upstream "u35" accuracy routines (about 3.5 ULP); pow uses the "u10"
// routine (about 1 ULP). Arguments and results are f32.

// Constants stay written as upstream writes them.
#![allow(clippy::excessive_precision, clippy::approx_constant)]

#[path = "watch_float_math/table.rs"]
mod table;

use self::table::REMPITABSP;

const INF: f32 = f32::INFINITY;
const NAN: f32 = f32::NAN;

// Range and split constants (misc.h, float variants).
const TRIGRANGEMAX2F: f32 = 125.0;
const TRIGRANGEMAXF: f32 = 39000.0;
const PI_AF: f32 = 3.140625;
const PI_BF: f32 = 0.0009670257568359375;
const PI_CF: f32 = 6.2771141529083251953e-07;
const PI_DF: f32 = 1.2154201256553420762e-10;
const PI_A2F: f32 = 3.1414794921875;
const PI_B2F: f32 = 0.00011315941810607910156;
const PI_C2F: f32 = 1.9841872589410058936e-09;
const L2UF: f32 = 0.693145751953125;
const L2LF: f32 = 1.428606765330187045e-06;
const R_LN2F: f32 = 1.442695040888963407359924681001892137426645954152985934135449406931;

// (float)M_1_PI, (float)(2 * M_1_PI), (float)M_PI, (float)(M_PI / 2).
const FRAC_1_PI_F: f32 = std::f64::consts::FRAC_1_PI as f32;
const TWO_OVER_PI_F: f32 = (2.0 * std::f64::consts::FRAC_1_PI) as f32;
const PI_F: f32 = std::f64::consts::PI as f32;
const PI_OVER_2_CAST: f32 = (std::f64::consts::PI / 2.0) as f32;

// Two-part pi used by the large-argument reduction (rempif).
const PI_HI_F: f32 = 3.1415927410125732422;
const PI_LO_F: f32 = -8.7422776573475857731e-08;

// 2^64 as used by the denormal scaling in the logarithm.
const TWO_POW_64_F: f32 = 18446744073709551616.0;

// ---------------------------------------------------------------------------
// Bit-level helpers (floatToRawIntBits / intBitsToFloat and friends).
// ---------------------------------------------------------------------------

#[inline(always)]
fn fabsfk(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & 0x7fff_ffff)
}

#[inline(always)]
fn mulsignf(x: f32, y: f32) -> f32 {
    f32::from_bits(x.to_bits() ^ (y.to_bits() & 0x8000_0000))
}

#[inline(always)]
fn signf(d: f32) -> f32 {
    mulsignf(1.0, d)
}

// Multiply-add without fusion: x * y + z, rounded after each operation.
#[inline(always)]
fn mlaf(x: f32, y: f32, z: f32) -> f32 {
    x * y + z
}

// C `(int)` conversion of a float, with x86 cvttss2si semantics for
// out-of-range and NaN inputs (0x80000000).
#[inline(always)]
fn cvt(x: f32) -> i32 {
    if x.is_nan() || x >= 2147483648.0 || x < -2147483648.0 {
        i32::MIN
    } else {
        x as i32
    }
}

#[inline(always)]
fn rintfk(x: f32) -> f32 {
    if x < 0.0 {
        cvt(x - 0.5) as f32
    } else {
        cvt(x + 0.5) as f32
    }
}

#[inline(always)]
fn xisnegzerof(x: f32) -> bool {
    x.to_bits() == 0x8000_0000
}

#[inline(always)]
fn xisinff(x: f32) -> bool {
    x == INF || x == -INF
}

#[inline(always)]
fn ilogb2kf(d: f32) -> i32 {
    (((d.to_bits() >> 23) & 0xff) as i32) - 0x7f
}

#[inline(always)]
fn pow2if(q: i32) -> f32 {
    f32::from_bits((q.wrapping_add(0x7f) as u32) << 23)
}

fn ldexpkf(x: f32, q: i32) -> f32 {
    let mut m = q >> 31;
    m = ((m.wrapping_add(q) >> 6) - m) << 4;
    let q = q.wrapping_sub(m << 2);
    m += 127;
    m = if m < 0 { 0 } else { m };
    m = if m > 255 { 255 } else { m };
    let mut u = f32::from_bits((m as u32) << 23);
    let x = x * u * u * u * u;
    u = f32::from_bits((q.wrapping_add(0x7f) as u32) << 23);
    x * u
}

#[inline(always)]
fn ldexp2kf(d: f32, e: i32) -> f32 {
    d * pow2if(e >> 1) * pow2if(e - (e >> 1))
}

#[inline(always)]
fn ldexp3kf(d: f32, e: i32) -> f32 {
    f32::from_bits(d.to_bits().wrapping_add((e << 23) as u32))
}

#[inline(always)]
fn upperf(d: f32) -> f32 {
    f32::from_bits(d.to_bits() & 0xffff_f000)
}

// ---------------------------------------------------------------------------
// Double-float ("Sleef_float2") arithmetic, as in sleefsp.c.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct F2 {
    x: f32,
    y: f32,
}

#[inline(always)]
fn df(h: f32, l: f32) -> F2 {
    F2 { x: h, y: l }
}

#[inline(always)]
fn dfnormalize_f2_f2(t: F2) -> F2 {
    let sx = t.x + t.y;
    let sy = t.x - sx + t.y;
    df(sx, sy)
}

#[inline(always)]
fn dfscale_f2_f2_f(d: F2, s: f32) -> F2 {
    df(d.x * s, d.y * s)
}

#[inline(always)]
fn dfadd2_f2_f_f(x: f32, y: f32) -> F2 {
    let rx = x + y;
    let v = rx - x;
    df(rx, (x - (rx - v)) + (y - v))
}

#[inline(always)]
fn dfadd_f2_f2_f(x: F2, y: f32) -> F2 {
    let rx = x.x + y;
    df(rx, x.x - rx + y + x.y)
}

#[inline(always)]
fn dfadd_f2_f_f2(x: f32, y: F2) -> F2 {
    let rx = x + y.x;
    df(rx, x - rx + y.x + y.y)
}

#[inline(always)]
fn dfadd2_f2_f2_f(x: F2, y: f32) -> F2 {
    let rx = x.x + y;
    let v = rx - x.x;
    let mut ry = (x.x - (rx - v)) + (y - v);
    ry += x.y;
    df(rx, ry)
}

#[inline(always)]
fn dfadd_f2_f2_f2(x: F2, y: F2) -> F2 {
    let rx = x.x + y.x;
    df(rx, x.x - rx + y.x + x.y + y.y)
}

#[inline(always)]
fn dfadd2_f2_f2_f2(x: F2, y: F2) -> F2 {
    let rx = x.x + y.x;
    let v = rx - x.x;
    let mut ry = (x.x - (rx - v)) + (y.x - v);
    ry += x.y + y.y;
    df(rx, ry)
}

#[inline(always)]
fn dfdiv_f2_f2_f2(n: F2, d: F2) -> F2 {
    let t = 1.0f32 / d.x;
    let dh = upperf(d.x);
    let dl = d.x - dh;
    let th = upperf(t);
    let tl = t - th;
    let nhh = upperf(n.x);
    let nhl = n.x - nhh;

    let qx = n.x * t;
    let u = -qx
        + nhh * th
        + nhh * tl
        + nhl * th
        + nhl * tl
        + qx * (1.0 - dh * th - dh * tl - dl * th - dl * tl);
    let qy = t * (n.y - qx * d.y) + u;
    df(qx, qy)
}

#[inline(always)]
fn dfmul_f2_f_f(x: f32, y: f32) -> F2 {
    let xh = upperf(x);
    let xl = x - xh;
    let yh = upperf(y);
    let yl = y - yh;
    let rx = x * y;
    df(rx, xh * yh - rx + xl * yh + xh * yl + xl * yl)
}

#[inline(always)]
fn dfmul_f2_f2_f(x: F2, y: f32) -> F2 {
    let xh = upperf(x.x);
    let xl = x.x - xh;
    let yh = upperf(y);
    let yl = y - yh;
    let rx = x.x * y;
    df(rx, xh * yh - rx + xl * yh + xh * yl + xl * yl + x.y * y)
}

#[inline(always)]
fn dfmul_f2_f2_f2(x: F2, y: F2) -> F2 {
    let xh = upperf(x.x);
    let xl = x.x - xh;
    let yh = upperf(y.x);
    let yl = y.x - yh;
    let rx = x.x * y.x;
    df(
        rx,
        xh * yh - rx + xl * yh + xh * yl + xl * yl + x.x * y.y + x.y * y.x,
    )
}

#[inline(always)]
fn dfsqu_f2_f2(x: F2) -> F2 {
    let xh = upperf(x.x);
    let xl = x.x - xh;
    let rx = x.x * x.x;
    df(
        rx,
        xh * xh - rx + (xh + xh) * xl + xl * xl + x.x * (x.y + x.y),
    )
}

// ---------------------------------------------------------------------------
// Polynomial evaluation (estrin.h, non-FMA MLA = mlaf).
// ---------------------------------------------------------------------------

#[inline(always)]
fn poly4(x: f32, x2: f32, c3: f32, c2: f32, c1: f32, c0: f32) -> f32 {
    mlaf(x2, mlaf(x, c3, c2), mlaf(x, c1, c0))
}

#[inline(always)]
fn poly6(x: f32, x2: f32, x4: f32, c5: f32, c4: f32, c3: f32, c2: f32, c1: f32, c0: f32) -> f32 {
    mlaf(x4, mlaf(x, c5, c4), poly4(x, x2, c3, c2, c1, c0))
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn poly8(
    x: f32,
    x2: f32,
    x4: f32,
    c7: f32,
    c6: f32,
    c5: f32,
    c4: f32,
    c3: f32,
    c2: f32,
    c1: f32,
    c0: f32,
) -> f32 {
    mlaf(
        x4,
        poly4(x, x2, c7, c6, c5, c4),
        poly4(x, x2, c3, c2, c1, c0),
    )
}

// ---------------------------------------------------------------------------
// Large-argument reduction (rempisubf / rempif).
// ---------------------------------------------------------------------------

// Returns (fractional part, integer part) of x in units of 1/4.
fn rempisubf(x: f32) -> (f32, i32) {
    let mut fr = x - 1024.0f32 * (cvt(x * (1.0f32 / 1024.0f32)) as f32);
    let mut qi = ((7 & ((if x > 0.0 { 4 } else { 3 }) + cvt(fr * 8.0))) - 3) >> 1;
    fr = fr - 0.25f32 * (cvt(fr * 4.0 + mulsignf(0.5, x)) as f32);
    fr = if fabsfk(fr) > 0.125 {
        fr - mulsignf(0.5, x)
    } else {
        fr
    };
    fr = if fabsfk(fr) > 1e+10 { 0.0 } else { fr };
    if fabsfk(x) == 0.12499999254941940308f32 {
        fr = x;
        qi = 0;
    }
    (fr, qi)
}

// Table lookup. Infinite and NaN inputs reach one entry past the table; callers
// replace their result with NaN for those inputs, so that entry is read as 0
// instead of reading out of bounds.
#[inline(always)]
fn tbl(i: usize) -> f32 {
    if i < REMPITABSP.len() {
        REMPITABSP[i] as f32
    } else {
        0.0
    }
}

// Returns the reduced argument (double-float) and the quadrant count.
fn rempif(a: f32) -> (F2, i32) {
    let mut a = a;
    let mut ex = ilogb2kf(a) - 25;
    let mut q: i32 = if ex > 90 - 25 { -64 } else { 0 };
    a = ldexp3kf(a, q);
    if ex < 0 {
        ex = 0;
    }
    ex *= 4;
    let ex = ex as usize;

    let mut x = dfmul_f2_f_f(a, tbl(ex));
    let (d, i) = rempisubf(x.x);
    q = i;
    x.x = d;
    x = dfnormalize_f2_f2(x);
    let y = dfmul_f2_f_f(a, tbl(ex + 1));
    x = dfadd2_f2_f2_f2(x, y);
    let (d, i) = rempisubf(x.x);
    q += i;
    x.x = d;
    x = dfnormalize_f2_f2(x);
    let y = dfmul_f2_f2_f(df(tbl(ex + 2), tbl(ex + 3)), a);
    x = dfadd2_f2_f2_f2(x, y);
    x = dfnormalize_f2_f2(x);
    x = dfmul_f2_f2_f2(x, df(PI_HI_F * 2.0, PI_LO_F * 2.0));
    let r = if fabsfk(a) < 0.7 { df(a, 0.0) } else { x };
    (r, q)
}

// Sign-adjusted reduced argument used by the large-argument sin/cos/tan paths.
#[inline(always)]
fn shift_by_half_pi(v: F2, sign_src: f32) -> F2 {
    dfadd2_f2_f2_f2(
        v,
        df(
            mulsignf(PI_HI_F * -0.5, sign_src),
            mulsignf(PI_LO_F * -0.5, sign_src),
        ),
    )
}

// ---------------------------------------------------------------------------
// Trigonometric functions (u35).
// ---------------------------------------------------------------------------

pub(crate) fn sin(d: f32) -> f32 {
    let t = d;
    let mut d = d;
    let q: i32;

    if fabsfk(d) < TRIGRANGEMAX2F {
        q = cvt(rintfk(d * FRAC_1_PI_F));
        d = mlaf(q as f32, -PI_A2F, d);
        d = mlaf(q as f32, -PI_B2F, d);
        d = mlaf(q as f32, -PI_C2F, d);
    } else if fabsfk(d) < TRIGRANGEMAXF {
        q = cvt(rintfk(d * FRAC_1_PI_F));
        d = mlaf(q as f32, -PI_AF, d);
        d = mlaf(q as f32, -PI_BF, d);
        d = mlaf(q as f32, -PI_CF, d);
        d = mlaf(q as f32, -PI_DF, d);
    } else {
        let (mut dfv, i) = rempif(t);
        q = (((i & 3) * 2) + (dfv.x > 0.0) as i32 + 1) >> 2;
        if (i & 1) != 0 {
            dfv = shift_by_half_pi(dfv, dfv.x);
        }
        d = dfv.x + dfv.y;
        if xisinff(t) || t.is_nan() {
            d = NAN;
        }
    }

    let s = d * d;
    if (q & 1) != 0 {
        d = -d;
    }

    let mut u = 2.6083159809786593541503e-06f32;
    u = mlaf(u, s, -0.0001981069071916863322258f32);
    u = mlaf(u, s, 0.00833307858556509017944336f32);
    u = mlaf(u, s, -0.166666597127914428710938f32);

    u = mlaf(s, u * d, d);

    if xisnegzerof(t) {
        u = -0.0f32;
    }
    u
}

pub(crate) fn cos(d: f32) -> f32 {
    let t = d;
    let mut d = d;
    let q: i32;

    if fabsfk(d) < TRIGRANGEMAX2F {
        q = 1 + 2 * cvt(rintfk(d * FRAC_1_PI_F - 0.5));
        d = mlaf(q as f32, -PI_A2F * 0.5, d);
        d = mlaf(q as f32, -PI_B2F * 0.5, d);
        d = mlaf(q as f32, -PI_C2F * 0.5, d);
    } else if fabsfk(d) < TRIGRANGEMAXF {
        q = 1 + 2 * cvt(rintfk(d * FRAC_1_PI_F - 0.5));
        d = mlaf(q as f32, -PI_AF * 0.5, d);
        d = mlaf(q as f32, -PI_BF * 0.5, d);
        d = mlaf(q as f32, -PI_CF * 0.5, d);
        d = mlaf(q as f32, -PI_DF * 0.5, d);
    } else {
        let (mut dfv, i) = rempif(t);
        q = (((i & 3) * 2) + (dfv.x > 0.0) as i32 + 7) >> 1;
        if (i & 1) == 0 {
            let sgn = if dfv.x > 0.0 { 1.0 } else { -1.0 };
            dfv = shift_by_half_pi(dfv, sgn);
        }
        d = dfv.x + dfv.y;
        if xisinff(t) || t.is_nan() {
            d = NAN;
        }
    }

    let s = d * d;
    if (q & 2) == 0 {
        d = -d;
    }

    let mut u = 2.6083159809786593541503e-06f32;
    u = mlaf(u, s, -0.0001981069071916863322258f32);
    u = mlaf(u, s, 0.00833307858556509017944336f32);
    u = mlaf(u, s, -0.166666597127914428710938f32);

    mlaf(s, u * d, d)
}

pub(crate) fn tan(d: f32) -> f32 {
    let mut x = d;
    let q: i32;

    if fabsfk(d) < TRIGRANGEMAX2F * 0.5 {
        q = cvt(rintfk(d * TWO_OVER_PI_F));
        x = mlaf(q as f32, -PI_A2F * 0.5, x);
        x = mlaf(q as f32, -PI_B2F * 0.5, x);
        x = mlaf(q as f32, -PI_C2F * 0.5, x);
    } else if fabsfk(d) < TRIGRANGEMAXF {
        q = cvt(rintfk(d * TWO_OVER_PI_F));
        x = mlaf(q as f32, -PI_AF * 0.5, x);
        x = mlaf(q as f32, -PI_BF * 0.5, x);
        x = mlaf(q as f32, -PI_CF * 0.5, x);
        x = mlaf(q as f32, -PI_DF * 0.5, x);
    } else {
        let (dfv, i) = rempif(d);
        q = i;
        x = dfv.x + dfv.y;
        if xisinff(d) || d.is_nan() {
            x = NAN;
        }
    }

    let s = x * x;
    if (q & 1) != 0 {
        x = -x;
    }

    let s2 = s * s;
    let s4 = s2 * s2;
    let mut u = poly6(
        s,
        s2,
        s4,
        0.00927245803177356719970703f32,
        0.00331984995864331722259521f32,
        0.0242998078465461730957031f32,
        0.0534495301544666290283203f32,
        0.133383005857467651367188f32,
        0.333331853151321411132812f32,
    );

    u = mlaf(s, u * x, x);

    if (q & 1) != 0 {
        u = 1.0 / u;
    }
    u
}

// ---------------------------------------------------------------------------
// Inverse trigonometric functions (u35).
// ---------------------------------------------------------------------------

pub(crate) fn atan(s: f32) -> f32 {
    let mut s = s;
    let mut q: i32 = 0;

    if signf(s) == -1.0 {
        s = -s;
        q = 2;
    }
    if s > 1.0 {
        s = 1.0 / s;
        q |= 1;
    }

    let t = s * s;
    let u = atan_poly_from_square(t);
    let mut t = s + s * (t * u);

    if (q & 1) != 0 {
        t = 1.570796326794896557998982f32 - t;
    }
    if (q & 2) != 0 {
        t = -t;
    }
    t
}

// Same polynomial as `atan_poly`, starting from t = s * s.
#[inline(always)]
fn atan_poly_from_square(t: f32) -> f32 {
    let t2 = t * t;
    let t4 = t2 * t2;
    poly8(
        t,
        t2,
        t4,
        0.00282363896258175373077393f32,
        -0.0159569028764963150024414f32,
        0.0425049886107444763183594f32,
        -0.0748900920152664184570312f32,
        0.106347933411598205566406f32,
        -0.142027363181114196777344f32,
        0.199926957488059997558594f32,
        -0.333331018686294555664062f32,
    )
}

fn atan2kf(y: f32, x: f32) -> f32 {
    let mut y = y;
    let mut x = x;
    let mut q: i32 = 0;

    if x < 0.0 {
        x = -x;
        q = -2;
    }
    if y > x {
        let t = x;
        x = y;
        y = -t;
        q += 1;
    }

    let s = y / x;
    let t = s * s;
    let u = atan_poly_from_square(t);
    let t = u * t * s + s;
    mlaf(q as f32, PI_OVER_2_CAST, t)
}

pub(crate) fn atan2(y: f32, x: f32) -> f32 {
    let mut r = atan2kf(fabsfk(y), x);

    r = mulsignf(r, x);
    if xisinff(x) || x == 0.0 {
        r = PI_F / 2.0
            - (if xisinff(x) {
                signf(x) * PI_OVER_2_CAST
            } else {
                0.0
            });
    }
    if xisinff(y) {
        r = PI_F / 2.0
            - (if xisinff(x) {
                signf(x) * (PI_F / 4.0)
            } else {
                0.0
            });
    }
    if y == 0.0 {
        r = if signf(x) == -1.0 { PI_F } else { 0.0 };
    }

    if x.is_nan() || y.is_nan() {
        NAN
    } else {
        mulsignf(r, y)
    }
}

pub(crate) fn asin(d: f32) -> f32 {
    let o = fabsfk(d) < 0.5;
    let x2 = if o { d * d } else { (1.0 - fabsfk(d)) * 0.5 };
    let x = if o { fabsfk(d) } else { x2.sqrt() };

    let mut u = 0.4197454825e-1_f64 as f32;
    u = mlaf(u, x2, 0.2424046025e-1_f64 as f32);
    u = mlaf(u, x2, 0.4547423869e-1_f64 as f32);
    u = mlaf(u, x2, 0.7495029271e-1_f64 as f32);
    u = mlaf(u, x2, 0.1666677296e+0_f64 as f32);
    u = mlaf(u, x * x2, x);

    let r = if o { u } else { PI_F / 2.0 - 2.0 * u };
    mulsignf(r, d)
}

pub(crate) fn acos(d: f32) -> f32 {
    let o = fabsfk(d) < 0.5;
    let x2 = if o { d * d } else { (1.0 - fabsfk(d)) * 0.5 };
    let mut x = if o { fabsfk(d) } else { x2.sqrt() };
    x = if fabsfk(d) == 1.0 { 0.0 } else { x };

    let mut u = 0.4197454825e-1_f64 as f32;
    u = mlaf(u, x2, 0.2424046025e-1_f64 as f32);
    u = mlaf(u, x2, 0.4547423869e-1_f64 as f32);
    u = mlaf(u, x2, 0.7495029271e-1_f64 as f32);
    u = mlaf(u, x2, 0.1666677296e+0_f64 as f32);

    u *= x * x2;

    let y = 3.1415926535897932f32 / 2.0 - (mulsignf(x, d) + mulsignf(u, d));
    x += u;
    let mut r = if o { y } else { x * 2.0 };
    if !o && d < 0.0 {
        r = dfadd_f2_f2_f(df(PI_HI_F, PI_LO_F), -r).x;
    }
    r
}

// ---------------------------------------------------------------------------
// Hyperbolic functions (u35) and their shared exponentials.
// ---------------------------------------------------------------------------

fn expm1kf(d: f32) -> f32 {
    let q = cvt(rintfk(d * R_LN2F));
    let mut s = mlaf(q as f32, -L2UF, d);
    s = mlaf(q as f32, -L2LF, s);

    let s2 = s * s;
    let s4 = s2 * s2;
    let mut u = poly6(
        s,
        s2,
        s4,
        0.000198527617612853646278381_f64 as f32,
        0.00139304355252534151077271_f64 as f32,
        0.00833336077630519866943359_f64 as f32,
        0.0416664853692054748535156_f64 as f32,
        0.166666671633720397949219_f64 as f32,
        0.5_f64 as f32,
    );

    u = s * s * u + s;

    if q != 0 {
        u = ldexp2kf(u + 1.0, q) - 1.0;
    }
    u
}

fn xexpf(d: f32) -> f32 {
    let q = cvt(rintfk(d * R_LN2F));
    let mut s = mlaf(q as f32, -L2UF, d);
    s = mlaf(q as f32, -L2LF, s);

    let mut u = 0.000198527617612853646278381_f64 as f32;
    u = mlaf(u, s, 0.00139304355252534151077271_f64 as f32);
    u = mlaf(u, s, 0.00833336077630519866943359_f64 as f32);
    u = mlaf(u, s, 0.0416664853692054748535156_f64 as f32);
    u = mlaf(u, s, 0.166666671633720397949219_f64 as f32);
    u = mlaf(u, s, 0.5_f64 as f32);

    u = s * s * u + s + 1.0;
    u = ldexp2kf(u, q);

    if d < -104.0 {
        u = 0.0;
    }
    if d > 104.0 {
        u = INF;
    }
    u
}

pub(crate) fn sinh(x: f32) -> f32 {
    let e = expm1kf(fabsfk(x));
    let mut y = (e + 2.0) / (e + 1.0) * (0.5 * e);

    y = if fabsfk(x) > 88.0 { INF } else { y };
    y = if y.is_nan() { INF } else { y };
    y = mulsignf(y, x);
    if x.is_nan() {
        NAN
    } else {
        y
    }
}

pub(crate) fn cosh(x: f32) -> f32 {
    let e = xexpf(fabsfk(x));
    let mut y = 0.5 * e + 0.5 / e;

    y = if fabsfk(x) > 88.0 { INF } else { y };
    y = if y.is_nan() { INF } else { y };
    if x.is_nan() {
        NAN
    } else {
        y
    }
}

pub(crate) fn tanh(x: f32) -> f32 {
    let mut y = fabsfk(x);
    let d = expm1kf(2.0 * y);
    y = d / (d + 2.0);

    y = if fabsfk(x) > 18.714973875 { 1.0 } else { y };
    y = if y.is_nan() { 1.0 } else { y };
    y = mulsignf(y, x);
    if x.is_nan() {
        NAN
    } else {
        y
    }
}

// ---------------------------------------------------------------------------
// Logarithm (u35) and the double-float logarithm/exponential used by pow.
// ---------------------------------------------------------------------------

pub(crate) fn ln(d: f32) -> f32 {
    let mut d = d;
    let o = d < f32::MIN_POSITIVE;
    if o {
        d *= TWO_POW_64_F;
    }

    let mut e = ilogb2kf(d * (1.0f32 / 0.75f32));
    let m = ldexp3kf(d, -e);

    if o {
        e -= 64;
    }

    let mut x = (m - 1.0) / (m + 1.0);
    let x2 = x * x;

    let mut t = 0.2392828464508056640625f32;
    t = mlaf(t, x2, 0.28518211841583251953125f32);
    t = mlaf(t, x2, 0.400005877017974853515625f32);
    t = mlaf(t, x2, 0.666666686534881591796875f32);
    t = mlaf(t, x2, 2.0f32);

    x = x * t + 0.693147180559945286226764f32 * (e as f32);

    if xisinff(d) {
        x = INF;
    }
    if d < 0.0 || d.is_nan() {
        x = NAN;
    }
    if d == 0.0 {
        x = -INF;
    }
    x
}

fn logkf(d: f32) -> F2 {
    let mut d = d;
    let o = d < f32::MIN_POSITIVE;
    if o {
        d *= TWO_POW_64_F;
    }

    let mut e = ilogb2kf(d * (1.0f32 / 0.75f32));
    let m = ldexp3kf(d, -e);

    if o {
        e -= 64;
    }

    let x = dfdiv_f2_f2_f2(dfadd2_f2_f_f(-1.0, m), dfadd2_f2_f_f(1.0, m));
    let x2 = dfsqu_f2_f2(x);

    let mut t = 0.240320354700088500976562_f64 as f32;
    t = mlaf(t, x2.x, 0.285112679004669189453125_f64 as f32);
    t = mlaf(t, x2.x, 0.400007992982864379882812_f64 as f32);
    let c = df(
        0.66666662693023681640625f32,
        3.69183861259614332084311e-09f32,
    );

    let mut s = dfmul_f2_f2_f(
        df(0.69314718246459960938f32, -1.904654323148236017e-09f32),
        e as f32,
    );
    s = dfadd_f2_f2_f2(s, dfscale_f2_f2_f(x, 2.0));
    s = dfadd_f2_f2_f2(
        s,
        dfmul_f2_f2_f2(
            dfmul_f2_f2_f2(x2, x),
            dfadd2_f2_f2_f2(dfmul_f2_f2_f(x2, t), c),
        ),
    );
    s
}

fn expkf(d: F2) -> f32 {
    let q = cvt(rintfk((d.x + d.y) * R_LN2F));
    let qf = q as f32;

    let mut s = dfadd2_f2_f2_f(d, qf * -L2UF);
    s = dfadd2_f2_f2_f(s, qf * -L2LF);

    s = dfnormalize_f2_f2(s);

    let mut u = 0.00136324646882712841033936f32;
    u = mlaf(u, s.x, 0.00836596917361021041870117f32);
    u = mlaf(u, s.x, 0.0416710823774337768554688f32);
    u = mlaf(u, s.x, 0.166665524244308471679688f32);
    u = mlaf(u, s.x, 0.499999850988388061523438f32);

    let mut t = dfadd_f2_f2_f2(s, dfmul_f2_f2_f(dfsqu_f2_f2(s), u));

    t = dfadd_f2_f_f2(1.0, t);

    u = ldexpkf(t.x + t.y, q);

    if d.x < -104.0 {
        u = 0.0;
    }
    u
}

pub(crate) fn pow(x: f32, y: f32) -> f32 {
    let yi = cvt(y);
    let yisint = (y == yi as f32) || (fabsfk(y) >= 16777216.0);
    let yisodd = ((1 & yi) != 0) && yisint && (fabsfk(y) < 16777216.0);

    let mut result = expkf(dfmul_f2_f2_f(logkf(fabsfk(x)), y));

    result = if result.is_nan() { INF } else { result };
    let sign = if x >= 0.0 {
        1.0
    } else if !yisint {
        NAN
    } else if yisodd {
        -1.0
    } else {
        1.0
    };
    result *= sign;

    let efx = mulsignf(fabsfk(x) - 1.0, y);
    if y.is_infinite() {
        result = if efx < 0.0 {
            0.0
        } else if efx == 0.0 {
            1.0
        } else {
            INF
        };
    }
    if x.is_infinite() || x == 0.0 {
        let head = if yisodd { signf(x) } else { 1.0 };
        let bound = if (if x == 0.0 { -y } else { y }) < 0.0 {
            0.0
        } else {
            INF
        };
        result = head * bound;
    }
    if x.is_nan() || y.is_nan() {
        result = NAN;
    }
    if y == 0.0 || x == 1.0 {
        result = 1.0;
    }
    result
}
