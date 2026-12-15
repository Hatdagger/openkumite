//! Tekken 4's attachments (file bones after the body's: Lei's hair, belt tails, flaps) as the PS2 swings them after
//! each pose (0x182B08 -> 0x2440A8 the collision bodies, 0x18E1E0 the attachments). Each attachment is a bone turned
//! toward a point 1000 mm along it: that point keeps its speed (inertia), drops, is pulled toward where the rest pose
//! holds it, then the bone is aimed at it within its limits (0x18DE68), kept above the floor and out of (or inside) the
//! model's collision bodies (the CHO section). Its world matrix carries to the next frame. Matrices are the game's world
//! (mm, y up): a glam matrix's columns are the game's rows. Drawing only: nothing here feeds the rules.

use crate::tekken;
use glam::{Mat4, Quat, Vec3, Vec4};
use kumite_assets::Character;
use serde::Deserialize;

/// A model's attachment physics (the pack's `physics`, ok_tekken4_converter `fighters::physics`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Physics {
    /// The first attachment's file bone and each attachment's slot.
    pub first: usize,
    pub attach: Vec<i32>,
    /// The section's records: slot, drop, inertia, pull, length, limits (degrees: y high, y low, z high, z low),
    /// stretch up / down, wind, flags.
    pub chains: Vec<[i32; 13]>,
    pub shapes: Vec<Shape>,
    /// Each slot's collision bodies.
    pub lists: Vec<(i32, Vec<usize>)>,
    /// Each attachment's rest angles (x, y, z) as its file holds them (none in older packs).
    #[serde(default)]
    pub rest: Vec<[f32; 3]>,
    /// The costume's cloth ([`crate::tekken::t4::cloth`]; none without).
    #[serde(default)]
    pub cloth: Option<tekken::t4::cloth::ClothData>,
}

/// A collision body (CHO, 0x244220): type 0 an ellipsoid, 3 its upper half, 1 a vertical cylinder kept inside; on game
/// node `node` (file bone + 1), its radii, euler turn (x, y, z) and place there.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Shape {
    #[serde(rename = "type")]
    pub kind: u32,
    /// Its id (the cloth's groups name a body by type and id).
    #[serde(default)]
    pub id: u32,
    pub node: usize,
    pub radii: [f32; 3],
    pub turn: [f32; 3],
    pub at: [f32; 3],
}

/// An attachment's parameters as 0x244738 makes them of its record (0x244680's defaults without one).
#[derive(Clone, Copy, Debug)]
struct Param {
    held: bool,
    /// +0x20 the drop a frame, +0x24 the inertia, +0x28 the pull to the rest, +0x2C the length.
    drop: f32,
    inertia: f32,
    pull: f32,
    length: f32,
    /// +0x30..+0x3C: y's high and low (or the ellipse's scale and centre), z's.
    lim: [f32; 4],
    /// +0x40 / +0x44 the stretch up / down, +0x48 the wind's share (its percent).
    stretch: [f32; 2],
    wind: f32,
    flags: u8,
}

impl Param {
    fn of(r: &[i32; 13]) -> Self {
        let d = std::f32::consts::PI / 180.0;
        let [slot, drop, inertia, pull, length, y0, y1, z0, z1, up, down, wind, flags] = *r;
        let mut flags = flags as u8;
        let lim = if flags & 1 != 0 {
            let (cy, cz) = ((y0 + y1) as f32 * d * 0.5, (z0 + z1) as f32 * d * 0.5);
            [1.0 / (y0 as f32 * d - cy), cy, 1.0 / (z0 as f32 * d - cz), cz]
        } else {
            flags = if y0 != y1 { flags | 0x20 } else { flags & !0x20 };
            flags = if z0 != z1 { flags | 0x40 } else { flags & !0x40 };
            [y0 as f32 * d, y1 as f32 * d, z0 as f32 * d, z1 as f32 * d]
        };
        flags = if up as u8 != 0 || down as u8 != 0 { flags | 0x80 } else { flags & 0x7F };
        Param {
            held: slot == 1000,
            drop: drop as f32 * 0.5,
            inertia: 1.0 - 1.0 / (inertia as i8 as f32 + 1.0),
            pull: 1.0 / (101.0 - pull as i8 as f32),
            length: length as f32,
            lim,
            stretch: [up as f32 / 100.0, -(down as f32) / 100.0],
            wind: wind as i8 as f32 / 100.0,
            flags,
        }
    }
}

/// A side's swinging attachments: each one's parameters, bodies, world matrix and lever point (+0x10) of the last
/// frame, each body's world-to-unit matrix of the last frame; `ready` once a frame ran (gp-0x50A8).
#[derive(Clone, Default)]
pub struct Swing {
    first: usize,
    params: Vec<Param>,
    lists: Vec<Vec<usize>>,
    shapes: Vec<Shape>,
    rest: Vec<[f32; 3]>,
    world: Vec<Mat4>,
    lever: Vec<Vec3>,
    prev: Vec<Mat4>,
    /// The last step's bodies (unit to world, world to unit) and their world to unit of the frame before.
    now: Vec<(Mat4, Mat4)>,
    before: Vec<Mat4>,
    ready: bool,
    /// The fighter's wind (+0x660, [`crate::tekken::t4::wind`]) for the next step.
    pub wind: Vec3,
}

/// A body's unit to world and world to unit on its node's world `n` as VU0 makes them: 0x1D69F0's turn (x, then y,
/// then z on its rows) and place, times `n` (0x244220 / 0x2440A8), the rows scaled by the radii; the inverse the
/// turn's transpose with the place taken back, its lanes scaled by 1 / radii.
fn body(s: &Shape, n: &Mat4) -> (Mat4, Mat4) {
    use crate::tekken::t4::ee::{mul, sincos, vadd, vmul, xform4};
    let (sx, cx) = sincos(s.turn[0]);
    let mut rows = [Vec4::X, Vec4::new(0.0, cx, sx, 0.0), Vec4::new(0.0, -sx, cx, 0.0)];
    let (sy, cy) = sincos(s.turn[1]);
    for v in &mut rows {
        (v.x, v.z) = (vadd(mul(sy, v.z), mul(cy, v.x)), vadd(mul(cy, v.z), mul(-sy, v.x)));
    }
    let (sz, cz) = sincos(s.turn[2]);
    for v in &mut rows {
        (v.x, v.y) = (vadd(mul(cz, v.x), mul(-sz, v.y)), vadd(mul(sz, v.x), mul(cz, v.y)));
    }
    let m = [rows[0], rows[1], rows[2], Vec3::from(s.at).extend(1.0)].map(|r| xform4(n, r));
    let (r, ri) = (Vec3::from(s.radii), Vec3::from(s.radii).recip());
    let sc = |v: Vec4, k: f32| Vec4::from_array(v.to_array().map(|x| mul(x, k)));
    let u2w = Mat4::from_cols(sc(m[0], r.x), sc(m[1], r.y), sc(m[2], r.z), m[3]);
    let t = |i: usize| Vec3::new(m[0][i], m[1][i], m[2][i]);
    let place = Vec3::from_array(std::array::from_fn(|i| vadd(vadd(-mul(m[i].x, m[3].x), -mul(m[i].y, m[3].y)), -mul(m[i].z, m[3].z))));
    let w2u = Mat4::from_cols(vmul(t(0), ri).extend(0.0), vmul(t(1), ri).extend(0.0), vmul(t(2), ri).extend(0.0), vmul(place, ri).extend(1.0));
    (u2w, w2u)
}

/// VU0's clip flags of `v` against the unit cube (vclipw.xyz).
fn clip(v: Vec3) -> u32 {
    let mut f = 0;
    for (i, c) in v.to_array().into_iter().enumerate() {
        f |= u32::from(c > 1.0) << (2 * i) | u32::from(c < -1.0) << (2 * i + 1);
    }
    f
}

/// Tip `tip` (world) against body (world to unit `m`, last frame's `mp`, unit to world `u2w`, radii `r`), its last
/// place `old` and the attachment's pivot `pivot` (0x18EBB8..0x18FA10), on the EE's arithmetic: whether it was hit.
fn collide(kind: u32, m: &Mat4, mp: &Mat4, u2w: &Mat4, r: Vec3, tip: &mut Vec3, old: Vec3, pivot: Vec3) -> bool {
    use crate::tekken::t4::ee::{add, dot, mul, rsqrt, sqrt, sub, vadd, vadd3, vmul, vmuls, vsub3, xform};
    let rinv = r.recip();
    if kind == 1 {
        // a vertical cylinder the tip is kept in (0x18F644): the tip's, the old tip's and the pivot's unit places, the
        // old one pulled in to the wall, where the path out meets the wall, the motion off it as the ellipsoids'
        let (a, b, c) = (xform(m, *tip), xform(mp, old), xform(m, pivot));
        let flat = |v: Vec3, w: Vec3| add(mul(v.x, w.x), mul(v.z, w.z));
        if flat(a, a) <= 1.0 {
            return false;
        }
        let (mut b, mut g) = (b, flat(b, b));
        if 1.0 < g {
            let k = rsqrt(1.0, g);
            (b.x, b.z, g) = (mul(b.x, k), mul(b.z, k), 0.0);
        } else {
            g = sub(g, 1.0);
        }
        let e = vsub3(a, b);
        let ee = flat(e, e);
        if ee == 0.0 {
            return false;
        }
        let eb = flat(b, e);
        let t = add(-eb, sqrt(sub(mul(eb, eb), mul(ee, g)))) / ee;
        if 1.0 <= t {
            return false;
        }
        let p = vadd3(b, vmuls(e, t));
        let mut n = vmul(p, rinv);
        let d = vsub3(p, c);
        if d.y == 0.0 {
            n = Vec3::Y;
        } else {
            n.y = flat(n, d) / d.y;
        }
        let el = vmul(e, r);
        let nn = dot(n, n);
        let along = if nn == 0.0 { el } else { vmuls(n, dot(el, n) / nn) };
        let rest = vsub3(el, along);
        let (a2, r2) = (mul(0.16, dot(along, along)), dot(rest, rest));
        let mut mv = vmuls(along, -0.6);
        if a2 < r2 {
            mv = vadd3(mv, vmuls(rest, sub(1.0, sqrt(a2 / r2))));
        }
        let mut u = vadd3(p, vmuls(vmul(mv, rinv), sub(1.0, t)));
        let h = flat(u, u);
        if 1.0 < h {
            let k = rsqrt(1.0, h);
            (u.x, u.z) = (mul(u.x, k), mul(u.z, k));
        }
        *tip = xform(u2w, u);
        return true;
    }
    let top = kind == 3;
    let (a, b, c) = (xform(m, *tip), xform(mp, old), xform(m, pivot));
    if clip(a) & clip(b) & clip(c) != 0 {
        return false;
    }
    // the plane the tip swept with the pivot (old tip, new tip, pivot: vopmula / vopmsub), unless flat: then the old
    // tip alone (0x18F1F8)
    let (e1, e2) = (vsub3(a, b), vsub3(c, b));
    let n = Vec3::new(vadd(mul(e1.y, e2.z), -mul(e2.y, e1.z)), vadd(mul(e1.z, e2.x), -mul(e2.z, e1.x)), vadd(mul(e1.x, e2.y), -mul(e2.x, e1.y)));
    let nn = dot(n, n);
    let swept = (nn != 0.0).then(|| {
        let pc = dot(n, c);
        let k = pc / nn;
        if 1.0 <= rsqrt(pc.abs(), nn) {
            return Some(false);
        }
        let (bb, aa, cc, ba, bc, ac) = (dot(b, b), dot(a, a), dot(c, c), dot(b, a), dot(b, c), dot(a, c));
        let ab = sub(add(bb, aa), add(ba, ba));
        let bc2 = add(bc, bc);
        if ab == 0.0 || sub(add(bb, cc), bc2) == 0.0 || cc <= 1.0 || bb < 1.0 {
            return None;
        }
        let f3 = sub(bc, ac);
        let qa = sub(mul(sub(cc, 1.0), ab), mul(f3, f3));
        let qb = add(mul(sub(cc, 1.0), sub(ba, bb)), mul(sub(bc, 1.0), f3));
        let qc = add(sub(sub(sub(mul(bb, cc), bb), cc), mul(bc, bc)), bc2);
        let t = if qa == 0.0 {
            if qb == 0.0 {
                // (the flag set from the plane's scale's bits, the tip as it was)
                return Some(k.to_bits() != 0);
            }
            -qc / add(qb, qb)
        } else {
            let disc = sub(mul(qb, qb), mul(qa, qc));
            if disc <= 0.0 {
                return None;
            }
            sub(-qb, sqrt(disc)) / qa
        };
        if 1.0 <= t {
            return Some(false);
        }
        let bt = vadd3(b, vmuls(e1, t));
        let d = vsub3(bt, c);
        let cd = dot(c, d);
        if 0.0 <= cd {
            return Some(false);
        }
        let dd = dot(d, d);
        if dd.is_nan() {
            return None;
        }
        if t < 0.0 {
            return Some(false);
        }
        let q = vadd3(c, vmuls(d, -cd / dd));
        if top && q.y < 0.0 {
            return Some(false);
        }
        // the motion's part along the normal back at 0.6, the rest slowed by 0.4 of it (gp-0x711C 0.16, gp-0x7118 -0.6)
        let (n, el) = (vmul(q, rinv), vmul(e1, r));
        let nn = dot(n, n);
        let along = if nn == 0.0 { el } else { vmuls(n, dot(el, n) / nn) };
        let rest = vsub3(el, along);
        let (a2, r2) = (mul(0.16, dot(along, along)), dot(rest, rest));
        let mut mv = vmuls(along, -0.6);
        if a2 < r2 {
            mv = vadd3(mv, vmuls(rest, sub(1.0, sqrt(a2 / r2))));
        }
        *tip = xform(u2w, vadd3(bt, vmuls(vmul(mv, rinv), sub(1.0, t))));
        Some(true)
    });
    if let Some(Some(hit)) = swept {
        return hit;
    }
    // the old tip inside (its motion bounced off the surface where it is) or outside (where its path meets it): the
    // cloth's place pass with bounce -0.6 (gp-0x7114), friction 0.16 (gp-0x7110)
    if top && b.y < 0.0 {
        return false;
    }
    let (to, hit) = tekken::t4::cloth::collide(0, a, b, r, -0.6, 0.16);
    if let Some(u) = to {
        *tip = xform(u2w, u);
    }
    hit
}

impl Swing {
    /// The attachments `p` describes (those before the held items, slot 1000 on: 0x244598), at rest till they first run.
    pub fn new(p: &Physics) -> Self {
        let n = p.attach.iter().take_while(|&&s| s < 1000).count();
        let defaults = |s: i32| [s, 40, 80, 30, 100, 0, 0, 0, 0, 0, 0, 30, 0];
        let params = (p.attach.iter().take(n)).map(|&s| Param::of(&p.chains.iter().find(|c| c[0] == s).copied().unwrap_or_else(|| defaults(s)))).collect();
        let lists = (p.attach.iter().take(n)).map(|&s| p.lists.iter().find(|l| l.0 == s).map(|l| l.1.clone()).unwrap_or_default()).collect();
        Swing { first: p.first, params, lists, shapes: p.shapes.clone(), rest: p.rest.clone(), ..Default::default() }
    }

    /// From rest again next frame (0x18DE48: a round's start).
    pub fn reset(&mut self) {
        self.ready = false;
    }

    /// A frame: the body posed (`pose`: node matrices, model mm; `place` model to world mm; `bones` each file bone's
    /// node) over the floor at height `floor` (world mm).
    pub fn step(&mut self, ch: &Character, bones: &[usize], pose: &[Mat4], place: Mat4, floor: f32) {
        let world_of = |pose: &[Mat4], file: Option<usize>| match file {
            Some(f) => bones.get(f).and_then(|&n| pose.get(n)).map_or(place, |m| place * *m),
            None => place,
        };
        // the bodies this frame (0x2440A8): unit to world, world to unit, last frame's world to unit
        let bodies: Vec<(Mat4, Mat4)> = self.shapes.iter().map(|s| body(s, &world_of(pose, s.node.checked_sub(1)))).collect();
        if !self.ready || self.prev.len() != bodies.len() {
            self.prev = bodies.iter().map(|b| b.1).collect();
        }
        self.world.resize(self.params.len(), Mat4::IDENTITY);
        self.lever.resize(self.params.len(), Vec3::ZERO);
        for i in 0..self.params.len() {
            let (prm, file) = (self.params[i], self.first + i);
            let Some(node) = bones.get(file).and_then(|&n| ch.nodes.get(n)) else { continue };
            let parent = node.parent.and_then(|p| bones.iter().position(|&b| b == p));
            let p = match parent {
                Some(f) if f >= self.first && f < file => self.world[f - self.first],
                f => world_of(pose, f),
            };
            let (t, rest) = (node.translation, node.rotation);
            if prm.held {
                self.world[i] = p * Mat4::from_rotation_translation(rest, t);
            } else {
                self.world[i] = self.swing(i, &prm, p, t, rest, &bodies, floor);
            }
        }
        self.prev = bodies.iter().map(|b| b.1).collect();
        self.before = if self.ready && self.now.len() == bodies.len() { &self.now } else { &bodies }.iter().map(|b| b.1).collect();
        self.now = bodies;
        self.ready = true;
    }

    /// The model's collision bodies as the last step placed them (the PS2's 0x2440A8 records the cloth reads).
    pub(crate) fn bodies(&self) -> Vec<tekken::t4::cloth::Body> {
        (self.shapes.iter().zip(&self.now).zip(&self.before)).map(|((s, b), &w2u_last)| tekken::t4::cloth::Body { kind: s.kind, u2w: b.0, w2u: b.1, w2u_last, r: Vec3::from(s.radii) }).collect()
    }

    /// The attachments' nodes in `pose` (model mm, placed by `place`) as the last step left them.
    pub fn apply(&self, bones: &[usize], pose: &mut [Mat4], place: Mat4) {
        let to_model = place.inverse();
        for (i, w) in self.world.iter().enumerate() {
            if let Some(m) = bones.get(self.first + i).and_then(|&n| pose.get_mut(n)) {
                *m = to_model * *w;
            }
        }
    }

    /// Attachment `i` under parent world `p`, its rest place `t` and turn `rest` (0x18E2E8..0x18FCBC, on the EE's
    /// arithmetic): its world matrix.
    #[allow(clippy::too_many_arguments)]
    fn swing(&mut self, i: usize, prm: &Param, p: Mat4, t: Vec3, rest: Quat, bodies: &[(Mat4, Mat4)], floor: f32) -> Mat4 {
        use crate::tekken::t4::ee::{add, along, atan2, dot, euler, mmul, mul, rsqrt, sqrt, sub, vadd, vmuls, vsub3, xform4};
        // the rest turn M0 (the pose's: 0x18D9E0 of the bone's angles), its frame at the parent (M0 x parent)
        // transposed: the world's directions in it
        // (a pack without the file's angles: taken back from the glb's rotation, within an ulp or two)
        let [x, y, z] = self.rest.get(i).copied().unwrap_or_else(|| {
            let (z, y, x) = rest.to_euler(glam::EulerRot::ZYX);
            [x, y, z]
        });
        let m0 = euler(x, y, z);
        let t9 = mmul(&m0, &p).transpose();
        let local = |v: Vec3| xform4(&t9, v.extend(0.0)).truncate();
        let unit = |v: Vec3| vmuls(v, rsqrt(1.0, dot(v, v)));
        let mix = |a: Vec3, ka: f32, b: Vec3, kb: f32| Vec3::from_array(std::array::from_fn(|k| vadd(mul(a[k], ka), mul(b[k], kb))));
        let l0 = Mat4::from_cols(m0.x_axis, m0.y_axis, m0.z_axis, t.extend(1.0));
        let pivot = xform4(&p, t.extend(1.0)).truncate();
        let rest_pt = xform4(&p, along(&l0, 1000.0)).truncate();
        // the target: the lever 1000 mm along the bone kept going by the inertia and dropped, pulled toward the rest
        // pose's; the wind (0x18E2A4: +0x660 x 0.2) mixed in by its length times the record's share (0x18E87C)
        let (old, dir) = if self.ready {
            let w = self.world[i];
            let lever = along(&w, 1000.0).truncate();
            let speed = vsub3(lever, self.lever[i]);
            self.lever[i] = lever;
            let mut target = Vec3::from_array(std::array::from_fn(|k| vadd(lever[k], mul(speed[k], prm.inertia))));
            target.y = sub(target.y, prm.drop);
            let dir = unit(local(vsub3(mix(rest_pt, prm.pull, target, sub(1.0, prm.pull)), pivot)));
            let wind = vmuls(self.wind, 0.2);
            let share = mul(sqrt(dot(wind, wind)), prm.wind);
            (along(&w, prm.length).truncate(), mix(local(wind), share, dir, sub(1.0, share)))
        } else {
            let target = Vec3::new(pivot.x, sub(pivot.y, prm.drop), pivot.z);
            (xform4(&p, along(&l0, prm.length)).truncate(), unit(local(vsub3(mix(rest_pt, prm.pull, target, sub(1.0, prm.pull)), pivot))))
        };
        // the bone aimed along a direction (0x18DE68: ry = atan2(-z, |xy|), rz = atan2(y, x), within the limits;
        // L = R(0, ry, rz) x M0 at its place, stretched along x by its height with flag 0x80)
        let aimed = |dir: Vec3, limits: bool| -> Mat4 {
            let mut ry = atan2(-dir.z, sqrt(add(mul(dir.x, dir.x), mul(dir.y, dir.y))));
            let mut rz = atan2(dir.y, dir.x);
            let l = prm.lim;
            if limits && prm.flags & 1 != 0 {
                let (a, b) = (sub(ry, l[1]), sub(rz, l[3]));
                let (a1, b1) = (mul(a, l[0]), mul(b, l[2]));
                let s = add(mul(a1, a1), mul(b1, b1));
                if 1.0 < s {
                    let k = rsqrt(1.0, s);
                    (ry, rz) = (add(mul(a, k), l[1]), add(mul(b, k), l[3]));
                }
            } else if limits {
                if prm.flags & 0x20 != 0 {
                    ry = if ry < l[1] {
                        l[1]
                    } else if l[0] < ry {
                        l[0]
                    } else {
                        ry
                    };
                }
                if prm.flags & 0x40 != 0 {
                    rz = if rz < l[3] {
                        l[3]
                    } else if l[2] < rz {
                        l[2]
                    } else {
                        rz
                    };
                }
            }
            let mut l = mmul(&euler(0.0, ry, rz), &m0);
            l.w_axis = t.extend(1.0);
            let w = mmul(&l, &p);
            if limits && prm.flags & 0x80 != 0 {
                let up = w.x_axis.y;
                let k = add(mul(up, if 0.0 < up { prm.stretch[0] } else { prm.stretch[1] }), 1.0);
                l.x_axis = vmuls(l.x_axis.truncate(), k).extend(l.x_axis.w);
                return mmul(&l, &p);
            }
            w
        };
        let mut dir = dir;
        let mut w = aimed(dir, true);
        let mut tip = along(&w, prm.length).truncate();
        // the floor (unless flag 8): the tip put on it, the lever's speed gone
        if prm.flags & 8 == 0 && tip.y < floor {
            let mut h = vsub3(tip, pivot);
            h.y = 0.0;
            let h = if dot(h, h) == 0.0 { h } else { unit(h) };
            let y = sub(floor, pivot.y);
            let mut h = vmuls(h, sqrt(sub(mul(prm.length, prm.length), mul(y, y))));
            h.y = y;
            dir = local(h);
            w = aimed(dir, false);
            self.lever[i] = along(&w, 1000.0).truncate();
            tip = along(&w, prm.length).truncate();
        }
        let mut hit = false;
        for &s in self.lists.get(i).into_iter().flatten() {
            let (Some(body), Some(shape), Some(mp)) = (bodies.get(s), self.shapes.get(s), self.prev.get(s)) else { continue };
            hit |= collide(shape.kind, &body.1, mp, &body.0, Vec3::from(shape.radii), &mut tip, old, pivot);
        }
        if hit {
            dir = unit(local(vsub3(tip, pivot)));
        }
        let w = aimed(dir, true);
        if !self.ready {
            self.lever[i] = along(&w, 1000.0).truncate();
        }
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eulers_x_axis_points_where_its_angles_say() {
        // (0x18DE68: ry = atan2(-z, |xy|), rz = atan2(y, x) aims the bone's x axis at (x, y, z))
        use crate::tekken::t4::ee::{atan2, euler};
        let d = Vec3::new(0.3, -0.8, 0.5).normalize();
        let r = euler(0.0, atan2(-d.z, (d.x * d.x + d.y * d.y).sqrt()), atan2(d.y, d.x));
        assert!((r.x_axis.truncate() - d).length() < 1e-5, "{}", r.x_axis);
    }

    /// `OK_T4_SWING_TRACE=<t4fx_re/tchain.py's json> OK_T4_PACK=<pack's assets> [OK_T4_SWING_SIDE=09:0]`: P1's (by default
    /// Lei's second costume) attachments stepped from PCSX2's own bodies each frame end where PCSX2's do; with the
    /// trace's wind (t4fx4_s/re/tchain4.py: +0x660) the ones the wind moves too.
    #[test]
    fn leis_hair_swings_as_pcsx2() {
        let (Ok(trace), Ok(pack)) = (std::env::var("OK_T4_SWING_TRACE"), std::env::var("OK_T4_PACK")) else { return };
        let t: serde_json::Value = serde_json::from_slice(&std::fs::read(trace).unwrap()).unwrap();
        let side = std::env::var("OK_T4_SWING_SIDE").unwrap_or_else(|_| "02:1".into());
        let (id, costume) = side.split_once(':').unwrap();
        let costume: usize = costume.parse().unwrap();
        let list: serde_json::Value = serde_json::from_slice(&std::fs::read(format!("{pack}/t4/fighters/{id}.json")).unwrap()).unwrap();
        let glb = if costume == 0 { format!("{pack}/t4/fighters/{id}.glb") } else { format!("{pack}/t4/fighters/{id}_{costume}.glb") };
        let ch = Character::load(std::path::Path::new(&glb)).unwrap();
        let phys: Physics = serde_json::from_value(if costume == 0 { list["physics"].clone() } else { list["costumes"][costume]["physics"].clone() }).unwrap();
        let bones: Vec<usize> = (0..).map_while(|f| ch.nodes.iter().position(|n| n.name == format!("bone_{f:03}"))).collect();
        let recs = t["records"].as_array().unwrap();
        let mat = |r: &serde_json::Value, node: usize| -> Option<Mat4> {
            let v: Vec<f32> = r["nodes"][node.to_string()].as_array()?.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect();
            Some(Mat4::from_cols_slice(&v))
        };
        // the body as PCSX2 posed it: each traced game node g at file bone g - 1, placed by the identity
        let pose_of = |r: &serde_json::Value| -> Vec<Mat4> {
            let mut pose = vec![Mat4::IDENTITY; ch.nodes.len()];
            for (f, &n) in bones.iter().enumerate() {
                if let Some(m) = mat(r, f + 1) {
                    pose[n] = m;
                }
            }
            pose
        };
        let mut s = Swing::new(&phys);
        let (mut errs, mut checked) = (vec![], 0);
        for (j, w) in recs.windows(2).enumerate() {
            let [b, c] = [&w[0], &w[1]];
            // (the next record the same as c: the game ran two frames into c and none into the next, swing26's 109)
            if c["count"].as_u64() != b["count"].as_u64().map(|n| n + 1) || recs.get(j + 2).is_some_and(|d| d["nodes"] == c["nodes"]) || b["nodes"] == c["nodes"] {
                continue;
            }
            // PCSX2's frame b (its bodies the last frame's, its matrices, its levers), then frame c stepped
            s.ready = true;
            s.step(&ch, &bones, &pose_of(b), Mat4::IDENTITY, 0.0);
            for i in 0..s.params.len() {
                s.world[i] = mat(b, 111 + i).unwrap();
                let l = &b["lever"][i];
                s.lever[i] = Vec3::new(l[0].as_f64().unwrap() as f32, l[1].as_f64().unwrap() as f32, l[2].as_f64().unwrap() as f32);
            }
            let wind = c["wind"].as_array().map(|w| Vec3::new(w[0].as_f64().unwrap() as f32, w[1].as_f64().unwrap() as f32, w[2].as_f64().unwrap() as f32));
            s.wind = wind.unwrap_or(Vec3::ZERO);
            s.step(&ch, &bones, &pose_of(c), Mat4::IDENTITY, c["floor"].as_f64().unwrap_or(0.0) as f32);
            for (i, ours) in s.world.iter().enumerate() {
                let ps2 = mat(c, 111 + i).unwrap();
                // (without the trace's wind only the ones it leaves alone)
                if wind.is_some() || phys.chains.iter().find(|r| Some(&r[0]) == phys.attach.get(i)).is_some_and(|r| r[11] == 0) {
                    errs.push((tekken::t4::ee::along(ours, 100.0) - tekken::t4::ee::along(&ps2, 100.0)).truncate().length());
                }
            }
            checked += 1;
        }
        errs.sort_by(f32::total_cmp);
        let at = |q: f32| errs.get(((errs.len() as f32 * q) as usize).min(errs.len().saturating_sub(1))).copied().unwrap_or(0.0);
        eprintln!("{checked} frames: 100 mm along each attachment off by median {} / 99% {} / worst {} mm", at(0.5), at(0.99), at(1.0));
        assert!(checked > 100 && at(0.5) < 0.0005 && at(1.0) < 0.05, "{checked} frames");
    }

    #[test]
    fn a_tip_swept_into_a_ball_stops_on_it() {
        let (m, r) = (Mat4::IDENTITY, Vec3::ONE);
        let mut tip = Vec3::new(0.0, 0.0, 0.5);
        let hit = collide(0, &m, &m, &m, r, &mut tip, Vec3::new(0.0, 0.0, 3.0), Vec3::new(2.0, 0.0, 2.0));
        assert!(hit && tip.length() >= 0.999, "{tip}");
    }
}
