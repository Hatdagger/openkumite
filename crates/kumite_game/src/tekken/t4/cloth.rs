//! Tekken 4's cloth (a costume's CLT: Lei's jacket, Steve's shirt, skirts and coat tails) as the PS2 steps it after
//! each pose (0x193800 -> 0x18FD30): particles, the pinned ones carried by one bone, the free ones pushed out of the
//! model's collision bodies, pulled toward their anchors, held by springs, falling, kept above the floor, then the
//! springs' corrections; each vertex of the cloth's mesh is its particle (0x1939C0 writes its place and normal into
//! it). Matrices and places are the game's world (mm, y up). Drawing only: nothing here feeds the rules.

use glam::{Mat4, Vec3, Vec4Swizzles};
use serde::Deserialize;

/// A costume's cloth (the pack's `physics.cloth`, ok_tekken4_converter `cloth`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ClothData {
    /// The file bone carrying it.
    pub bone: usize,
    /// The pinned particles' rest places and normals, the free ones' places (the bone's space).
    pub pins: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub free: Vec<[f32; 3]>,
    /// Each free particle's anchor (a particle) and reach.
    pub anchors: Vec<(usize, f32)>,
    /// Springs: two particles, the rest length.
    pub springs: Vec<(usize, usize, f32)>,
    /// Collision groups: the body (its type and id in the CHO section), the particles it pushes.
    pub groups: Vec<(u32, u32, Vec<usize>)>,
    /// The normals' strips: the first triangle's winding flag, the particles.
    pub strips: Vec<(bool, Vec<usize>)>,
    /// 0x245B90's: gravity, +4 the force's share, +8 stiffness, +0xC the normals' damping, +0x10 the speed kept,
    /// +0x14 the anchors' pull, +0x18 friction, +0x1C bounce, +0x38 the wind's share.
    pub params: [f32; 9],
}

/// A particle (0x60 bytes): +0 place, +0x10 normal, +0x20 speed (the springs' correction in the second pass), +0x30
/// the last place, +0x40 the next (the springs' force in the first pass), +0x5C held (pushed by a body this frame).
#[derive(Clone, Copy, Debug, Default)]
struct Particle {
    pos: Vec3,
    n: Vec3,
    vel: Vec3,
    last: Vec3,
    next: Vec3,
    held: bool,
}

/// A collision body this frame: its type, unit to world, world to unit now and the frame before, radii.
pub(crate) struct Body {
    pub kind: u32,
    pub u2w: Mat4,
    pub w2u: Mat4,
    pub w2u_last: Mat4,
    pub r: Vec3,
}

/// A side's cloth: its data, its particles, each free one's share of the springs' correction (+0x58, 0x245918), each
/// group's body (a shape's index), and whether it starts from rest (+0: 0x18FD20).
#[derive(Clone, Default)]
pub struct Cloth {
    data: ClothData,
    p: Vec<Particle>,
    gain: Vec<f32>,
    bodies: Vec<Option<usize>>,
    reset: bool,
}

/// VU0's clip flags of `v` against the unit cube (vclipw.xyz: +x, -x, +y, -y, +z, -z).
fn clip(v: Vec3) -> u32 {
    let mut f = 0;
    for (i, c) in v.to_array().into_iter().enumerate() {
        f |= u32::from(c > 1.0) << (2 * i) | u32::from(c < -1.0) << (2 * i + 1);
    }
    f
}

use crate::tekken::t4::ee::{dot, mul, rsqrt, sqrt, sub, vadd3, vmul, vmuls, vsub3, xform};

/// The part of `el` along `n` taken back (`back`, its into-the-body share `into`) and the motion left (`rest`) for a
/// body of normal `n` (`n` zero: all of it taken back, none left).
fn split(n: Vec3, el: Vec3) -> (Vec3, Vec3, f32) {
    let nn = dot(n, n);
    if nn == 0.0 {
        return (el, Vec3::ZERO, 0.0);
    }
    let into = dot(el, n);
    let back = vmuls(n, into / -nn);
    (back, vadd3(back, el), into)
}

/// The motion `back` bounced by `bounce` with `rest` slowed by friction `fric`: rest x (1 - sqrt(fric |back|² / |rest|²))
/// while that is above 0.
fn slide(mv: Vec3, back2: f32, rest: Vec3, fric: f32) -> Vec3 {
    let (b, r) = (mul(back2, fric), dot(rest, rest));
    if b < r {
        vadd3(mv, vmuls(rest, sub(1.0, sqrt(b / r))))
    } else {
        mv
    }
}

/// Point `a` (unit space now), where it was `b` (unit space), against a body of type `kind` (0 an ellipsoid, 3 its
/// y >= 0 half, 1 a capped cylinder, 2 a box), its radii `r`, bounce `bounce` and friction `fric` (0x18FE3C.. /
/// 0x191BFC..): where it is put (unit space) and whether it is held.
pub(crate) fn collide(kind: u32, a: Vec3, b: Vec3, r: Vec3, bounce: f32, fric: f32) -> (Option<Vec3>, bool) {
    let (ca, cb) = (clip(a), clip(b));
    if ca & cb != 0 {
        return (None, false);
    }
    let rinv = r.recip();
    let e = vsub3(a, b);
    match kind {
        0 | 3 => {
            let half = kind == 3;
            if half && a.y < 0.0 && b.y < 0.0 {
                return (None, false);
            }
            let bb = dot(b, b);
            if bb < 1.0 && (!half || 0.0 <= b.y) {
                // inside: the motion's part into the surface where it is taken back, the rest slid, then out to it
                let (back, rest, into) = split(vmul(b, rinv), vmul(e, r));
                let (mv, mut held) = if into < 0.0 { (vmuls(back, -bounce), true) } else { (vmuls(back, bounce), false) };
                let mut u = vadd3(vmul(slide(mv, dot(back, back), rest, fric), rinv), b);
                let uu = dot(u, u);
                if uu == 0.0 {
                    return (None, false);
                }
                if uu < 1.0 {
                    u = vmuls(u, rsqrt(1.0, uu));
                    held = true;
                }
                return (Some(u), held);
            }
            // outside: where its path meets the surface
            let eb = dot(b, e);
            if 0.0 <= eb {
                return (None, false);
            }
            let ee = dot(e, e);
            let disc = sub(mul(eb, eb), mul(ee, sub(bb, 1.0)));
            if disc <= 0.0 {
                return (None, false);
            }
            let left = sub(1.0, sub(-eb, sqrt(disc)) / ee);
            if left <= 0.0 {
                return (None, false);
            }
            let p = vsub3(a, vmuls(e, left));
            if half && p.y < 0.0 {
                // (0x191484: the branch takes a stack address for the flag: held, not moved)
                return (None, true);
            }
            let (back, rest, _) = split(vmul(p, rinv), vmul(e, r));
            (Some(vadd3(p, vmuls(vmul(slide(vmuls(back, -bounce), dot(back, back), rest, fric), rinv), left))), true)
        }
        1 => {
            let el = e * r;
            // the side wall from outside (0x19080C): `s` where the path starts (its x / z), `left` its share left
            let side = |s: Vec3, sxz: f32, left: f32| -> (Option<Vec3>, bool) {
                let f3 = s.x * e.x + s.z * e.z;
                if 0.0 <= f3 {
                    return (None, false);
                }
                let ee = e.x * e.x + e.z * e.z;
                let disc = f3 * f3 - ee * (sxz - 1.0);
                if disc <= 0.0 {
                    return (None, false);
                }
                let left = left - (-f3 - sqrt(disc)) / ee;
                if left <= 0.0 {
                    return (None, false);
                }
                let q = a - e * left;
                let n = Vec3::new(q.x * rinv.x, 0.0, q.z * rinv.z);
                let into = el.x * n.x + el.z * n.z;
                let back = n * (into / -(n.x * n.x + n.z * n.z));
                let rest = back + el;
                (Some(q + slide(back * -bounce, back.x * back.x + back.z * back.z, rest, fric) * rinv * left), true)
            };
            if cb & 0xC != 0 {
                // past a cap: where the path crosses its plane
                let t = (if cb & 4 != 0 { a.y - 1.0 } else { a.y + 1.0 }) / e.y;
                let q = a - e * t;
                let qxz = q.x * q.x + q.z * q.z;
                if qxz > 1.0 {
                    return side(q, qxz, t);
                }
                let (y2, xz) = (el.y * el.y * fric, el.x * el.x + el.z * el.z);
                let k = if y2 < xz { 1.0 - sqrt(y2 / xz) } else { 0.0 };
                let mv = Vec3::new(el.x * k, el.y * bounce, el.z * k);
                return (Some(q + mv * rinv * t), true);
            }
            let bxz = b.x * b.x + b.z * b.z;
            if 1.0 <= bxz {
                return side(b, bxz, 1.0);
            }
            if bxz < b.y * b.y {
                // inside, nearer a cap: out through it
                let (y2, xz) = (el.y * el.y * fric, el.x * el.x + el.z * el.z);
                let (vy, held) = if 0.0 < b.y * el.y { (el.y * -bounce, false) } else { (el.y * bounce, true) };
                let k = if y2 < xz { 1.0 - sqrt(y2 / xz) } else { 0.0 };
                let mut u = Vec3::new(el.x * k, vy, el.z * k) * rinv + b;
                u.y = if b.y < 0.0 { u.y.min(-1.0) } else { u.y.max(1.0) };
                return (Some(u), held);
            }
            // inside, nearer the wall: out through it
            let n = Vec3::new(b.x * rinv.x, 0.0, b.z * rinv.z);
            let nn = n.x * n.x + n.z * n.z;
            let (back, into) = if nn == 0.0 {
                (Vec3::new(el.x, 0.0, el.z), 0.0)
            } else {
                let into = el.x * n.x + el.z * n.z;
                (n * (into / -nn), into)
            };
            let rest = if nn == 0.0 { el - back } else { back + el };
            let (mv, mut held) = if into < 0.0 { (back * -bounce, true) } else { (back * bounce, false) };
            let mut u = slide(mv, back.x * back.x + back.z * back.z, rest, fric) * rinv + b;
            let uxz = u.x * u.x + u.z * u.z;
            if uxz == 0.0 {
                return (None, false);
            }
            if uxz < 1.0 {
                let k = 1.0 / uxz.sqrt();
                (u.x, u.z) = (u.x * k, u.z * k);
                held = true;
            }
            (Some(u), held)
        }
        2 => {
            let el = e * r;
            // a face along axis i, the others j and k: el's i part as given, j and k slid
            let face = |i: usize, vi: f32| -> Vec3 {
                let (j, k) = if i == 0 {
                    (1, 2)
                } else if i == 1 {
                    (0, 2)
                } else {
                    (0, 1)
                };
                let (ni, t) = (el[i] * el[i] * fric, el[j] * el[j] + el[k] * el[k]);
                let s = if ni < t { 1.0 - sqrt(ni / t) } else { 0.0 };
                let mut mv = Vec3::ZERO;
                (mv[i], mv[j], mv[k]) = (vi, el[j] * s, el[k] * s);
                mv
            };
            if cb == 0 {
                // inside: out through the nearest face
                let ab = b.abs();
                let i = if ab.y <= ab.x && ab.z <= ab.x {
                    0
                } else if ab.z <= ab.y {
                    1
                } else {
                    2
                };
                let (vi, held) = if 0.0 < b[i] * el[i] { (el[i] * -bounce, false) } else { (el[i] * bounce, true) };
                let mut u = face(i, vi) * rinv + b;
                u[i] = if b[i] < 0.0 { u[i].min(-1.0) } else { u[i].max(1.0) };
                return (Some(u), held);
            }
            // outside: the faces it is past, x, y then z, where its path crosses one
            for (i, bits, others) in [(0, 3, 0x3C), (1, 0xC, 0x33), (2, 0x30, 0xF)] {
                if cb & bits == 0 {
                    continue;
                }
                let t = (if cb & bits & 0x15 != 0 { a[i] - 1.0 } else { a[i] + 1.0 }) / e[i];
                let q = a - e * t;
                if clip(q) & others != 0 {
                    continue;
                }
                return (Some(q + face(i, el[i] * bounce) * rinv * t), true);
            }
            (None, false)
        }
        _ => (None, false),
    }
}

impl Cloth {
    /// The cloth `d` describes over the model's collision shapes `shapes` (type, id), from rest at its first step; None
    /// when its lists name a particle it lacks.
    pub fn new(d: &ClothData, shapes: &[(u32, u32)]) -> Option<Self> {
        let n = d.pins.len() + d.free.len();
        let ok = d.normals.len() == d.pins.len()
            && d.anchors.len() == d.free.len()
            && d.anchors.iter().all(|a| a.0 < n)
            && d.springs.iter().all(|s| s.0 < n && s.1 < n)
            && d.groups.iter().flat_map(|g| &g.2).all(|&i| i < n)
            && d.strips.iter().all(|s| s.1.len() >= 2 && s.1.iter().all(|&i| i < n));
        if !ok {
            return None;
        }
        // (0x245918: each particle's share 0.5 / the stiffness of its springs; none: none)
        let mut sum = vec![0.0f32; n];
        for s in &d.springs {
            sum[s.0] += d.params[2];
            sum[s.1] += d.params[2];
        }
        let gain = sum.iter().map(|&s| if s == 0.0 { 0.0 } else { 0.5 / s }).collect();
        // (0x245880: a group whose body the model lacks is skipped)
        let bodies = d.groups.iter().map(|g| shapes.iter().position(|&s| s == (g.0, g.1))).collect();
        Some(Cloth { data: d.clone(), p: vec![Particle::default(); n], gain, bodies, reset: true })
    }

    /// From rest again next step (0x18FD20 at a round's start).
    pub fn reset(&mut self) {
        self.reset = true;
    }

    /// The bone carrying it (a file bone).
    pub fn bone(&self) -> usize {
        self.data.bone
    }

    /// Each particle's place and normal (world mm).
    pub fn particle(&self, i: usize) -> Option<(Vec3, Vec3)> {
        self.p.get(i).map(|p| (p.pos, p.n))
    }

    /// A step (0x18FD30): the bone's world matrix `m`, the model's collision bodies this frame `bodies`, the floor's
    /// height `floor` (world mm), the wind `wind`.
    pub(crate) fn step(&mut self, m: Mat4, bodies: &[Body], floor: f32, wind: Vec3) {
        let d = std::mem::take(&mut self.data);
        let np = d.pins.len();
        let pr = d.params;
        // (1) the pins where the bone holds them, still; at a reset the free ones too, then only the normals
        for (i, p) in self.p.iter_mut().enumerate() {
            let rest = if i < np {
                d.pins[i]
            } else if self.reset {
                d.free[i - np]
            } else {
                continue;
            };
            p.pos = m.transform_point3(Vec3::from(rest));
            (p.vel, p.last, p.next) = (Vec3::ZERO, p.pos, p.pos);
        }
        if !self.reset {
            for p in &mut self.p[np..] {
                (p.last, p.held) = (p.pos, false);
            }
            // (2) each group's particles out of its body as the body moved since the last frame
            self.collide(&d.groups, bodies, false, 0.0, 100.0);
            // (3) the anchors: a free particle beyond its anchor's reach pulled back by +0x14 of the excess
            for i in np..self.p.len() {
                let (a, reach) = d.anchors[i - np];
                self.p[i].last = self.p[i].pos;
                let to = self.p[a].pos - self.p[i].pos;
                let len = sqrt(dot(to, to));
                if reach < len {
                    self.p[i].pos += to * ((len - reach) / len * pr[5]);
                }
            }
            // (4) the springs' force: the normals' damping, the stretch (and a squeeze past 1.2) shared, a held end's
            // partner taking it all
            let wind = wind * pr[8];
            for p in &mut self.p[np..] {
                p.next = Vec3::ZERO;
            }
            for &(a, b, rest) in &d.springs {
                let dd = self.p[b].pos - self.p[a].pos;
                let len2 = dot(dd, dd);
                if len2 <= 0.0 {
                    continue;
                }
                let damp = (dot(self.p[b].n, dd) + dot(self.p[a].n, dd)) * pr[3] / len2;
                let (na, nb) = (self.p[a].n, self.p[b].n);
                self.p[a].next += na * damp;
                self.p[b].next -= nb * damp;
                let k = rest / len2.sqrt();
                let k = if 1.0 < k {
                    let k = 1.2 - k;
                    if 0.0 <= k {
                        continue;
                    }
                    k
                } else {
                    1.0 - k
                };
                self.pull(a, b, dd * (k * (pr[2] * 0.5)), true);
            }
            // (5) each free particle: the wind along its normal, the speed kept, the force, gravity
            for p in &mut self.p[np..] {
                let nn = dot(p.n, p.n);
                let w = if nn == 0.0 { wind } else { p.n * (dot(wind, p.n) / nn) };
                p.vel = w + p.vel * pr[4];
                p.vel += p.next * (pr[1] + pr[1]);
                p.vel.y += pr[0];
                p.next = p.pos + p.vel;
            }
            // (6) the pins stay
            for p in &mut self.p[..np] {
                p.next = p.pos;
            }
            // (7) the floor (0x1919F4): a free particle going under it put back on it, its slide slowed by friction
            // +0x18 and its fall bounced by +0x1C
            for p in &mut self.p[np..] {
                let (a, b) = (p.last - Vec3::Y * floor, p.next - Vec3::Y * floor);
                if 0.0 <= b.y {
                    continue;
                }
                let e = b - a;
                let (y2, xz) = (e.y * e.y * pr[6], e.x * e.x + e.z * e.z);
                let k = if y2 < xz { 1.0 - sqrt(y2 / xz) } else { 0.0 };
                let mut mv = Vec3::new(e.x * k, e.y * pr[7], e.z * k);
                let at = if a.y <= 0.0 {
                    mv.y = mv.y.abs();
                    let mut at = a + mv;
                    if at.y < 0.0 {
                        at.y = 0.0;
                    }
                    at
                } else {
                    b + (mv - e) * (b.y / e.y)
                };
                p.next = at + Vec3::Y * floor;
            }
            for p in &mut self.p[np..] {
                p.held = false;
            }
            // (8) each group's particles' paths against its body
            self.collide(&d.groups, bodies, true, pr[7], pr[6]);
            // (9) the springs again on the next places: the corrections
            for p in &mut self.p[np..] {
                p.vel = Vec3::ZERO;
            }
            for &(a, b, rest) in &d.springs {
                let dd = self.p[b].next - self.p[a].next;
                let len2 = dot(dd, dd);
                if len2 <= 0.0 {
                    continue;
                }
                self.pull(a, b, dd * (pr[2] * (1.0 - rest / len2.sqrt()) * 0.5), false);
            }
            // (10) each free particle to its next place (a held one stops), corrected by its share
            for (p, &g) in self.p[np..].iter_mut().zip(&self.gain[np..]) {
                if p.held {
                    (p.vel, p.pos) = (Vec3::ZERO, p.next);
                } else {
                    let to = p.next + p.vel * g;
                    (p.vel, p.pos) = (to - p.pos, to);
                }
            }
        }
        self.reset = false;
        // (11) the normals: each strip's triangles' crosses added to their corners (0x1935F4, as VU0's registers carry
        // them), normalised; the pins' the bone's
        for p in &mut self.p {
            p.n = Vec3::ZERO;
        }
        let (mut v20, mut v21) = (Vec3::ZERO, Vec3::ZERO);
        for (flag, list) in &d.strips {
            let mut a1 = !*flag;
            let (p1, p2) = (list[0], list[1]);
            let (mut v30, mut v31) = if a1 { (self.p[p1].pos, self.p[p2].pos) } else { (self.p[p2].pos, self.p[p1].pos) };
            if a1 {
                v20 = v30 - v31;
            } else {
                v21 = v31 - v30;
            }
            let (mut n1, mut n2) = (self.p[p1].n, self.p[p2].n);
            for k in 2..list.len() {
                let v = list[k];
                if a1 {
                    v30 = self.p[v].pos;
                    v21 = v31 - v30;
                } else {
                    v31 = self.p[v].pos;
                    v20 = v30 - v31;
                }
                a1 = !a1;
                let c = v20.cross(v21);
                let n3 = self.p[v].n;
                self.p[list[k - 2]].n = n1 + c;
                (n1, n2) = (n2 + c, n3 + c);
            }
            let k = list.len();
            self.p[list[k - 2]].n = n1;
            self.p[list[k - 1]].n = n2;
        }
        for p in &mut self.p {
            let nn = dot(p.n, p.n);
            if nn != 0.0 {
                p.n *= 1.0 / nn.sqrt();
            }
        }
        for (p, n) in self.p.iter_mut().zip(&d.normals) {
            p.n = (m * Vec3::from(*n).extend(0.0)).xyz();
        }
        self.data = d;
    }

    /// A spring's `f` (from `a` toward `b`) into the force (`next`, the first pass) or the correction (`vel`): shared,
    /// or all of it on the end not held while the other is.
    fn pull(&mut self, a: usize, b: usize, f: Vec3, force: bool) {
        let (ha, hb) = (self.p[a].held, self.p[b].held);
        let (fa, fb) = match (ha, hb) {
            (false, true) => (f * 2.0, Vec3::ZERO),
            (true, false) => (Vec3::ZERO, f * 2.0),
            _ => (f, f),
        };
        if force {
            self.p[a].next += fa;
            self.p[b].next -= fb;
        } else {
            self.p[a].vel += fa;
            self.p[b].vel -= fb;
        }
    }

    /// Each group's particles against its body: their places as the body moved (`swept` false: 0x18FE3C) or their
    /// paths last -> next (0x191BFC), bounce `bounce`, friction `fric`.
    fn collide(&mut self, groups: &[(u32, u32, Vec<usize>)], bodies: &[Body], swept: bool, bounce: f32, fric: f32) {
        for (g, body) in groups.iter().zip(&self.bodies) {
            let Some(body) = body.and_then(|b| bodies.get(b)) else { continue };
            for &i in &g.2 {
                let p = &mut self.p[i];
                let (a, b) = if swept { (xform(&body.w2u, p.next), xform(&body.w2u, p.last)) } else { (xform(&body.w2u, p.pos), xform(&body.w2u_last, p.last)) };
                let (to, held) = collide(body.kind, a, b, body.r, bounce, fric);
                if let Some(u) = to {
                    *if swept { &mut p.next } else { &mut p.pos } = xform(&body.u2w, u);
                }
                p.held |= held;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tekken::t4::swing::{Physics, Swing};
    use kumite_assets::Character;

    #[test]
    fn a_point_swept_into_a_ball_stops_on_it() {
        // (the outside branch: the path from (0, 0, 3) to (0, 0, 0.5) meets the unit sphere at z = 1)
        let (to, held) = collide(0, Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.0, 0.0, 3.0), Vec3::ONE, 0.0, 100.0);
        assert!(held && to.is_some_and(|u| (u.length() - 1.0).abs() < 1e-5), "{to:?}");
    }

    /// `OK_T4_CLOTH_TRACE=<t4cloth/re/tcloth.py's json> OK_T4_PACK=<pack's assets> OK_T4_CLOTH_SIDES=02:0,16:1` (each side's
    /// fighter and costume): each traced frame stepped from PCSX2's last one (its particles, its bodies' nodes, floor and
    /// wind) ends where PCSX2's does.
    #[test]
    fn cloth_steps_as_pcsx2() {
        let (Ok(trace), Ok(pack), Ok(sides)) = (std::env::var("OK_T4_CLOTH_TRACE"), std::env::var("OK_T4_PACK"), std::env::var("OK_T4_CLOTH_SIDES")) else { return };
        let t: serde_json::Value = serde_json::from_slice(&std::fs::read(trace).unwrap()).unwrap();
        let recs = t["records"].as_array().unwrap();
        let f = |v: &serde_json::Value| -> Vec<f32> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect() };
        for (k, side) in sides.split(',').enumerate() {
            // ("-": a side not checked)
            let Some((id, costume)) = side.split_once(':') else { continue };
            let costume: usize = costume.parse().unwrap();
            let list: serde_json::Value = serde_json::from_slice(&std::fs::read(format!("{pack}/t4/fighters/{id}.json")).unwrap()).unwrap();
            let file = if costume == 0 { format!("{pack}/t4/fighters/{id}.glb") } else { format!("{pack}/t4/fighters/{id}_{costume}.glb") };
            let ch = Character::load(std::path::Path::new(&file)).unwrap();
            let phys: Physics = serde_json::from_value(if costume == 0 { list["physics"].clone() } else { list["costumes"][costume]["physics"].clone() }).unwrap();
            let shapes: Vec<(u32, u32)> = phys.shapes.iter().map(|s| (s.kind, s.id)).collect();
            let mut cloth = Cloth::new(phys.cloth.as_ref().unwrap(), &shapes).unwrap();
            let bones: Vec<usize> = (0..).map_while(|b| ch.nodes.iter().position(|n| n.name == format!("bone_{b:03}"))).collect();
            let pose_of = |r: &serde_json::Value| -> Vec<Mat4> {
                let mut pose = vec![Mat4::IDENTITY; ch.nodes.len()];
                for (g, m) in r["sides"][k]["nodes"].as_array().unwrap().iter().enumerate() {
                    if let Some(&n) = bones.get(g) {
                        pose[n] = Mat4::from_cols_slice(&f(m));
                    }
                }
                // (the helper bones past the traced 30, the cloth's bodies on some: as the game solves them, unless
                // traced too (NODES=54): t4rig's host floats miss the PS2's by 0.002-0.04 mm, which turns Hwoarang
                // 06:0's and Heihachi 13:1's particles on bodies of nodes 47 / 51 by 1.5 mm)
                if r["sides"][k]["nodes"].as_array().is_some_and(|n| n.len() < 54) {
                    let parents: Vec<Option<usize>> = ch.nodes.iter().map(|n| n.parent).collect();
                    crate::tekken::t4::rig::apply_helpers(&mut pose, &bones, &parents);
                }
                pose
            };
            let (mut errs, mut nerrs, mut checked) = (vec![], vec![], 0);
            let mut body_lanes = (0, 0, 0);
            // (`OK_T4_CLOTH_BODIES=<t4cloth/re/tbody.py's json>`: PCSX2's own bodies, on the frames whose nodes it shares)
            let pbodies: Option<serde_json::Value> = std::env::var("OK_T4_CLOTH_BODIES").ok().map(|p| serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap());
            for (j, w) in recs.windows(2).enumerate() {
                let [b, c] = [&w[0], &w[1]];
                if c["count"].as_u64() != b["count"].as_u64().map(|n| n + 1) || b["torn"] == true || c["torn"] == true {
                    continue;
                }
                let parts = |r: &serde_json::Value| -> Vec<Vec<f32>> { r["sides"][k]["parts"].as_array().unwrap().iter().map(f).collect() };
                let (pb, pc) = (parts(b), parts(c));
                // (a frame the PS2 did not step: off the screen, 0x197B48)
                if pb == pc {
                    continue;
                }
                let mut s = Swing::new(&phys);
                s.step(&ch, &bones, &pose_of(b), Mat4::IDENTITY, 0.0);
                s.step(&ch, &bones, &pose_of(c), Mat4::IDENTITY, 0.0);
                for (p, v) in cloth.p.iter_mut().zip(&pb) {
                    (p.pos, p.n, p.vel, p.held) = (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]), Vec3::new(v[6], v[7], v[8]), v[9] != 0.0);
                }
                cloth.reset = false;
                let wind = f(&c["sides"][k]["wind"]);
                let floor = f(&c["floor"][0])[1];
                let wind = Vec3::new(wind[0], wind[1], wind[2]);
                let bodies = s.bodies();
                if let Some(r) = pbodies.as_ref().and_then(|pb| pb["records"].get(j + 1)).filter(|r| r["count"] == c["count"] && r["sides"][k]["nodes"] == c["sides"][k]["nodes"]) {
                    for (body, &(kind, id)) in bodies.iter().zip(&shapes) {
                        let Some(q) = r["sides"][k]["bodies"].as_array().unwrap().iter().find(|q| q["type"] == kind && q["id"] == id) else { continue };
                        let m = |key: &str| Mat4::from_cols_slice(&f(&q[key]));
                        for (ours, ps2) in [(body.u2w, m("u2w")), (body.w2u, m("w2u")), (body.w2u_last, m("last"))] {
                            let same = (ours.to_cols_array().iter().zip(ps2.to_cols_array()).take(15)).filter(|(a, b)| a.to_bits() == b.to_bits() || (a.abs() < 1e-30 && b.abs() < 1e-30)).count();
                            body_lanes.0 += same;
                            body_lanes.1 += 15;
                            if same < 15 && body_lanes.2 < 6 {
                                body_lanes.2 += 1;
                                eprintln!("body ({kind}, {id}) frame {}: ours {:?} / PCSX2 {:?}", c["count"], ours.to_cols_array(), ps2.to_cols_array());
                            }
                        }
                    }
                }
                cloth.step(Mat4::from_cols_slice(&f(&c["sides"][k]["bone"])), &bodies, floor, wind);
                for (p, v) in cloth.p.iter().zip(&pc) {
                    errs.push((p.pos - Vec3::new(v[0], v[1], v[2])).length());
                    nerrs.push((p.n - Vec3::new(v[3], v[4], v[5])).length());
                }
                checked += 1;
            }
            for e in [&mut errs, &mut nerrs] {
                e.sort_by(f32::total_cmp);
            }
            let at = |e: &[f32], q: f32| e.get(((e.len() as f32 * q) as usize).min(e.len().saturating_sub(1))).copied().unwrap_or(0.0);
            eprintln!("side {k}: bodies' lanes as PCSX2's {} of {}", body_lanes.0, body_lanes.1);
            eprintln!(
                "side {k} ({side}): {checked} frames: places off by median {} / 99% {} / worst {} mm, normals {} / {} / {}",
                at(&errs, 0.5),
                at(&errs, 0.99),
                at(&errs, 1.0),
                at(&nerrs, 0.5),
                at(&nerrs, 0.99),
                at(&nerrs, 1.0)
            );
            // (on the EE's arithmetic and PCSX2's bodies to the bit, 99 % within 0.05 mm on t4cloth's traces; known
            // apart: 01:1 and 07:0 while flung or knocked back, t4core/RE.md job t4fx6)
            assert!(checked > 100 && at(&errs, 0.5) < 0.01 && at(&errs, 0.99) < 0.05, "{checked} frames");
        }
    }
}
