//! The game's vector unit maths (VU0 macro code in SLUS_200.71), bit for bit as the converter's `ee` runs it: each
//! op in f32, except the multiply-adds (VMADD / VMADDA: the exact product added in f64, then rounded once more).
//! Angles are the game's units (65536 a turn). No platform maths: only +, -, *, / and sqrt, all IEEE-exact.

/// A VU0 multiply-add: acc + x * y.
pub(super) fn madd(acc: f32, x: f32, y: f32) -> f32 {
    (f64::from(acc) + f64::from(x) * f64::from(y)) as f32
}

const PI: f32 = std::f32::consts::PI;
const HALF_PI: f32 = std::f32::consts::FRAC_PI_2;

/// 0x52CCF0: the sine's odd series (x^9, x^7, x^5, x^3).
const SIN: [u32; 4] = [0x362E_9C14, 0xB94F_B21F, 0x3C08_873E, 0xBE2A_AAA4];

/// The series of 0x28CFD0 / 0x28D390 on x in [-pi/2, pi/2].
fn series(x: f32) -> f32 {
    let c = SIN.map(f32::from_bits);
    let (x2, mut acc) = (x * x, x);
    let (x3, x4) = (x * x2, x2 * x2);
    let (x5, x7) = (x2 * x3, x3 * x4);
    acc = madd(acc, x3, c[3]);
    let x9 = x4 * x5;
    acc = madd(acc, x5, c[2]);
    acc = madd(acc, x7, c[1]);
    madd(acc, x9, c[0])
}

/// 0x28D390: sin(x), x in [-3pi/2, 3pi/2] radians.
pub fn sin(x: f32) -> f32 {
    if HALF_PI < x {
        -series(x - PI)
    } else if x < -HALF_PI {
        -series(x + PI)
    } else {
        series(x)
    }
}

/// 0x28D428: cos(x) = sin(pi/2 - |x|).
pub fn cos(x: f32) -> f32 {
    sin(HALF_PI - x.abs())
}

/// 0x28CFD0: sin of an angle (& 0xFFFF).
pub fn sin16(a: i32) -> f32 {
    let a = a & 0xFFFF;
    let q = a & 0xC000;
    let (a, neg) = if q == 0 || q == 0xC000 { (a, false) } else { (a ^ 0x8000, true) };
    // [64B3E0]: 2pi / 65536
    let v = series(f32::from(a as u16 as i16) * f32::from_bits(0x38C9_0FDB));
    if neg {
        -v
    } else {
        v
    }
}

/// 0x28D160: tan of an angle (folded to [-pi/2, pi/2]): the sine's series over the VRSQRT of 1 - its square.
pub fn tan16(a: i32) -> f32 {
    let mut a = a & 0xFFFF;
    if a & 0xC000 != 0 && a & 0xC000 != 0xC000 {
        a ^= 0x8000;
    }
    let neg = a & 0x8000 != 0;
    let a = if neg { a.wrapping_neg() } else { a } as i16;
    let t = tan_series(f32::from(a) * f32::from_bits(0x38C9_0FDB));
    if neg {
        -t
    } else {
        t
    }
}

/// The tangent's VU code (0x28D1BC / 0x28D588): the sine's series over the VRSQRT of 1 - its square.
fn tan_series(x: f32) -> f32 {
    let s = series(x);
    let r = f64::from(1.0 - s * s).abs().sqrt();
    if r != 0.0 {
        (f64::from(s) / r) as f32
    } else {
        f32::MAX
    }
}

/// 0x28D520: tan(x), x in [-3pi/2, 3pi/2] radians (folded by pi to [-pi/2, pi/2]).
pub fn tan(x: f32) -> f32 {
    let x = if HALF_PI < x {
        x - PI
    } else if x < -HALF_PI {
        x + PI
    } else {
        x
    };
    if x < 0.0 {
        -tan_series(-x)
    } else {
        tan_series(x)
    }
}

/// 0x28D068: cos of an angle.
pub fn cos16(a: i32) -> f32 {
    let a = a & 0xFFFF;
    sin16(0x4000 - if a & 0x8000 != 0 { 0x10000 - a } else { a })
}

/// 0x52CD00 / 0x52CD10: the arctangent's odd series on t = (s - b) / (s + b); 0x52CD20: pi/4 and 32768/pi.
const ATAN: [u32; 8] = [0x3F7F_FFF5, 0xBEAA_A61C, 0x3E4C_40A6, 0xBE0E_6C63, 0x3DC5_77DF, 0xBD65_01C4, 0x3CB3_1652, 0xBB84_D7E7];

/// 0x28D210: the angle of (x, y) (y the sine's side), 0 for (0, 0).
pub fn atan2(y: f32, x: f32) -> u16 {
    if y == 0.0 && x == 0.0 {
        return 0;
    }
    let q = u8::from(y < 0.0) * 2 + u8::from(x < 0.0);
    let (y, x) = (y.abs(), x.abs());
    let (s, b, steep) = if y <= x { (y, x, false) } else { (x, y, true) };
    let c = ATAN.map(f32::from_bits);
    let t = (s - b) / (s + b);
    let t2 = t * t;
    let mut acc = t * c[0];
    let (t3, t4) = (t2 * t, t2 * t2);
    let t5 = t3 * t2;
    acc = madd(acc, t3, c[1]);
    let (t7, t9) = (t4 * t3, t5 * t4);
    acc = madd(acc, t5, c[2]);
    let (t11, t13) = (t7 * t4, t9 * t4);
    acc = madd(acc, t7, c[3]);
    let t15 = t11 * t4;
    for (p, k) in [t9, t11, t13, t15].into_iter().zip(&c[4..]) {
        acc = madd(acc, p, *k);
    }
    let r = (acc + f32::from_bits(0x3F49_0FDB)) * f32::from_bits(0x4622_F983);
    let mut a = r as i32;
    if steep {
        a = 0x4000 - a;
    }
    (match q {
        1 => 0x8000 - a,
        2 => -a,
        3 => a - 0x8000,
        _ => a,
    }) as u16
}

/// The FPU's divide as ee runs it: by zero ±f32::MAX (the sign of a and b's).
pub fn div(a: f32, b: f32) -> f32 {
    if b == 0.0 {
        if (a >= 0.0) != b.is_sign_negative() {
            f32::MAX
        } else {
            -f32::MAX
        }
    } else {
        a / b
    }
}

/// 0x371B00: acos(x) = atan2(sqrt(1 - x * x), x) (the FPU's sqrt takes |x|).
pub fn acos(x: f32) -> u16 {
    atan2((1.0 - x * x).abs().sqrt(), x)
}

/// 0x379648: v's x, y, z scaled to unit length (VRSQRT: 1 / sqrt in f64, rounded once; zero: f32::MAX), w kept.
pub fn normalize(v: [f32; 4]) -> [f32; 4] {
    let s = (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2];
    let r = f64::from(s).abs().sqrt();
    let q = if r != 0.0 { (1.0 / r) as f32 } else { f32::MAX };
    [v[0] * q, v[1] * q, v[2] * q, v[3]]
}

/// 0x379418: a x b (VOPMULA, then VOPMSUB: the product taken from the rounded first one in f64, rounded once), w 0.
pub fn cross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let acc = [a[1] * b[2], a[2] * b[0], a[0] * b[1]];
    let msub = |acc: f32, x: f32, y: f32| (f64::from(acc) - f64::from(x) * f64::from(y)) as f32;
    [msub(acc[0], b[1], a[2]), msub(acc[1], b[2], a[0]), msub(acc[2], b[0], a[1]), 0.0]
}

/// A VU0 matrix (rows vf24..vf27, row vectors: p' = p * M).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mat(pub [[f32; 4]; 4]);

impl Mat {
    /// 0x378DC8
    pub const IDENTITY: Mat = Mat([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    /// Row `r` * self (VMULA / VMADDA / VMADD over the rows).
    fn row(&self, r: [f32; 4]) -> [f32; 4] {
        let m = &self.0;
        std::array::from_fn(|k| madd(madd(madd(m[0][k] * r[0], m[1][k], r[1]), m[2][k], r[2]), m[3][k], r[3]))
    }

    /// The rotations 0x378F68 / 0x379060 / 0x379158 (radians) set two rows from rows `i`, `j`: (c, s) and (-s, c).
    fn turn(&mut self, i: usize, j: usize, r: f32) {
        let (s, c) = (sin(r), cos(r));
        let (mut a, mut b) = ([0.0; 4], [0.0; 4]);
        (a[i], a[j], b[i], b[j]) = (c, s, -s, c);
        let (a, b) = (self.row(a), self.row(b));
        (self.0[i], self.0[j]) = (a, b);
    }

    /// 0x378BD8 / 0x378C00 / 0x378C28: M = R(angle) * M about x / y / z.
    pub fn rot_x(&mut self, a: i32) {
        self.turn(1, 2, radians(a));
    }

    pub fn rot_y(&mut self, a: i32) {
        // (0x379060: the rows are x = (c, 0, -s), z = (s, 0, c))
        self.turn(2, 0, radians(a));
    }

    pub fn rot_z(&mut self, a: i32) {
        self.turn(0, 1, radians(a));
    }

    /// 0x378F28: the origin moved to point `p` (row 3 = `p` * M).
    pub fn translate(&mut self, p: [f32; 3]) {
        self.0[3] = self.row([p[0], p[1], p[2], 1.0]);
    }

    /// 0x378B28: the rows scaled by `s`'s x, y, z.
    pub fn scale(&mut self, s: [f32; 3]) {
        for (r, k) in self.0.iter_mut().zip(s) {
            *r = r.map(|x| x * k);
        }
    }

    /// 0x3792F0: self * `m` (each of self's rows through `m`).
    pub fn mul(&self, m: &Mat) -> Mat {
        Mat(self.0.map(|r| m.row(r)))
    }

    /// 0x379790 / 0x3797D0 with the w the VU writes too: (`p`, `w`) * M, w 1 a point, 0 a direction.
    pub fn apply(&self, p: [f32; 3], w: f32) -> [f32; 4] {
        self.row([p[0], p[1], p[2], w])
    }

    /// 0x379790: point `p` * M.
    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        let r = self.row([p[0], p[1], p[2], 1.0]);
        [r[0], r[1], r[2]]
    }

    /// 0x378B68
    pub fn transpose(&self) -> Mat {
        Mat(std::array::from_fn(|i| std::array::from_fn(|j| self.0[j][i])))
    }

    /// 0x379C30: the inverse of a rotation and a place (the rotation's rows transposed, w 0; the place -(t * R^T),
    /// w the place's).
    pub fn rigid_inverse(&self) -> Mat {
        let m = &self.0;
        let r: [[f32; 4]; 3] = std::array::from_fn(|i| [m[0][i], m[1][i], m[2][i], 0.0]);
        let t = m[3];
        let p: [f32; 4] = std::array::from_fn(|k| madd(madd(r[0][k] * t[0], r[1][k], t[1]), r[2][k], t[2]));
        Mat([r[0], r[1], r[2], [0.0 - p[0], 0.0 - p[1], 0.0 - p[2], t[3]]])
    }

    /// The Euler angles (x, y, z) of the rotation part (0x2417E8's decomposition).
    pub fn euler(&self) -> [u16; 3] {
        let m = &self.0;
        let h = (m[0][0] * m[0][0] + m[0][1] * m[0][1]).sqrt();
        [atan2(m[1][2], m[2][2]), atan2(m[0][2], h).wrapping_neg(), atan2(m[0][1], m[0][0])]
    }
}

/// 0x28EE18: the Euler angles (x, y, z) of the rotation part as the pose turn takes them (y negated, not masked).
pub fn euler_turned(m: &Mat) -> [i32; 3] {
    let m = &m.0;
    let h = (m[1][2] * m[1][2] + m[2][2] * m[2][2]).sqrt();
    [atan2(m[1][2], m[2][2]).into(), -i32::from(atan2(m[0][2], h)), atan2(m[0][1], m[0][0]).into()]
}

/// An angle (as s16) in radians: * 2pi ([64D9B8]) * 2^-16.
fn radians(a: i32) -> f32 {
    f32::from(a as i16) * f32::from_bits(0x40C9_0FDB) * f32::from_bits(0x3780_0000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_series_are_close_to_the_true_functions() {
        for k in -40..=40 {
            let x = k as f32 * 0.1;
            assert!((sin(x.clamp(-4.7, 4.7)) - x.clamp(-4.7, 4.7).sin()).abs() < 1e-5, "{x}");
            assert!((cos(x) - x.cos()).abs() < 1e-5, "{x}");
        }
        assert_eq!((atan2(1.0, 1.0), atan2(0.0, -1.0), atan2(-1.0, 0.0), atan2(0.0, 0.0)), (0x2000, 0x8000, 0xC000, 0));
        assert!((sin16(0x4000) - 1.0).abs() < 1e-6 && cos16(0x8000) < -0.99999);
        for a in [0x1000, 0x2000, 0x3000, 0x9000, 0xF000, -0x2000] {
            let r = f64::from(a as i16) * std::f64::consts::TAU / 65536.0;
            assert!((f64::from(tan16(a)) - r.tan()).abs() < 1e-4, "{a:x}");
        }
    }
}
