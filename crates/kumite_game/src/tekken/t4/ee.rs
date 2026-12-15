//! The PS2's float arithmetic as PCSX2 2.8 runs it, for Tekken 4's chaotic drawing-only systems (the arena wind, the
//! cloth) whose branches flip on an ulp: the EE's FPU and VU0 round products and sums toward zero; the FPU's sums
//! (iFPU.cpp FPU_ADD_SUB) first cut the smaller operand to one bit below the larger's last (to its sign 25 exponents
//! apart), VU0's do not; division and square roots to nearest.

use glam::{Mat4, Vec3, Vec4};

/// `s` (+ its error `e`) rounded toward zero.
fn chop(s: f64, e: f64) -> f32 {
    let y = s as f32;
    let over = if f64::from(y) == s { e != 0.0 && (e < 0.0) == (s > 0.0) } else { f64::from(y).abs() > s.abs() };
    if over {
        f32::from_bits(y.to_bits() - 1)
    } else {
        y
    }
}

/// A product (mul.s, VU0's mul).
pub fn mul(a: f32, b: f32) -> f32 {
    chop(f64::from(a) * f64::from(b), 0.0)
}

/// VU0's sum.
pub fn vadd(a: f32, b: f32) -> f32 {
    let (a, b) = (f64::from(a), f64::from(b));
    let s = a + b;
    let v = s - a;
    chop(s, (a - (s - v)) + (b - v))
}

/// The FPU's sum (add.s, and madd.s / madda.s / msub.s after their product).
pub fn add(a: f32, b: f32) -> f32 {
    let e = |v: f32| (v.to_bits() >> 23 & 0xFF) as i32;
    let cut = |v: f32, d: i32| f32::from_bits(v.to_bits() & if d >= 25 { 0x8000_0000 } else { u32::MAX << (d - 1) });
    let (a, b) = match e(a) - e(b) {
        d if d > 0 => (a, cut(b, d)),
        d if d < 0 => (cut(a, -d), b),
        _ => (a, b),
    };
    vadd(a, b)
}

pub fn sub(a: f32, b: f32) -> f32 {
    add(a, -b)
}

/// sqrt.s (of the magnitude: it takes no sign).
pub fn sqrt(x: f32) -> f32 {
    x.abs().sqrt()
}

/// rsqrt.s: a / sqrt(b), the root and the quotient each rounded.
pub fn rsqrt(a: f32, b: f32) -> f32 {
    a / sqrt(b)
}

/// x·x' + y·y' + z·z' as mula.s / madda.s / madd.s add them.
pub fn dot(a: Vec3, b: Vec3) -> f32 {
    add(add(mul(a.x, b.x), mul(a.y, b.y)), mul(a.z, b.z))
}

/// VU0's vmul / vadd / vsub, lane by lane; `vmuls` by a broadcast lane.
pub fn vmul(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(mul(a.x, b.x), mul(a.y, b.y), mul(a.z, b.z))
}
pub fn vmuls(a: Vec3, k: f32) -> Vec3 {
    vmul(a, Vec3::splat(k))
}
pub fn vadd3(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(vadd(a.x, b.x), vadd(a.y, b.y), vadd(a.z, b.z))
}
pub fn vsub3(a: Vec3, b: Vec3) -> Vec3 {
    vadd3(a, -b)
}

/// VU0's square root (vsqrt, rounded toward zero).
pub fn vsqrt(x: f32) -> f32 {
    let y = x.abs().sqrt();
    if f64::from(y) * f64::from(y) > f64::from(x.abs()) {
        f32::from_bits(y.to_bits() - 1)
    } else {
        y
    }
}

/// A vector through a matrix (the game's rows are glam's columns) as vmulax / vmadday / vmaddaz / vmaddw do.
pub fn xform4(m: &Mat4, v: Vec4) -> Vec4 {
    let (c, v) = (m.to_cols_array_2d(), v.to_array());
    Vec4::from_array(std::array::from_fn(|i| vadd(vadd(vadd(mul(c[0][i], v[0]), mul(c[1][i], v[1])), mul(c[2][i], v[2])), mul(c[3][i], v[3]))))
}

/// A point (w 1).
pub fn xform(m: &Mat4, v: Vec3) -> Vec3 {
    xform4(m, v.extend(1.0)).truncate()
}

/// 0x1D4FE8: sin and cos of `a` (radians) as VU0 makes them: cos the odd polynomial of 0x2B7030 at pi / 2 - |a|-ish
/// (a + pi / 2 below 0), sin the root of 1 - cos² signed by a.
pub fn sincos(a: f32) -> (f32, f32) {
    let c = f32::from_bits(0x3FC9_0FDB);
    let k = [0x362E_9C14, 0xB94F_B21F, 0x3C08_873E, 0xBE2A_AAA4].map(f32::from_bits);
    let x = if a < 0.0 { add(a, c) } else { sub(c, a) };
    let q = mul(x, x);
    let mut t = k.map(|k| mul(mul(k, x), q));
    let mut y = vadd(x, t[3]);
    t = [mul(t[0], q), mul(t[1], q), mul(t[2], q), t[3]];
    y = vadd(y, t[2]);
    (t[0], t[1]) = (mul(t[0], q), mul(t[1], q));
    y = vadd(y, t[1]);
    y = vadd(y, mul(t[0], q));
    let s = vsqrt(vadd(1.0, -mul(y, y)));
    (if a < 0.0 { -s } else { s }, y)
}

/// newlib's atanf (0x298320) on the FPU: the argument reduced by its range to one of four points, the odd series'
/// halves summed, as the EE rounds them.
fn atan(x: f32) -> f32 {
    const HI: [u32; 4] = [0x3EED_6338, 0x3F49_0FDA, 0x3F7B_985E, 0x3FC9_0FDA];
    const LO: [u32; 4] = [0x31AC_3769, 0x3322_2168, 0x3314_0FB4, 0x33A2_2168];
    const T: [u32; 11] = [0x3EAA_AAAB, 0xBE4C_CCCD, 0x3E12_4925, 0xBDE3_8E38, 0x3DBA_2E6E, 0xBD9D_8795, 0x3D88_6B35, 0xBD6E_F16B, 0x3D4B_DA59, 0xBD15_A221, 0x3C85_69D7];
    let t = T.map(f32::from_bits);
    let ix = x.to_bits() & 0x7FFF_FFFF;
    if ix >= 0x5080_0000 {
        if ix > 0x7F80_0000 {
            return x;
        }
        let a = add(f32::from_bits(HI[3]), f32::from_bits(LO[3]));
        return if x.is_sign_negative() { -a } else { a };
    }
    let (id, z) = if ix < 0x3EE0_0000 {
        if ix < 0x3100_0000 {
            return x;
        }
        (None, x)
    } else {
        let x = x.abs();
        if ix < 0x3F98_0000 {
            if ix < 0x3F30_0000 {
                (Some(0), sub(add(x, x), 1.0) / add(x, 2.0))
            } else {
                (Some(1), sub(x, 1.0) / add(x, 1.0))
            }
        } else if ix < 0x401C_0000 {
            (Some(2), sub(x, 1.5) / add(mul(x, 1.5), 1.0))
        } else {
            (Some(3), -1.0 / x)
        }
    };
    let zz = mul(z, z);
    let w = mul(zz, zz);
    let s1 = mul(zz, add(t[0], mul(w, add(t[2], mul(w, add(t[4], mul(w, add(t[6], mul(w, add(t[8], mul(w, t[10])))))))))));
    let s2 = mul(w, add(t[1], mul(w, add(t[3], mul(w, add(t[5], mul(w, add(t[7], mul(w, t[9])))))))));
    let Some(id) = id else { return sub(z, mul(z, add(s1, s2))) };
    let a = sub(f32::from_bits(HI[id]), sub(sub(mul(z, add(s1, s2)), f32::from_bits(LO[id])), z));
    if x.is_sign_negative() {
        -a
    } else {
        a
    }
}

/// newlib's atan2f (0x298AE8 -> 0x299638) on the FPU: the angle of (x, y), y / x's arctangent put in its quadrant.
pub fn atan2(y: f32, x: f32) -> f32 {
    const PI: f32 = f32::from_bits(0x4049_0FDA);
    const PI_LO: f32 = f32::from_bits(0x3422_2168);
    let (ix, iy) = (x.to_bits() & 0x7FFF_FFFF, y.to_bits() & 0x7FFF_FFFF);
    if ix > 0x7F80_0000 || iy > 0x7F80_0000 {
        return add(x, y);
    }
    if x.to_bits() == 0x3F80_0000 {
        return atan(y);
    }
    let m = (y.to_bits() >> 31) | (x.to_bits() >> 30 & 2);
    if iy == 0 {
        return match m {
            0 | 1 => y,
            2 => PI,
            _ => -PI,
        };
    }
    let half = f32::from_bits(0x3FC9_0FDB);
    if ix == 0 {
        return if y < 0.0 { -half } else { half };
    }
    // (an infinite x: the axes' angles, as newlib's table)
    if ix == 0x7F80_0000 {
        let q = f32::from_bits(0x3F49_0FDB);
        return match (iy == ix, m) {
            (true, 0) => q,
            (true, 1) => -q,
            (true, 2) => f32::from_bits(0x4016_CBE4),
            (true, _) => f32::from_bits(0xC016_CBE4),
            (false, 0) => 0.0,
            (false, 1) => -0.0,
            (false, 2) => PI,
            (false, _) => -PI,
        };
    }
    if iy == 0x7F80_0000 {
        return if y < 0.0 { -half } else { half };
    }
    let k = (iy as i32 - ix as i32) >> 23;
    let z = if k > 60 {
        f32::from_bits(0x3FC9_0FDC)
    } else if x.is_sign_negative() && k < -60 {
        0.0
    } else {
        atan((y / x).abs())
    };
    match m {
        0 => z,
        1 => -z,
        2 => sub(PI, sub(z, PI_LO)),
        _ => sub(sub(z, PI_LO), PI),
    }
}

/// 0x18D9E0: the turn of euler angles (x, y, z) as VU0 builds it (0x18D968's sin / cos): rows (cy, 0, -sy), (sy sx,
/// cx, cy sx), (sy cx, -sx, cy cx), each then turned by z (x' = cz x - sz y, y' = sz x + cz y); row 3 (0, 0, 0, 1).
pub fn euler(x: f32, y: f32, z: f32) -> Mat4 {
    let ((sx, cx), (sy, cy), (sz, cz)) = (sincos(x), sincos(y), sincos(z));
    let rows = [Vec4::new(cy, 0.0, -sy, 0.0), Vec4::new(mul(sy, sx), cx, mul(cy, sx), 0.0), Vec4::new(mul(sy, cx), -sx, mul(cy, cx), 0.0)]
        .map(|r| Vec4::new(vadd(mul(cz, r.x), mul(-sz, r.y)), vadd(mul(sz, r.x), mul(cz, r.y)), r.z, 0.0));
    Mat4::from_cols(rows[0], rows[1], rows[2], Vec4::W)
}

/// `a`'s rows through `b` (VU0's 4 x 4 product: the game's A x B).
pub fn mmul(a: &Mat4, b: &Mat4) -> Mat4 {
    Mat4::from_cols(xform4(b, a.x_axis), xform4(b, a.y_axis), xform4(b, a.z_axis), xform4(b, a.w_axis))
}

/// Row 3 plus row 0 times `k` (vaddax / vmaddx: the point `k` along a matrix's x axis).
pub fn along(m: &Mat4, k: f32) -> Vec4 {
    Vec4::from_array(std::array::from_fn(|i| vadd(m.w_axis[i], mul(m.x_axis[i], k))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_cut_the_smaller_and_round_toward_zero() {
        // (1 + 2^-24 + 2^-25: IEEE rounds up to 1 + 2^-23; cut to one bit past 1's last and chopped: 1)
        let small = f32::from_bits(0x3380_0000 | 0x0040_0000);
        assert_eq!(add(1.0, small), 1.0);
        assert_eq!(mul(1.0 + f32::EPSILON, 1.0 - f32::EPSILON / 2.0), 1.0);
        assert_eq!(vadd(-1.0, -f32::EPSILON / 4.0), -1.0);
        assert_eq!(add(1.0, 2f32.powi(-30)), 1.0);
    }

    #[test]
    fn atan2_finds_each_quadrant() {
        for (y, x) in [(1.0f32, 2.0f32), (-0.3, 0.7), (0.5, -4.0), (-2.0, -0.1), (3.0, 1e-9), (1e-9, 3.0), (0.2, 1.0), (7.0, 0.0)] {
            assert!((atan2(y, x) - y.atan2(x)).abs() < 2e-6, "{y} {x}: {} {}", atan2(y, x), y.atan2(x));
        }
    }
}
