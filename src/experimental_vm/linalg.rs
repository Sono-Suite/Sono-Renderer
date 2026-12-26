//! FP64 vector, 4x4 matrix, and quaternion operations.

pub fn vec3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn vec3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn vec3_len_sq(v: [f64; 3]) -> f64 {
    vec3_dot(v, v)
}

pub fn vec3_len(v: [f64; 3]) -> f64 {
    vec3_len_sq(v).sqrt()
}

pub fn vec3_normalize(v: [f64; 3]) -> [f64; 3] {
    let len = vec3_len(v);
    if len == 0.0 || !len.is_finite() {
        [0.0, 0.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

pub fn vec3_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    vec3_len([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// Row-major 4x4 matrix multiplication (`a * b`).
pub fn mat4_mul(a: [f64; 16], b: [f64; 16]) -> [f64; 16] {
    let mut out = [0.0_f64; 16];
    for row in 0..4 {
        for col in 0..4 {
            let mut sum = 0.0_f64;
            for k in 0..4 {
                sum += a[row * 4 + k] * b[k * 4 + col];
            }
            out[row * 4 + col] = sum;
        }
    }
    out
}

/// 4x4 matrix transpose.
pub fn mat4_transpose(m: [f64; 16]) -> [f64; 16] {
    let mut out = [0.0_f64; 16];
    for row in 0..4 {
        for col in 0..4 {
            out[col * 4 + row] = m[row * 4 + col];
        }
    }
    out
}

/// Quaternion multiplication using `[x, y, z, w]` layout.
pub fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// Quaternion normalization using `[x, y, z, w]` layout.
/// Returns identity `[0.0, 0.0, 0.0, 1.0]` for zero-length inputs.
pub fn quat_normalize(q: [f64; 4]) -> [f64; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len == 0.0 || !len.is_finite() {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}

/// Shortest-path spherical linear interpolation between quaternions (`[x, y, z, w]`).
pub fn quat_slerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let a = quat_normalize(a);
    let mut b = quat_normalize(b);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];

    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }

    if dot > 1.0 - 1e-6 {
        return quat_normalize([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]);
    }

    let theta = libm::acos(dot.clamp(-1.0, 1.0));
    let sin_theta = libm::sin(theta);
    let wa = libm::sin((1.0 - t) * theta) / sin_theta;
    let wb = libm::sin(t * theta) / sin_theta;
    quat_normalize([
        wa * a[0] + wb * b[0],
        wa * a[1] + wb * b[1],
        wa * a[2] + wb * b[2],
        wa * a[3] + wb * b[3],
    ])
}
