//! Tekken 4's procedural helper bones (ELF 0x251E30: collar, shoulder, twist, elbow, hip and knee helpers, file bones
//! 28-53), set from the motion's bones after each pose: t4conv's gallery's `ps2rig.js` (checked there against the
//! game's bind poses of all 330 models within 0.01 degrees), line for line. Matrices are the game's rows: row i < 3
//! local axis i in the parent's frame, row 3 the local origin (a glam matrix's columns). `l[g]` is game bone g's local
//! matrix, game bone g = file bone g - 1.

type V = [f32; 4];
type M = [V; 4];

const D: f32 = std::f32::consts::PI / 180.0;

fn unit(v: V) -> V {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / n, v[1] / n, v[2] / n, 0.0]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0], 0.0]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V, b: V) -> V {
    [0, 1, 2, 3].map(|i| a[i] - b[i])
}
fn add(a: V, b: V) -> V {
    [0, 1, 2, 3].map(|i| a[i] + b[i])
}
fn scale(a: V, k: f32) -> V {
    a.map(|x| x * k)
}
fn eye() -> M {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}
fn clamp1(x: f32) -> f32 {
    x.clamp(-1.0, 1.0)
}
/// v @ M
fn apply(m: &M, v: V) -> V {
    [0, 1, 2, 3].map(|j| v[0] * m[0][j] + v[1] * m[1][j] + v[2] * m[2][j] + v[3] * m[3][j])
}
/// MulMatrix(A, B) = B @ A
fn mul(a: &M, b: &M) -> M {
    b.map(|r| [0, 1, 2, 3].map(|j| r[0] * a[0][j] + r[1] * a[1][j] + r[2] * a[2][j] + r[3] * a[3][j]))
}
fn aim(m: &mut M, target: V, up: V) {
    let x = unit(sub(target, m[3]));
    let z = unit(sub(up, scale(x, dot(up, x))));
    (m[0], m[2], m[1]) = (x, z, cross(z, x));
}
fn frame(m: &mut M, x: V, up: V) {
    m[0] = [x[0], x[1], x[2], x[3]];
    let z = unit(sub(up, scale(x, dot(up, x))));
    m[2] = z;
    m[1] = cross(z, m[0]);
}
fn qmul(p: V, q: V) -> V {
    let v = cross(p, q);
    [v[0] + p[3] * q[0] + q[3] * p[0], v[1] + p[3] * q[1] + q[3] * p[1], v[2] + p[3] * q[2] + q[3] * p[2], p[3] * q[3] - dot(p, q)]
}
fn axang(a: V, t: f32) -> V {
    let s = (t / 2.0).sin();
    [a[0] * s, a[1] * s, a[2] * s, (t / 2.0).cos()]
}
fn setq(m: &mut M, [x, y, z, w]: V) {
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    for i in 0..3 {
        m[i] = [r[i][0], r[i][1], r[i][2], 0.0];
    }
    m[3][3] = 1.0;
}
fn m2q(m: &M) -> V {
    let tr = m[0][0] + m[1][1] + m[2][2];
    let w = (1.0 + tr).max(0.0).sqrt() / 2.0;
    if w > 1e-4 {
        return [(m[2][1] - m[1][2]) / (4.0 * w), (m[0][2] - m[2][0]) / (4.0 * w), (m[1][0] - m[0][1]) / (4.0 * w), w];
    }
    let x = (1.0 + m[0][0] - m[1][1] - m[2][2]).max(0.0).sqrt() / 2.0;
    let y = (1.0 - m[0][0] + m[1][1] - m[2][2]).max(0.0).sqrt() / 2.0;
    let z = (1.0 - m[0][0] - m[1][1] + m[2][2]).max(0.0).sqrt() / 2.0;
    if x >= y && x >= z {
        [x, (m[0][1] + m[1][0]) / (4.0 * x), (m[0][2] + m[2][0]) / (4.0 * x), (m[2][1] - m[1][2]) / (4.0 * x)]
    } else if y >= z {
        [(m[0][1] + m[1][0]) / (4.0 * y), y, (m[1][2] + m[2][1]) / (4.0 * y), (m[0][2] - m[2][0]) / (4.0 * y)]
    } else {
        [(m[0][2] + m[2][0]) / (4.0 * z), (m[1][2] + m[2][1]) / (4.0 * z), z, (m[1][0] - m[0][1]) / (4.0 * z)]
    }
}
fn slerp(a: V, b: V, t: f32) -> V {
    let c = clamp1(dot(a, b) + a[3] * b[3]);
    let (th, k0, k1) = if c > 0.0 {
        let th = c.acos();
        (th, ((1.0 - t) * th).sin(), (t * th).sin())
    } else {
        let th = (-c).acos();
        (th, ((1.0 - t) * th).sin(), -(t * th).sin())
    };
    if th.abs() < 1e-5 {
        return a;
    }
    [0, 1, 2, 3].map(|i| (a[i] * k0 + b[i] * k1) / th.sin())
}
fn seteuler(m: &mut M, r: [f32; 3]) {
    let (sx, cx, sy, cy, sz, cz) = (r[0].sin(), r[0].cos(), r[1].sin(), r[1].cos(), r[2].sin(), r[2].cos());
    let rr = [[cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx], [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx], [-sy, cy * sx, cy * cx]];
    for i in 0..3 {
        m[i] = [rr[0][i], rr[1][i], rr[2][i], 0.0];
    }
    m[3] = [0.0, 0.0, 0.0, 1.0];
}
fn rotz(m: &mut M, a: f32) {
    m[0] = [a.cos(), a.sin(), 0.0, 0.0];
    m[1] = [-a.sin(), a.cos(), 0.0, 0.0];
    m[2] = [0.0, 0.0, 1.0, 0.0];
}
fn inverse(m: &M) -> M {
    let mut o = eye();
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = m[j][i];
        }
    }
    for j in 0..3 {
        o[3][j] = -(m[3][0] * o[0][j] + m[3][1] * o[1][j] + m[3][2] * o[2][j]);
    }
    o
}
fn clamp_dir(v: V, lim: f32, upper: bool, negz: bool) -> V {
    let mut v = v;
    let z = if negz { -v[2] } else { v[2] };
    let a = v[1].atan2(z);
    if if upper { a > lim } else { a < lim } {
        let r = v[1].hypot(v[2]);
        v[1] = lim.sin() * r;
        let c = lim.cos() * r;
        v[2] = if negz { -c } else { c };
    }
    v
}
const CX: V = [1.0, 0.0, 0.0, 1.0];
const CY: V = [0.0, 1.0, 0.0, 1.0];
const CNX: V = [-1.0, 0.0, 0.0, 1.0];

fn upper_twist(l: &[M], gu: usize, ez: f32, sign: f32) -> V {
    let mut fp = eye();
    seteuler(&mut fp, [-90.0 * D, 0.0, ez * D]);
    let s5 = m2q(&fp);
    let d = dot(fp[0], l[gu][0]);
    let ax = unit(cross(l[gu][0], fp[0]));
    let mut s3 = qmul(s5, axang(ax, clamp1(d).acos()));
    if d < 0.0 {
        let s6 = qmul(s5, axang(ax, -clamp1(-d).acos()));
        let s6 = qmul([0.0, 0.0, 1.0, 0.0], s6);
        let t = (1.88491 * (1.0 + sign * dot(l[gu][0], fp[2]))).min(1.0);
        s3 = slerp(s6, s3, t);
    }
    s3
}
fn hand_twist(l: &[M], gh: usize, gf: usize) -> M {
    let mut fp = eye();
    seteuler(&mut fp, [90.0 * D, 0.0, 0.0]);
    let mut s5 = m2q(&fp);
    let d = dot(fp[0], l[gh][0]);
    let ax = unit(cross(l[gh][0], fp[0]));
    s5 = qmul(s5, axang(ax, clamp1(d).acos()));
    let mut fp = eye();
    setq(&mut fp, s5);
    let mut fp = mul(&inverse(&fp), &l[gh]);
    fp[3] = [0.0, 0.0, 0.0, fp[3][3]];
    mul(&l[gf], &fp)
}
fn leg(l: &mut [M], gt: usize, gs: usize, ga: usize, gb: usize, gc: usize, gd: usize) {
    let s3 = [1.0, 0.0, 0.0, 0.0];
    let v = unit(cross(l[gt][0], s3));
    let a = clamp1(dot(s3, l[gt][0])).acos();
    setq(&mut l[ga], axang(v, a));
    setq(&mut l[gc], axang(v, 0.5 * a));
    let (x, up) = (l[gt][0], add(l[gt][2], l[ga][2]));
    frame(&mut l[gb], x, up);
    let s = l[gs][0];
    rotz(&mut l[gd], -0.5 * s[1].atan2(s[0]));
}
fn arm_point(l: &[M], gc: usize, gu: usize, gf: usize, lim: f32, upper: bool, negz: bool) -> (M, V) {
    let v = clamp_dir(l[gc][0], lim, upper, negz);
    let mut s4 = eye();
    frame(&mut s4, v, l[gc][2]);
    s4[3] = l[gc][3];
    let fp = mul(&s4, &l[gu]);
    let q = add(fp[3], scale(fp[0], l[gf][3][0] * 0.8 / 3.0));
    (fp, q)
}

/// Solves the helpers in place: `l` indexed by game bone (55 at least).
fn solve(l: &mut [M]) {
    let t = apply(&l[5], l[6][3]);
    aim(&mut l[35], t, CY);
    let (fp, q) = arm_point(l, 5, 6, 7, 20.0 * D, true, true);
    aim(&mut l[30], fp[3], CX);
    aim(&mut l[31], q, CNX);
    let (_, q) = arm_point(l, 5, 6, 7, -20.0 * D, false, true);
    aim(&mut l[29], q, CY);
    let q = upper_twist(l, 6, 70.0, -1.0);
    setq(&mut l[36], q);
    let (x, up) = (l[6][0], add(l[6][2], l[36][2]));
    frame(&mut l[37], x, up);
    let s = l[7][0];
    rotz(&mut l[40], -0.5 * s[1].atan2(s[0]));
    l[39] = hand_twist(l, 8, 7);
    let (x, up) = (l[7][0], add(l[39][2], l[7][2]));
    frame(&mut l[38], x, up);
    let t = apply(&l[9], l[10][3]);
    aim(&mut l[41], t, CY);
    let (fp, q) = arm_point(l, 9, 10, 11, 20.0 * D, true, false);
    aim(&mut l[33], fp[3], CNX);
    aim(&mut l[34], q, CX);
    let (_, q) = arm_point(l, 9, 10, 11, -20.0 * D, false, false);
    aim(&mut l[32], q, CY);
    let q = upper_twist(l, 10, -70.0, 1.0);
    setq(&mut l[42], q);
    let (x, up) = (l[10][0], add(l[10][2], l[42][2]));
    frame(&mut l[43], x, up);
    let s = l[11][0];
    rotz(&mut l[46], -0.5 * s[1].atan2(s[0]));
    l[45] = hand_twist(l, 12, 11);
    let (x, up) = (l[11][0], add(l[45][2], l[11][2]));
    frame(&mut l[44], x, up);
    leg(l, 14, 15, 47, 48, 49, 50);
    leg(l, 18, 19, 51, 52, 53, 54);
}

/// `world` (node world matrices, `bones[f]` file bone f's node, `parents` each node's parent) with file bones 28-53
/// set by the solver from file bones 0-53's local matrices, and every node from file bone 28 on placed again under
/// its parent. Nothing when the skeleton has fewer than 54 bones.
pub fn apply_helpers(world: &mut [glam::Mat4], bones: &[usize], parents: &[Option<usize>]) {
    use glam::{Mat4, Vec4};
    let (Some(b), true) = (bones.get(..54), world.len() == parents.len()) else { return };
    let local = |n: usize, world: &[Mat4]| -> Option<Mat4> {
        let w = *world.get(n)?;
        Some(parents.get(n).copied().flatten().and_then(|p| world.get(p)).map_or(w, |p| p.inverse() * w))
    };
    let mut l: Vec<M> = vec![eye(); 55];
    for (f, &n) in b.iter().enumerate() {
        let Some(m) = local(n, world) else { return };
        l[f + 1] = [m.x_axis.to_array(), m.y_axis.to_array(), m.z_axis.to_array(), m.w_axis.to_array()];
    }
    // (every node under a helper keeps its local matrix)
    let below: Vec<Option<Mat4>> = (0..world.len()).map(|n| local(n, world)).collect();
    solve(&mut l);
    let mut locals = below;
    for f in 28..54 {
        let m = l[f + 1];
        locals[b[f]] = Some(Mat4::from_cols(Vec4::from(m[0]), Vec4::from(m[1]), Vec4::from(m[2]), Vec4::from(m[3])));
    }
    // (parents first: three passes reach a chain of three below a helper whatever the order)
    for _ in 0..3 {
        for &n in bones.iter().skip(28) {
            if let (Some(p), Some(m)) = (parents[n], locals[n]) {
                world[n] = world[p] * m;
            }
        }
    }
}
